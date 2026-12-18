#[cfg(test)]
mod contracts;

use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{NaiveDate, SecondsFormat};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    Method, StatusCode, Url,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::calendar::{week_bounds, Appointment, EventForm, GraphEvent};
use crate::mail::{recipients, Attachment, Compose, ComposeKind, Detail, Folder, Message};
use crate::service::{save_file, Change, Messages, Reply, Request};

const GRAPH: &str = "https://graph.microsoft.com/v1.0/me";
const FIELDS: &str = "id,changeKey,subject,from,replyTo,toRecipients,ccRecipients,bccRecipients,receivedDateTime,isRead,isDraft,flag,hasAttachments,bodyPreview,webLink";
const EVENT_FIELDS: &str = "id,subject,start,end,location,isAllDay,isOrganizer,isCancelled,type,bodyPreview,organizer,attendees,webLink";

#[derive(Clone, Debug)]
pub struct ItemVersion {
    pub id: String,
    pub etag: Option<String>,
}

#[derive(Deserialize)]
struct Page<T> {
    value: Vec<T>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}

fn graph_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("graph.microsoft.com")
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none()
            && url.path().starts_with("/v1.0/"),
        "Invalid Graph continuation URL."
    );
    Ok(url)
}

pub struct Graph<'a> {
    http: &'a Client,
    token: &'a str,
    base: Url,
}

impl<'a> Graph<'a> {
    pub fn new(http: &'a Client, token: &'a str) -> Self {
        Self {
            http,
            token,
            base: Url::parse(GRAPH).expect("constant Graph URL"),
        }
    }

    fn request(&self, method: Method, path: &[&str]) -> RequestBuilder {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("Graph URL supports path segments")
            .extend(path);
        self.http.request(method, url).bearer_auth(self.token)
    }

    fn next(&self, link: &str) -> Result<RequestBuilder> {
        Ok(self.http.get(graph_url(link)?).bearer_auth(self.token))
    }

    fn versioned(
        &self,
        method: Method,
        collection: &str,
        item: &ItemVersion,
    ) -> Result<RequestBuilder> {
        let etag = item
            .etag
            .as_deref()
            .filter(|tag| !tag.trim().is_empty() && tag.trim() != "*")
            .context("The item has no version. Refresh or edit it in Outlook.")?;
        Ok(self
            .request(method, &[collection, &item.id])
            .header(reqwest::header::IF_MATCH, etag))
    }

    fn send(request: RequestBuilder) -> Result<Response> {
        let response = request
            .send()
            .map_err(|e| e.without_url())
            .context("Could not reach Microsoft Graph.")?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        match status {
            StatusCode::UNAUTHORIZED => bail!("Your session expired. Sign out and sign in again."),
            StatusCode::FORBIDDEN => {
                bail!("Access denied. Check the delegated permissions and organization policy.")
            }
            StatusCode::NOT_FOUND => {
                bail!("This item or folder is unavailable. Refresh to see the latest changes.")
            }
            StatusCode::PRECONDITION_FAILED => {
                bail!("This item changed in Outlook. Copy any unsaved edits, then refresh and reopen it.")
            }
            StatusCode::TOO_MANY_REQUESTS => {
                let seconds = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("60");
                bail!("Microsoft is limiting requests. Try again in {seconds} seconds.");
            }
            _ => {
                let value: Value = response.json().unwrap_or_default();
                let code = value
                    .pointer("/error/code")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed");
                bail!("Microsoft Graph returned {status} ({code}).");
            }
        }
    }

    fn profile(&self) -> Result<String> {
        let data: Value = Self::send(
            self.request(Method::GET, &[])
                .query(&[("$select", "displayName,mail,userPrincipalName")]),
        )?
        .json()?;
        Ok(["mail", "userPrincipalName", "displayName"]
            .iter()
            .find_map(|k| data[*k].as_str().filter(|s| !s.is_empty()))
            .unwrap_or("Microsoft account")
            .into())
    }

    fn list(&self, folder: Folder, search: String, next: Option<String>) -> Result<Reply> {
        let request = if let Some(link) = &next {
            self.next(link)?
        } else {
            let req = self
                .request(Method::GET, &["mailFolders", folder.id(), "messages"])
                .query(&[("$top", "40"), ("$select", FIELDS)]);
            if search.is_empty() {
                req.query(&[("$orderby", "receivedDateTime desc")])
            } else {
                let phrase = search.replace(['"', '\\'], " ");
                req.query(&[("$search", format!("\"{phrase}\""))])
            }
        };
        let page: Page<Message> = Self::send(request)?.json()?;
        Ok(Reply::Messages(
            Messages {
                folder,
                search,
                items: page.value,
                next: page.next,
            },
            next.is_some(),
        ))
    }

    fn detail(&self, id: String) -> Result<Reply> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Item {
            body: Option<Body>,
            has_attachments: bool,
        }
        #[derive(Deserialize)]
        struct Body {
            content: String,
        }

        let request = self
            .request(Method::GET, &["messages", &id])
            .query(&[("$select", "body,hasAttachments")])
            .header("Prefer", r#"outlook.body-content-type="text""#);
        let item: Item = Self::send(request)?.json()?;
        let mut attachments = Vec::new();
        if item.has_attachments {
            let request = self
                .request(Method::GET, &["messages", &id, "attachments"])
                .query(&[("$select", "id,name,size,isInline,contentType")]);
            let mut page: Page<Attachment> = Self::send(request)?.json()?;
            loop {
                attachments.extend(page.value.into_iter().filter(|a| !a.is_inline));
                let Some(link) = page.next else { break };
                page = Self::send(self.next(&link)?)?.json()?;
            }
        }
        let text = item.body.map(|b| b.content).unwrap_or_default();
        Ok(Reply::Opened(Detail {
            id,
            text,
            attachments,
        }))
    }

    fn change(&self, id: String, change: Change) -> Result<Reply> {
        let request = match change {
            Change::Read(read) => self
                .request(Method::PATCH, &["messages", &id])
                .json(&json!({"isRead":read})),
            Change::Flag(on) => {
                let flag = if on { "flagged" } else { "notFlagged" };
                self.request(Method::PATCH, &["messages", &id])
                    .json(&json!({"flag":{"flagStatus":flag}}))
            }
            Change::Move(to) => self
                .request(Method::POST, &["messages", &id, "move"])
                .json(&json!({"destinationId":to.id()})),
        };
        Self::send(request)?;
        Ok(Reply::Changed(id, change))
    }

    fn write(&self, form: &Compose, send: bool) -> Result<Reply> {
        form.validate(send)?;
        let mut message = json!({
            "ccRecipients":recipients(&form.cc)?,
            "bccRecipients":recipients(&form.bcc)?,
        });
        if !matches!(form.kind, ComposeKind::Reply(_)) {
            message["toRecipients"] = json!(recipients(&form.to)?);
        }
        if matches!(form.kind, ComposeKind::New | ComposeKind::Draft(_)) {
            message["subject"] = json!(form.subject);
            message["body"] = json!({"contentType":"Text","content":form.text});
        }
        if !form.files.is_empty() {
            ensure!(
                matches!(form.kind, ComposeKind::New),
                "File attachments require a new message."
            );
            message["attachments"] = Value::Array(
                form.files
                    .iter()
                    .map(|f| {
                        json!({
                            "@odata.type":"#microsoft.graph.fileAttachment",
                            "name": f.name, "contentBytes": STANDARD.encode(&f.data)
                        })
                    })
                    .collect(),
            );
        }
        let request = match &form.kind {
            ComposeKind::New if send => self
                .request(Method::POST, &["sendMail"])
                .json(&json!({"message":message})),
            ComposeKind::New => self.request(Method::POST, &["messages"]).json(&message),
            ComposeKind::Draft(draft) => {
                let patch = self
                    .versioned(Method::PATCH, "messages", draft)?
                    .json(&message);
                Self::send(patch).context("Could not update the draft.")?;
                if !send {
                    return Ok(Reply::Written(false));
                }
                self.request(Method::POST, &["messages", &draft.id, "send"])
            }
            ComposeKind::Reply(id) | ComposeKind::Forward(id) => {
                let action = if matches!(form.kind, ComposeKind::Reply(_)) {
                    "reply"
                } else {
                    "forward"
                };
                self.request(Method::POST, &["messages", id, action])
                    .json(&json!({"message":message,"comment":form.text}))
            }
        };
        if send {
            let response = Self::send(request)
                .context("Check Sent before retrying to avoid duplicate messages.")?;
            ensure!(
                response.status() == StatusCode::ACCEPTED,
                "Microsoft did not confirm the send request. Check Sent before retrying."
            );
        } else {
            Self::send(request)?;
        }
        Ok(Reply::Written(send))
    }

    fn week(&self, date: NaiveDate) -> Result<Reply> {
        let (start, end) = week_bounds(crate::calendar::monday(date))?;
        let request = self
            .request(Method::GET, &["calendarView"])
            .query(&[
                (
                    "startDateTime",
                    start.to_rfc3339_opts(SecondsFormat::Secs, true),
                ),
                (
                    "endDateTime",
                    end.to_rfc3339_opts(SecondsFormat::Secs, true),
                ),
            ])
            .query(&[("$top", "100"), ("$select", EVENT_FIELDS)]);
        let mut page: Page<GraphEvent> = Self::send(request)?.json()?;
        let mut events = Vec::new();
        loop {
            for event in page.value.into_iter().filter(|e| !e.is_cancelled) {
                events.push(Appointment::try_from(event)?);
            }
            let Some(link) = page.next else { break };
            page = Self::send(self.next(&link)?)?.json()?;
        }
        events.sort_by_key(|e| e.start);
        Ok(Reply::Week(date, events))
    }

    fn save_event(&self, form: EventForm) -> Result<Reply> {
        let (start, end) = form.times()?;
        let utc = |time: chrono::DateTime<chrono::Local>| {
            json!({
                "dateTime": time.to_utc().format("%Y-%m-%dT%H:%M:%S").to_string(), "timeZone":"UTC"
            })
        };
        let mut data = json!({
            "subject": form.title,
            "start": utc(start),
            "end": utc(end),
            "location": { "displayName": form.location }
        });
        let request = if let Some(original) = &form.original {
            // bodyPreview can be truncated and must never overwrite an existing event body.
            self.versioned(Method::PATCH, "events", original)?
        } else {
            data["body"] = json!({"contentType":"Text","content":form.notes});
            data["transactionId"] = json!(form.transaction_id);
            self.request(Method::POST, &["events"])
        };
        Self::send(request.json(&data))?;
        Ok(Reply::SavedEvent(start.date_naive()))
    }

    pub fn perform(&self, request: Request) -> Result<Reply> {
        match request {
            Request::Profile => Ok(Reply::Profile(self.profile()?)),
            Request::List {
                folder,
                search,
                next,
            } => self.list(folder, search, next),
            Request::Open(id) => self.detail(id),
            Request::Change(id, change) => self.change(id, change),
            Request::Write(form, send) => self.write(&form, send),
            Request::Download {
                message,
                file,
                path,
            } => {
                let mut response = Self::send(
                    self.request(
                        Method::GET,
                        &["messages", &message, "attachments", &file, "$value"],
                    )
                    .timeout(std::time::Duration::from_secs(180)),
                )?;
                save_file(&path, |out| {
                    response.copy_to(out).map_err(|e| e.without_url())?;
                    Ok(())
                })?;
                Ok(Reply::Downloaded(path))
            }
            Request::Week(week) => self.week(week),
            Request::SaveEvent(form) => self.save_event(form),
            Request::RemoveEvent(original) => {
                Self::send(self.versioned(Method::DELETE, "events", &original)?)?;
                Ok(Reply::RemovedEvent)
            }
            Request::Disconnect => unreachable!("disconnect is handled by the worker"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paging_keeps_the_token_on_graph() {
        assert!(graph_url(GRAPH).is_ok());
        assert!(graph_url("https://graph.microsoft.com.example.org/v1.0/next").is_err());
        assert!(graph_url("http://graph.microsoft.com/v1.0/next").is_err());
        assert!(graph_url("https://graph.microsoft.com:8443/v1.0/next").is_err());
        assert!(graph_url("https://graph.microsoft.com@other.example/v1.0/next").is_err());
    }
}
