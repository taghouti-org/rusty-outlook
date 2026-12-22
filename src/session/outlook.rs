// The Outlook page owns authentication. The native reader uses only the rendered mailbox.
mod agent;
mod appointments;
mod page;
mod sync;
#[cfg(test)]
mod tests;
mod view;

use super::*;
use crate::calendar::{monday, Appointment};
use crate::mail::{Compose, ComposeKind, Detail, Folder, InboxTab, Recipient};
use crate::offline::Snapshot;
use crate::service::{Change, Messages, Reply, Request};
use base64::Engine;
use chrono::{Local, NaiveDate};
use page::Page;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

fn work_origin() -> &'static str {
    #[cfg(test)]
    if let Some(origin) = tests::SERVER.get() {
        return origin;
    }
    "https://outlook.office.com"
}

fn account_address(title: &str) -> Option<&str> {
    title
        .split(|c: char| c.is_whitespace() || "<>()[],:;".contains(c))
        .find(|token| email_address::EmailAddress::is_valid(token))
}

fn events_in_week(cards: serde_json::Value, week: NaiveDate) -> Result<Vec<Appointment>> {
    let mut events: Vec<Appointment> = serde_json::from_value(cards)?;
    events.retain(|e| {
        e.start.date_naive() < week + chrono::Duration::weeks(1)
            && e.end.naive_local() > week.and_time(chrono::NaiveTime::MIN)
    });
    events.sort_by_key(|e| e.start);
    Ok(events)
}

pub struct OutlookSession {
    // Drop the browser before releasing the profile lock or removing temporary files.
    page: Option<Page>,
    profile: Option<browser::Profile>,
    settings: Settings,
    account: String,
    folder: Folder,
    tab: Option<InboxTab>,
    query: String,
    composing: bool,
    calendar_week: Option<NaiveDate>,
    viewing: bool,
    embedded: Option<view::Embedded>,
    live: sync::Live,
    cache: Option<Box<Snapshot>>,
    references: std::collections::VecDeque<agent::Reference>,
    /// The open message as HTML, kept to redraw it at another width.
    html: Option<(String, String)>,
    /// Where the last message stopped opening.
    stopped: Option<String>,
    cancelled: Arc<AtomicBool>,
}

impl OutlookSession {
    pub fn connect(
        mut settings: Settings,
        restore: bool,
        prompt: impl Fn(),
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self> {
        let profile = browser::profile(&mut settings, restore)?;
        let mut session = Self {
            page: None,
            profile: Some(profile),
            settings,
            account: String::new(),
            folder: Folder::Inbox,
            tab: None,
            query: String::new(),
            composing: false,
            calendar_week: None,
            viewing: false,
            embedded: None,
            live: Default::default(),
            cache: None,
            references: Default::default(),
            html: None,
            stopped: None,
            cancelled,
        };
        let url = session.url("mail", "inbox");
        let account = session.sign_in(&url, prompt)?;
        if restore {
            session.verify_mailbox(&account)?;
        }
        session.account = account;
        Ok(session)
    }

    fn verify_mailbox(&self, account: &str) -> Result<()> {
        let expected = if self.account.is_empty() {
            &self.settings.name
        } else {
            &self.account
        };
        if let (Some(a), Some(b)) = (account_address(expected), account_address(account)) {
            ensure!(a.eq_ignore_ascii_case(b),"Outlook switched accounts. Use Switch or add account to connect the other mailbox.");
        }
        Ok(())
    }

    fn url(&self, app: &str, path: &str) -> String {
        if self.settings.personal {
            format!("https://outlook.live.com/{app}/0/{path}?nlp=1")
        } else {
            format!("{}/{app}/{path}", work_origin())
        }
    }

    fn start(&mut self, hidden: bool, url: &str) -> Result<()> {
        self.page = None;
        self.live = Default::default();
        self.references.clear();
        self.html = None;
        self.query.clear();
        self.composing = false;
        self.calendar_week = None;
        ensure!(
            !self.cancelled.load(Ordering::Relaxed),
            "Sign-in cancelled."
        );
        let profile = self.profile.as_ref().context("Signed out.")?;
        self.page = Some(Page::start(
            &profile.dir,
            hidden,
            url,
            self.cancelled.clone(),
        )?);
        Ok(())
    }

    fn page(&mut self) -> Result<&mut Page> {
        self.page
            .as_mut()
            .context("Outlook closed. Refresh to reconnect.")
    }

    fn wait_for_mail(&mut self, visible: bool) -> Result<Option<String>> {
        let start = Instant::now();
        let deadline = start + Duration::from_secs(if visible { 300 } else { 30 });
        while Instant::now() < deadline {
            ensure!(
                !self.cancelled.load(Ordering::Relaxed),
                "Sign-in cancelled."
            );
            let data = self.page()?.read("status", "")?;
            match data["state"].as_str() {
                Some("mail") => {
                    return Ok(Some(
                        data["account"].as_str().unwrap_or("Outlook").to_owned(),
                    ))
                }
                // Microsoft can redirect through sign-in briefly during silent renewal.
                Some("login") if !visible && start.elapsed() >= Duration::from_secs(3) => {
                    return Ok(None)
                }
                _ => std::thread::sleep(Duration::from_millis(250)),
            }
        }
        Ok(None)
    }

    fn sign_in(&mut self, url: &str, prompt: impl Fn()) -> Result<String> {
        if !self.settings.choose_account {
            self.start(true, url)?;
            if let Some(account) = self.wait_for_mail(false)? {
                return Ok(account);
            }
        }
        self.start(false, url)?;
        prompt();
        self.wait_for_mail(true)?
            .context("Outlook sign-in timed out. Try again.")?;
        self.start(true, url)?;
        if let Some(account) = self.wait_for_mail(false)? {
            return Ok(account);
        }
        // A session-only sign-in cannot survive a browser restart. Keep that window alive.
        self.start(false, url)?;
        let account = self
            .wait_for_mail(true)?
            .context("Outlook sign-in timed out. Try again.")?;
        self.page()?.minimize()?;
        Ok(account)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn save(&mut self) -> Result<()> {
        let profile = self.profile.as_mut().context("Signed out.")?;
        self.settings.name.clone_from(&self.account);
        if self.settings.remember {
            if let Err(error) = self.settings.save() {
                if profile.pending.is_some() {
                    self.settings.remember = false;
                }
                return Err(error);
            }
            if let Some(dir) = profile.pending.take() {
                let _ = dir.keep();
            }
        }
        Ok(())
    }

    pub fn restore_cache(&mut self) -> Result<()> {
        if let Some(path) = Snapshot::path(&self.settings).filter(|path| path.is_file()) {
            self.cache = Some(Box::new(Snapshot::load(&path, &self.account)?));
        }
        Ok(())
    }

    pub fn update_cache(&mut self, update: impl FnOnce(&mut Snapshot) -> bool) -> Result<()> {
        if let Some(cache) = &mut self.cache {
            if update(cache) {
                Snapshot::store(&self.settings, Some(cache))?;
            }
        }
        Ok(())
    }

    fn list(
        &mut self,
        folder: Folder,
        query: String,
        next: Option<String>,
        tab: Option<InboxTab>,
    ) -> Result<Reply> {
        let url = self.url("mail", folder.id());
        if self.page.as_mut().is_none_or(Page::closed) {
            self.start(true, &url)?;
            self.viewing = false;
        } else if self.viewing {
            bail!("Close the Outlook browser window and refresh to return to the native inbox.");
        } else {
            self.page()?.select_calendar(false)?;
            if self.composing
                || (self.folder != folder && !matches!(folder, Folder::Custom(_)))
                || (!self.query.is_empty() && query != self.query)
            {
                self.page()?.navigate(&url)?;
                self.query.clear();
                self.composing = false;
            }
        }
        let account=self.wait_for_mail(false)?.context("Outlook needs your attention. Open Outlook to continue, then close its window and refresh.")?;
        self.verify_mailbox(&account)?;
        let search = next.is_none() || self.query != query;
        if search && !query.is_empty() {
            self.query.clone_from(&query);
        }
        self.select_mail(&folder, tab, &query, search)?;
        self.folder = folder;
        let page = self.mail_page(&self.folder.clone(), &query, next.as_deref())?;
        self.tab = page.tab;
        // Calendar loads alongside Mail. An unavailable calendar must not block the inbox.
        let _ = self.prepare_calendar();
        self.live.reset(&page, next.is_some());
        Ok(Reply::Messages(page, next.is_some()))
    }

    /// Describes the open page with every private word masked, for fixing layout changes.
    fn layout_report(&mut self) -> Result<String> {
        let script = format!(
            "({})({})",
            include_str!("outlook/structure.js"),
            include_str!("outlook/extras.js")
        );
        let report = self.mail()?.evaluate(&script)?;
        let report = report.as_str().context("Open a message first.")?;
        let stage = self.stopped.as_deref().unwrap_or("none");
        Ok(format!("STOPPED {stage}\n{report}"))
    }

    fn select_mail(
        &mut self,
        folder: &Folder,
        tab: Option<InboxTab>,
        query: &str,
        search: bool,
    ) -> Result<()> {
        if let Folder::Custom(name) = folder {
            let result = self.page()?.read("folder", name)?;
            ensure!(
                result["state"] == "selected",
                "Outlook could not open this folder."
            );
        }
        if let Some(tab) = tab.filter(|_| *folder == Folder::Inbox && query.is_empty()) {
            let result = self.page()?.run("tab", "", json!(tab))?;
            ensure!(
                result["state"] == "selected",
                "This inbox tab is unavailable."
            );
        }
        if !query.is_empty() && search {
            let result = self.page()?.read("search", query)?;
            ensure!(
                result["state"] == "results",
                "Could not verify an all-folders search in Outlook. Clear search and try again."
            );
        }
        Ok(())
    }

    fn mail_page(&mut self, folder: &Folder, query: &str, next: Option<&str>) -> Result<Messages> {
        let action = if next.is_some() { "more" } else { "list" };
        let start = Instant::now();
        loop {
            let data = self.page()?.read(action, next.unwrap_or(""))?;
            ensure!(data["state"] == "mail", "Outlook is loading. Try Refresh.");
            let items = data["items"]
                .as_array()
                .context("Could not read the Outlook message list.")?;
            if !items.is_empty() || start.elapsed() >= Duration::from_secs(3) {
                return Self::messages(folder, data, query.to_owned());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn prepare_calendar(&mut self) -> Result<()> {
        if self.calendar_week.is_none() {
            let url = self.url("calendar", "view/week");
            self.page()?.open_calendar(&url)?;
            self.calendar_week = Some(monday(Local::now().date_naive()));
        }
        Ok(())
    }

    fn discard_calendar(&mut self) {
        self.calendar_week = None;
        if let Some(page) = &mut self.page {
            page.close_calendar();
        }
    }

    fn week(&mut self, date: NaiveDate) -> Result<Reply> {
        if self.page.as_mut().is_none_or(Page::closed) {
            self.start(true, &self.url("mail", self.folder.id()))?;
            self.viewing = false;
        }
        ensure!(
            !self.viewing,
            "Close the Outlook window before opening Calendar."
        );
        let target = monday(date);
        let today = monday(Local::now().date_naive());
        if target == today
            && self
                .calendar_week
                .is_some_and(|week| (week - today).num_weeks().abs() > 1)
        {
            self.discard_calendar();
        }
        self.prepare_calendar()?;
        let result = self.read_week(date);
        if result.is_err() {
            // Refresh must create a working tab even if the old document stalled or crashed.
            self.discard_calendar();
        }
        result
    }

    fn read_week(&mut self, date: NaiveDate) -> Result<Reply> {
        self.page()?.select_calendar(true)?;
        let current = self.calendar_week.context("Calendar unavailable.")?;
        let reply = self.scan_week(current, date)?;
        self.calendar_week = Some(monday(date));
        Ok(reply)
    }

    fn scan_week(&mut self, mut current: NaiveDate, date: NaiveDate) -> Result<Reply> {
        let target = monday(date);
        let start = Instant::now();
        let mut previous = serde_json::Value::Null;
        let mut stable = Instant::now();
        loop {
            let direction = (target - current).num_weeks().signum();
            let mut data = self.page()?.read("calendar", &direction.to_string())?;
            let cards = data["events"].take();
            let state = data["state"].as_str().unwrap_or("loading");
            match state {
                "week" => {
                    let empty = cards.as_array().context("Could not read the calendar entries.")?.is_empty();
                    if previous != cards {
                        previous = cards;
                        stable = Instant::now();
                    } else if !empty || stable.elapsed() >= Duration::from_millis(800) {
                        let events = events_in_week(cards, target)?;
                        // Week navigation is asynchronous. Ignore cards from the old week.
                        if empty || !events.is_empty() {
                            return Ok(Reply::Week(date, events));
                        }
                    }
                }
                "moved" => {
                    current += chrono::Duration::weeks(direction);
                    previous = serde_json::Value::Null;
                }
                "login" if start.elapsed() >= Duration::from_secs(3) => bail!("Your Outlook session expired. Sign in again to load Calendar."),
                "unsupported" => bail!("Could not read the calendar layout. Check that Outlook uses English or Swedish week view."),
                "navigation" if start.elapsed() >= Duration::from_secs(3) => bail!("Outlook’s week controls are unavailable. Try Refresh."),
                _ => previous = serde_json::Value::Null,
            }
            if start.elapsed() >= Duration::from_secs(12) {
                bail!(match state {
                    "layout" =>
                        "Outlook loaded, but no week view was found. Refresh to reopen Calendar.",
                    "week" => "Outlook is showing a different week. Choose Today or Refresh.",
                    "redirect" => "Outlook redirected away from Calendar. Refresh to reopen it.",
                    _ => "Outlook is still loading. Refresh to reopen Calendar.",
                });
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn mail(&mut self) -> Result<&mut Page> {
        ensure!(
            !self.viewing,
            "Close the Outlook window and refresh to continue."
        );
        let page = self.page()?;
        page.select_calendar(false)?;
        Ok(page)
    }

    fn wait_for_suggestions(
        &mut self,
        query: &str,
        args: serde_json::Value,
        cancelled: impl Fn() -> bool,
    ) -> Result<serde_json::Value> {
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline && !self.cancelled.load(Ordering::Relaxed) && !cancelled() {
            let data = self.page()?.run("suggest", query, args.clone())?;
            if let Some(account) = data["account"].as_str().filter(|s| !s.is_empty()) {
                self.verify_mailbox(account)?;
                return Ok(data);
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        bail!("Outlook did not finish loading.")
    }

    pub fn suggest(&mut self, query: &str, cancelled: impl Fn() -> bool) -> Result<Vec<Recipient>> {
        ensure!(
            (2..=128).contains(&query.chars().count())
                && !query.contains([',', ';', '<', '>'])
                && !query.chars().any(char::is_control),
            "Invalid recipient search."
        );
        ensure!(!cancelled(), "Recipient search cancelled.");
        ensure!(
            self.embedded.is_none() && self.page()?.hidden(),
            "Outlook is busy."
        );
        let info = self.mail()?.read("identity", "")?;
        let name = info["account"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Outlook is busy.")?;
        self.verify_mailbox(name)?;
        let args = json!({"account":name});
        let mut data = serde_json::Value::Null;
        if self.query.is_empty() && !self.composing {
            // Outlook ignores people searches in an unfocused tab, even in headless mode.
            self.page()?.call("Page.bringToFront", json!({}))?;
            data = self.page()?.run("suggest", query, args.clone())?;
        }
        // Keep any mailbox search intact and reuse a separate tab while typing.
        if data.is_null() && !cancelled() {
            let url = self.url("mail", "inbox");
            self.page()?.open_picker(&url)?;
            let result = self.wait_for_suggestions(query, args, &cancelled);
            if result.is_ok() || cancelled() {
                self.page()?.park_picker();
            } else {
                self.page()?.close_tool();
            }
            data = result?;
        }
        ensure!(
            data["account"]
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case(name)),
            "Outlook account changed."
        );
        let mut people: Vec<Recipient> = serde_json::from_value(data["people"].take())?;
        people.retain(|p| crate::mail::valid_address(p.email()));
        Ok(people)
    }

    fn prepare_message(&mut self, form: Compose, mode: &str) -> Result<Reply> {
        self.page()?.close_picker();
        if mode == "draft" {
            form.validate(false)?;
        } else {
            form.validate_live()?;
        }
        let (kind, id) = match &form.kind {
            ComposeKind::New => ("new", ""),
            ComposeKind::Reply(id) => ("reply", id.as_str()),
            ComposeKind::ReplyAll(id) => ("replyAll", id.as_str()),
            ComposeKind::Forward(id) => ("forward", id.as_str()),
            ComposeKind::Draft(_) => bail!("Edit existing drafts in Open Outlook."),
        };
        if self.composing {
            self.list(self.folder.clone(), self.query.clone(), None, self.tab)?;
        }
        if !id.is_empty() {
            let data = self.mail()?.read("open", id)?;
            ensure!(
                data["state"] == "opened",
                "Reopen the original conversation before replying or forwarding."
            );
        }
        let identity = self.mail()?.read("identity", "")?;
        if let Some(account) = identity["account"].as_str() {
            self.verify_mailbox(account)?;
        }
        let mut files = Vec::new();
        for (index, file) in form.files.iter().enumerate() {
            let size = file.data.len();
            files.push(json!({"name":file.name,"size":size}));
            for offset in (0..size.max(1)).step_by(512 * 1024) {
                let chunk = &file.data[offset..(offset + 512 * 1024).min(size)];
                let data = base64::engine::general_purpose::STANDARD.encode(chunk);
                let result = self.mail()?.run(
                    "upload",
                    "",
                    json!({"index":index,"offset":offset,"data":data}),
                )?;
                ensure!(
                    result["length"] == offset + chunk.len(),
                    "Could not prepare an attachment. Nothing was sent."
                );
            }
        }
        let rich = if form.styles.iter().any(|b| *b != 0) {
            crate::mail::runs(&form.text, &form.styles).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        self.composing = true;
        let data = self.mail()?.run(
            "prepare",
            id,
            json!({
                "kind":kind, "to":form.to, "cc":form.cc, "bcc":form.bcc,
                "subject":form.subject, "text":form.text, "rich":rich, "files":files,
                "mode":mode, "receipt":form.receipt, "omitSignature":form.omit_signature
            }),
        )?;
        let pane = match data["state"].as_str() {
            Some("draft") => Some("Save in Outlook Drafts"),
            Some("schedule") => Some("Choose a delivery time in Outlook"),
            Some("menu") => Some("Choose Schedule send from the Send menu"),
            Some("receipt") => Some("Check read receipt in Outlook Options before sending"),
            Some("recipients") => {
                Some("Check the recipients and finish in Outlook. Nothing was sent.")
            }
            Some("check") => Some("Check the draft and finish in Outlook. Nothing was sent."),
            Some("editor") => {
                Some("Check the message fields in Outlook. Your original is still open.")
            }
            Some("existing") => {
                Some("An Outlook draft is already open. Your message is unchanged.")
            }
            Some("command") => {
                bail!("Could not open the Outlook editor. Refresh your mailbox and try again.")
            }
            _ => None,
        };
        if let Some(title) = pane {
            return Ok(self.embed(crate::view::View::Prepared(title)));
        }
        let summary = data["review"].as_str().context(
            "Could not verify the Outlook draft. Nothing was sent. Check Drafts in Open Outlook.",
        )?;
        Ok(Reply::Review(summary.to_owned()))
    }

    fn change(&mut self, id: &str, change: &Change) -> Result<()> {
        let action = match change {
            Change::Read(true) => "read",
            Change::Read(false) => "unread",
            Change::Flag(true) => "flag",
            Change::Flag(false) => "unflag",
            Change::Pin(true) => "pin",
            Change::Pin(false) => "unpin",
            Change::Category(..) => "category",
            Change::Snooze(_) => "snooze",
            Change::Report { phishing: true } => "phishing",
            Change::Report { phishing: false } => "spam",
            Change::Move(Folder::Trash)
                if self.query.is_empty()
                    && !matches!(self.folder, Folder::Trash | Folder::Junk) =>
            {
                "delete"
            }
            Change::Move(Folder::Custom(_)) => "custom",
            Change::Move(to) => to.id(),
        };
        let args = match change {
            Change::Move(Folder::Custom(name)) => json!({"custom":name}),
            Change::Category(name, on) => json!({"action":action,"name":name,"on":on}),
            Change::Snooze(when) => json!({"action":action,"when":when}),
            _ => json!(action),
        };
        self.live.silence |= matches!(change, Change::Read(false) | Change::Move(Folder::Inbox));
        let data = self.mail()?.run("change", id, args)?;
        ensure!(
            data["state"] == "changed",
            "Outlook could not confirm the change. Refresh to check the message."
        );
        Ok(())
    }

    pub fn perform(&mut self, request: Request) -> Result<Reply> {
        ensure!(
            self.embedded.is_none()
                || matches!(
                    request,
                    Request::Render(_) | Request::Back | Request::Disconnect
                ),
            "Return to Rusty Outlook first."
        );
        let expand = matches!(request, Request::Expand(_));
        match request {
            Request::Mcp(_) | Request::Signature | Request::Suggest(..) => {
                bail!("Use the mailbox worker.")
            }
            Request::Profile => Ok(Reply::Profile(self.account.clone())),
            Request::Offline(mut data) => {
                Snapshot::store(&self.settings, data.as_deref_mut())?;
                self.cache = data;
                Ok(Reply::Offline(self.cache.is_some()))
            }
            Request::PrefetchWeek {
                date,
                passive: true,
            } => {
                // A background reminder check must never navigate, wait for a grid, or take focus.
                ensure!(
                    !self.viewing && !self.composing && self.calendar_week == Some(monday(date)),
                    "Calendar unavailable."
                );
                let mut data = self.page()?.watch(true)?;
                ensure!(data["state"] == "week", "Calendar is not ready.");
                let items = events_in_week(data["events"].take(), monday(date))?;
                Ok(Reply::Week(date, items))
            }
            Request::Week(date) | Request::PrefetchWeek { date, .. } => self.week(date),
            Request::List {
                folder,
                query,
                next,
                tab,
            } => self.list(folder, query, next, tab),
            Request::Sort(sort) => {
                let data = self.mail()?.run("sort", "", json!(sort))?;
                ensure!(
                    data["state"] == "sorted",
                    "Outlook did not offer this sort order."
                );
                let Reply::Messages(messages, _) =
                    self.list(self.folder.clone(), String::new(), None, self.tab)?
                else {
                    unreachable!()
                };
                Ok(Reply::Sorted(sort, messages))
            }
            Request::SaveEvent(form) => self.review_event(form),
            Request::RemoveEvent(id) => {
                let date = self
                    .calendar_week
                    .context("Reopen the event before removing it.")?;
                self.show(crate::view::View::Appointment {
                    date,
                    id,
                    action: crate::view::EventAction::Remove,
                })
            }
            Request::CreateFolder(name) => {
                let result = self.mail()?.read("createFolder", &name)?;
                ensure!(
                    result["state"] == "created",
                    "Outlook could not create the folder."
                );
                Ok(Reply::FolderCreated(Folder::Custom(name)))
            }
            Request::Open(id) | Request::Expand(id) => {
                let action = if expand { "expand" } else { "open" };
                let mut data = self.mail()?.read(action, &id)?;
                if data["state"] == "stopped" {
                    // The message is selected now, so a slow one is often ready the second time.
                    data = self.mail()?.read(action, &id)?;
                }
                self.stopped = data["stage"].as_str().map(str::to_owned);
                ensure!(data["state"] == "opened", "This conversation is unavailable in the reading pane. Refresh or open Outlook.");
                let html = data["html"].take();
                let mut detail: Detail = serde_json::from_value(data)?;
                self.html = html
                    .as_str()
                    .filter(|html| !html.is_empty())
                    .map(|html| (id.clone(), html.to_owned()));
                detail.html = self.html.is_some() && self.page()?.hidden();
                // Outlook may defer marking a message read until the selection changes.
                // Keep the opened body available even when the change cannot be confirmed.
                if detail.read == Some(false) {
                    detail.read = Some(self.change(&id, &Change::Read(true)).is_ok());
                }
                detail.id = id;
                Ok(Reply::Opened(detail))
            }
            Request::Draw {
                id,
                width,
                scale,
                dark,
            } => {
                let html = self.html.take().filter(|(open, _)| *open == id);
                // The simplified text stays on screen when drawing fails.
                let drawn = match (&html, &mut self.page) {
                    (Some((_, html)), Some(page)) => page
                        .draw(html, width.clamp(320, 2000), scale.clamp(1., 2.), dark)
                        .ok(),
                    _ => None,
                };
                self.html = html;
                Ok(Reply::Drawn(id, drawn))
            }
            Request::LayoutReport(path) => {
                let report = self.layout_report()?;
                std::fs::write(&path, report)?;
                Ok(Reply::Downloaded(path))
            }
            Request::Change(id, change) => {
                self.change(&id, &change)?;
                Ok(Reply::Changed(id, change))
            }
            Request::Write(form, send) => {
                self.prepare_message(*form, if send { "send" } else { "draft" })
            }
            Request::Schedule(form) => self.prepare_message(*form, "schedule"),
            Request::ConfirmSend => {
                ensure!(self.composing, "Review the message before sending.");
                let result = self
                    .mail()?
                    .read("send", "")
                    .context("Check Sent before retrying.")?;
                ensure!(
                    result["state"] != "changed",
                    "The Outlook draft changed after review. Nothing was sent. Review it again."
                );
                ensure!(
                    result["state"] == "sent",
                    "Sending was not confirmed. Check Sent and Drafts before trying again."
                );
                self.composing = false;
                Ok(Reply::Written(true))
            }
            Request::Download {
                message,
                file,
                path,
            } => {
                self.mail()?.download(&message, &file, &path)?;
                Ok(Reply::Downloaded(path))
            }
            Request::Show(view) => self.show(view),
            Request::Render(update) => {
                let view = self.embedded.as_mut().context("This view is closed.")?;
                let page = self.page.as_mut().context("Outlook closed.")?;
                view.render(page, update).map(Reply::Frame)
            }
            Request::Back => self.back(),
            Request::ViewOutlook => {
                let url = self.url("mail", self.folder.id());
                if self.viewing && !self.page()?.closed() {
                    self.page()?.new_window(&url)?;
                } else {
                    self.start(false, &url)?;
                    self.viewing = true;
                }
                Ok(Reply::ViewingOutlook)
            }
            Request::Disconnect => {
                self.page = None;
                self.profile = None;
                if self.settings.remember {
                    self.settings.forget()?;
                }
                Ok(Reply::Disconnected)
            }
        }
    }
}
