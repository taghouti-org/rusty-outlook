use super::*;
use crate::{
    mail::Message,
    mcp::{Query, Source},
};
use serde_json::Value;
use tokio::sync::oneshot;

pub(super) struct Reference {
    handle: String,
    issued: Instant,
    source: Source,
    id: String,
}

fn summary(message: &Message, handle: &str) -> Value {
    json!({
        "message_id":handle, "subject":message.title(), "sender":message.sender(),
        "address":message.from.as_ref().map(|p|p.email()).filter(|s|!s.is_empty()),
        "received":message.received_date_time, "displayed_time":message.displayed_time,
        "is_read":message.is_read,"flagged":message.flagged(),"has_attachments":message.has_attachments,
        "preview":message.body_preview.as_deref().unwrap_or_default().chars().take(500).collect::<String>()
    })
}

impl OutlookSession {
    fn finish_lookup<T>(&mut self, result: Result<T>) -> Result<T> {
        // A tab can be redirected to another mailbox during a search or a calendar load.
        let result = result.and_then(|value| {
            let identity = self.page()?.read("identity", "")?;
            let current = identity["account"].as_str().unwrap_or("").trim();
            let expected = self.account.trim();
            let matches = match (account_address(expected), account_address(current)) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                _ => !current.is_empty() && current == expected,
            };
            ensure!(
                matches,
                "Could not verify the connected Outlook account. Reconnect in Rusty Outlook."
            );
            Ok(value)
        });
        self.page()?.close_tool();
        result
    }

    pub fn lookup(
        &mut self,
        query: Query,
        open_unread: &AtomicBool,
        reply: &oneshot::Sender<Result<Value>>,
    ) -> Result<Value> {
        ensure!(
            !self.viewing && !self.composing && self.embedded.is_none() && self.page()?.hidden(),
            "Return to the native mailbox before reading mail through MCP."
        );
        let (source, limit, message) = match query {
            Query::Message(handle) => {
                let saved = self
                    .references
                    .iter()
                    .find(|r| r.handle == handle && r.issued.elapsed() < Duration::from_secs(600))
                    .context("Message reference expired. List or search again.")?;
                (saved.source.clone(), 1, Some((handle, saved.id.clone())))
            }
            Query::Messages(source, limit) => (source, limit, None),
            Query::Folders => (Source::default(), 0, None),
            Query::Calendar(date) => {
                let url = self.url("calendar", "view/week");
                self.page()?.open_tool(&url)?;
                let result = self.scan_week(monday(Local::now().date_naive()), date);
                let Reply::Week(_, items) = self.finish_lookup(result)? else {
                    unreachable!()
                };
                let events = items
                    .iter()
                    .take(200)
                    .map(|event| {
                        json!({
                            "title":event.title,"start":event.start,"end":event.end,
                            "location":event.location,"all_day":event.all_day
                        })
                    })
                    .collect::<Vec<_>>();
                return Ok(
                    json!({"week_start":monday(date),"events":events,"truncated":items.len()>events.len()}),
                );
            }
        };
        let url = self.url("mail", source.folder.id());
        self.page()?.open_tool(&url)?;
        let result = (|| -> Result<Value> {
            let account = self
                .wait_for_mail(false)?
                .context("Open Rusty Outlook to renew the connection.")?;
            self.verify_mailbox(&account)?;
            ensure!(!reply.is_closed(), "Request cancelled.");
            self.select_mail(&source.folder, source.tab, &source.query, true)?;
            let mut page = self.mail_page(&source.folder, &source.query, None)?;
            if limit == 0 {
                let folders = page
                    .folders()
                    .into_iter()
                    .filter(|f| *f != Folder::Drafts)
                    .map(|f| {
                        let key = match &f {
                            Folder::Custom(name) => format!("custom:{name}"),
                            _ => f.label().to_lowercase(),
                        };
                        let count = page
                            .folders
                            .iter()
                            .find(|entry| entry.folder == f)
                            .and_then(|entry| entry.unread);
                        json!({"key":key,"name":f.label(),"unread":count})
                    })
                    .collect::<Vec<_>>();
                return Ok(json!({"folders":folders}));
            }
            let mut pages = 0;
            while page.items.len() < source.offset + limit && pages < 12 {
                let Some(next) = page.next.clone() else {
                    break;
                };
                ensure!(!reply.is_closed(), "Request cancelled.");
                let more = self.mail_page(&source.folder, &source.query, Some(&next))?;
                if more.next.as_deref() == Some(&next) {
                    break;
                }
                page.append(more);
                pages += 1;
            }
            if let Some((handle, id)) = message {
                let row = page
                    .items
                    .iter()
                    .find(|item| item.id == id && !item.is_draft)
                    .context("Conversation is no longer in these results. List or search again.")?;
                let mut result = summary(row, &handle);
                ensure!(!reply.is_closed(), "Request cancelled.");
                let allowed = open_unread.load(Ordering::Acquire);
                let mut data = self
                    .page()?
                    .run("inspect", &id, json!({"openUnread":allowed}))?;
                if data["state"] == "unread" {
                    result["preview_only"] = json!(true);
                    result["reason"] =
                        json!("Opening unread or unconfirmed mail is disabled in Rusty Outlook.");
                } else {
                    ensure!(
                        data["state"] == "opened",
                        "Outlook could not display this conversation."
                    );
                    let body = data["text"].as_str().unwrap_or_default();
                    result["text"] = json!(body.chars().take(64000).collect::<String>());
                    result["truncated"] = json!(body.chars().nth(64000).is_some());
                    result["more_in_thread"] = data["expandable"].take();
                    result["attachments"] = data["attachments"].take();
                    result["preview_only"] = json!(false);
                }
                return Ok(result);
            }
            let mut items = Vec::new();
            for (index, row) in page
                .items
                .iter()
                .enumerate()
                .skip(source.offset)
                .take(limit)
            {
                if row.is_draft {
                    continue;
                }
                let handle = crate::mcp::secret()?;
                items.push(summary(row, &handle));
                self.references.push_front(Reference {
                    handle,
                    issued: Instant::now(),
                    source: Source {
                        offset: index,
                        tab: page.tab,
                        ..source.clone()
                    },
                    id: row.id.clone(),
                });
                self.references.truncate(200);
            }
            let next = source.offset + limit;
            let more = next < page.items.len() || page.next.is_some();
            Ok(
                json!({"messages":items,"next_offset":(more&&next<=200).then_some(next),"tab":page.tab,"more":more}),
            )
        })();
        self.finish_lookup(result)
    }
}
