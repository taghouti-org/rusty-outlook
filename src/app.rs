mod accounts;
mod agenda;
mod commands;
mod contacts;
mod desktop;
mod drafts;
mod editor;
mod folders;
mod inbox;
mod notify;
mod offline;
mod personal;
mod preferences;
mod rich;
mod search;
mod style;
mod tray;
mod view;
mod welcome;

#[cfg(test)]
mod tests;

use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate};
use eframe::egui;
use egui_phosphor::regular as icon;

use crate::calendar::{Appointment, EventForm};
use crate::mail::{Compose, Detail, Flag, Folder};
use crate::service::{Activity, Change, Event, Messages, Reply, Request, Start, Worker};
use crate::session::Settings;
use crate::text::t;
use crate::Launch;
pub use accounts::Desktop;
use preferences::Preferences;

#[derive(Default, PartialEq, Eq)]
enum Screen {
    #[default]
    Welcome,
    Mail,
    Calendar,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum MailView {
    All,
    Unread,
    Flagged,
    Attachments,
    Pinned,
}

enum Editor {
    Letter(Compose),
    Event(EventForm),
}

enum Confirmation {
    Send(String),
    Delay(Instant),
    Discard,
    Apply(Vec<String>, Change),
    Close,
    SignOut,
    Forget,
    DeleteEvent(String),
}

pub struct Outlook {
    settings: Settings,
    start_calendar: bool,
    has_saved_login: bool,
    show_accounts: bool,
    prefs: Preferences,
    personal: personal::Personal,
    signature: editor::Signature,
    offline: Option<offline::Viewer>,
    cache_enabled: bool,
    new_folder: Option<String>,
    shared: Option<String>,
    contacts: Option<contacts::AddressBook>,
    suggestions: contacts::Suggestions,
    panel: Option<view::Panel>,
    commands: commands::Commands,
    show_preferences: bool,
    worker: Option<Worker>,
    mcp: Option<crate::mcp::Server>,
    mcp_error: Option<String>,
    demo: bool,
    smoke_test: bool,
    /// Empty until the first check. None where the app doesn't update itself.
    update_status: Option<String>,
    notices: desktop::Notices,
    go_to: Option<desktop::Destination>,
    check_updates: bool,
    prompt: bool,
    account: String,
    busy: Option<Activity>,
    error: Option<String>,
    notice: Option<(String, Instant)>,
    screen: Screen,
    messages: Messages,
    detail: Option<Detail>,
    filter: String,
    advanced: Option<crate::search::Search>,
    mail_view: MailView,
    paged: bool,
    last_sync: Instant,
    reminders: desktop::Reminders,
    refreshing: bool,
    date: NaiveDate,
    calendar: agenda::Calendar,
    events: Vec<Appointment>,
    event_id: Option<String>,
    editor: Option<Editor>,
    editor_visible: bool,
    recovery: drafts::Recovery,
    local_drafts: Option<Vec<drafts::LocalDraft>>,
    confirm: Option<Confirmation>,
    closing: bool,
    outlook_window: bool,
}

fn adjust_count(folders: &mut [crate::mail::FolderEntry], folder: &Folder, added: bool) {
    if let Some(count) = folders
        .iter_mut()
        .find(|f| f.folder == *folder)
        .and_then(|f| f.unread.as_mut())
    {
        *count = if added {
            count.saturating_add(1)
        } else {
            count.saturating_sub(1)
        };
    }
}

impl Outlook {
    pub fn new(ctx: &egui::Context, launch: Launch) -> Self {
        style::configure(ctx);
        let settings = if matches!(launch, Launch::Demo | Launch::SmokeTest) {
            Settings::default()
        } else {
            Settings::stored()
        };
        let mut app = Self::signed_out(settings);
        if !matches!(launch, Launch::Demo | Launch::SmokeTest) {
            app.prefs = Preferences::load();
        }
        app.prefs.apply(ctx);
        app.settings.choose_account = launch == Launch::Accounts;
        app.smoke_test = launch == Launch::SmokeTest;
        app.start_calendar = launch == Launch::Calendar;
        if launch == Launch::Demo {
            app.connect(ctx, Start::Demo);
        } else if launch == Launch::Offline {
            app.work_offline();
        } else if app.settings.remember && launch != Launch::Accounts {
            app.connect(ctx, Start::Restore);
        }
        app
    }

    fn signed_out(settings: Settings) -> Self {
        Self {
            has_saved_login: settings.remember,
            show_accounts: false,
            prefs: Preferences::default(),
            personal: personal::Personal::default(),
            signature: Default::default(),
            offline: None,
            cache_enabled: false,
            new_folder: None,
            shared: None,
            contacts: None,
            suggestions: Default::default(),
            panel: None,
            commands: commands::Commands::default(),
            show_preferences: false,
            settings,
            start_calendar: false,
            worker: None,
            mcp: None,
            mcp_error: None,
            demo: false,
            smoke_test: false,
            update_status: None,
            notices: Default::default(),
            go_to: None,
            check_updates: false,
            prompt: false,
            account: String::new(),
            busy: None,
            error: None,
            notice: None,
            screen: Screen::Welcome,
            messages: Messages::default(),
            detail: None,
            filter: String::new(),
            advanced: None,
            mail_view: MailView::All,
            paged: false,
            last_sync: Instant::now(),
            reminders: Default::default(),
            refreshing: false,
            date: Local::now().date_naive(),
            calendar: Default::default(),
            events: Vec::new(),
            event_id: None,
            editor: None,
            editor_visible: false,
            recovery: Default::default(),
            local_drafts: None,
            confirm: None,
            closing: false,
            outlook_window: false,
        }
    }

    fn connect(&mut self, ctx: &egui::Context, start: Start) {
        self.error = None;
        self.signature = Default::default();
        self.suggestions = Default::default();
        self.demo = start == Start::Demo;
        self.busy = Some(match start {
            Start::Demo => Activity::Working("Opening demo…"),
            Start::SignIn | Start::Restore => Activity::BrowserSignIn,
            Start::Forget => Activity::SigningOut,
        });
        self.worker = Some(Worker::start(ctx, self.settings.clone(), start));
    }

    fn tell(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn request(&mut self, request: Request) {
        if self.busy.is_some() {
            return;
        }
        self.refreshing = false;
        if matches!(request, Request::Disconnect) {
            self.mcp = None;
        }
        let Some(worker) = &self.worker else {
            if matches!(request, Request::Disconnect) {
                self.apply(Reply::Disconnected);
            } else {
                self.error = Some("The mailbox connection closed. Please sign in again.".into());
            }
            return;
        };
        let activity = request.activity();
        self.error = None;
        match worker.send(request) {
            Ok(()) => self.busy = Some(activity),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn list(&mut self, folder: Folder) {
        self.request(Request::List {
            tab: None,
            folder,
            query: String::new(),
            next: None,
        });
    }

    fn search(&mut self) {
        self.request(Request::List {
            folder: self.messages.folder.clone(),
            tab: None,
            query: self.filter.trim().to_owned(),
            next: None,
        });
    }

    fn clear_search(&mut self) {
        self.filter.clear();
        if !self.messages.query.is_empty() {
            self.list(self.messages.folder.clone());
        }
    }

    fn refresh(&mut self) {
        if self.busy.is_some() {
            return;
        }
        self.last_sync = Instant::now();
        match self.screen {
            Screen::Calendar => {
                self.calendar.invalidate();
                self.request(Request::Week(self.date))
            }
            Screen::Mail => self.request(Request::List {
                folder: self.messages.folder.clone(),
                tab: self.messages.tab,
                query: self.messages.query.clone(),
                next: None,
            }),
            Screen::Welcome => (),
        }
        self.refreshing = self.busy.is_some();
    }

    fn new_item(&mut self) {
        if self.outlook_window {
            return;
        }
        match self.screen {
            Screen::Calendar => self.editor = Some(Editor::Event(EventForm::new(self.date))),
            Screen::Mail => {
                self.editor = Some(Editor::Letter(Compose::default()));
            }
            _ => (),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Id, Key, Modifiers};
        if self.busy.is_some()
            || self.show_preferences
            || self.commands.step.is_some()
            || self.new_folder.is_some()
            || self.shared.is_some()
            || self.contacts.is_some()
            || self.local_drafts.is_some()
            || self.advanced.is_some()
            || self.show_accounts
            || self.confirm.is_some()
            || self.screen == Screen::Welcome
        {
            return;
        }
        let pressed = |modifiers, key| ctx.input_mut(|input| input.consume_key(modifiers, key));
        if self.editor.is_some() {
            if pressed(Modifiers::NONE, Key::Escape) && !self.suggestions.dismiss() {
                self.confirm = Some(Confirmation::Discard);
            }
            return;
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            self.new_item();
        } else if pressed(Modifiers::NONE, Key::F5) {
            self.refresh();
        } else if self.screen == Screen::Mail {
            if !ctx.wants_keyboard_input() && pressed(Modifiers::COMMAND, Key::A) {
                self.select_all();
            } else if pressed(Modifiers::COMMAND, Key::F) {
                if ctx.screen_rect().width() < inbox::SPLIT_WIDTH {
                    self.detail = None;
                }
                ctx.memory_mut(|mem| mem.request_focus(Id::new("mail-filter")));
            } else if pressed(Modifiers::NONE, Key::Escape) {
                if !self.commands.selected.is_empty() {
                    self.commands.reset_selection();
                } else if !self.filter.is_empty() || !self.messages.query.is_empty() {
                    self.clear_search();
                } else {
                    self.detail = None;
                }
            } else if !self.outlook_window
                && (self.messages.folder != Folder::Sent || !self.messages.query.is_empty())
                && pressed(Modifiers::COMMAND, Key::R)
            {
                if let Some(message) = self.messages.items.iter().find(|msg| {
                    !msg.is_draft && self.detail.as_ref().is_some_and(|d| d.id == msg.id)
                }) {
                    self.editor = Some(Editor::Letter(Compose::reply(message)));
                }
            }
        }
    }

    fn poll(&mut self) {
        while let Some(worker) = &self.worker {
            let event = match worker.events.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.busy = None;
                    self.refreshing = false;
                    self.worker = None;
                    self.mcp = None;
                    self.error =
                        Some("The mailbox connection closed. Please sign in again.".into());
                    break;
                }
            };
            match event {
                Event::Prompt => self.prompt = true,
                Event::Account(settings) => {
                    if let Some(commands) = worker.mailbox() {
                        match crate::mcp::Server::restore(&settings, commands) {
                            Ok(server) => self.mcp = server,
                            Err(error) => self.mcp_error = Some(error.to_string()),
                        }
                    }
                    self.cache_enabled =
                        crate::offline::Snapshot::path(&settings).is_some_and(|p| p.is_file());
                    self.personal = personal::Personal::load(&settings);
                    self.signature.loading = true;
                    self.settings = settings;
                }
                Event::Connected => {
                    self.busy = None;
                    self.prompt = false;
                    self.request(Request::Profile);
                }
                Event::Update(page, arrived) => self.update_mail(page, arrived),
                Event::Warning(message) => self.tell(message),
                Event::Signature(value) => self.receive_signature(value),
                Event::WeekPreview(date, result) => self.calendar.preview(date, result),
                Event::Finished(result) => {
                    let busy = self.busy.take();
                    match result {
                        Ok(reply) => self.apply(reply),
                        Err(error) => {
                            self.refreshing = false;
                            self.commands.cancel();
                            if busy == Some(Activity::SigningOut) {
                                self.apply(Reply::Disconnected);
                            }
                            if self.screen == Screen::Welcome {
                                if busy == Some(Activity::Profile) {
                                    self.tell(format!(
                                        "{} {error}",
                                        t("Could not load the account name.")
                                    ));
                                    self.apply(Reply::Profile("Microsoft account".into()));
                                    continue;
                                }
                                self.prompt = false;
                                self.worker = None;
                            }
                            self.error = Some(format!("{error:#}"));
                        }
                    }
                }
            }
        }
    }

    fn apply(&mut self, reply: Reply) {
        match reply {
            Reply::Offline(enabled) => {
                self.cache_enabled = enabled;
                self.tell(style::t(if enabled {
                    "Offline copy saved."
                } else {
                    "Offline copy removed."
                }));
            }
            Reply::Profile(name) => {
                self.account = name;
                if self.start_calendar {
                    self.screen = Screen::Calendar;
                    self.request(Request::Week(self.date));
                } else {
                    self.screen = Screen::Mail;
                    self.list(Folder::Inbox);
                }
            }
            Reply::Sorted(sort, page) => {
                self.commands.sort = sort;
                self.commands.reverse = false;
                return self.apply(Reply::Messages(page, false));
            }
            Reply::Messages(page, append) => {
                self.outlook_window = false;
                let first_demo = self.demo
                    && self.messages.items.is_empty()
                    && page.folder == Folder::Inbox
                    && page.query.is_empty();
                self.last_sync = Instant::now();
                self.paged = append;
                if append {
                    self.messages.append(page);
                } else {
                    if self.messages.folder != page.folder || self.messages.query != page.query {
                        self.commands.sort = crate::mail::Sort::Date;
                        self.commands.reverse = false;
                    }
                    if self.messages.tab != page.tab
                        || self.screen != Screen::Mail
                        || page.folder != self.messages.folder
                        || self.messages.query != page.query
                    {
                        self.commands.reset_selection();
                        self.mail_view = MailView::All;
                        self.filter.clone_from(&page.query);
                        self.detail = None;
                    }
                    if self
                        .detail
                        .as_ref()
                        .is_some_and(|d| !page.items.iter().any(|m| m.id == d.id))
                    {
                        self.detail = None;
                    }
                    self.screen = Screen::Mail;
                    self.commands
                        .selected
                        .retain(|id| page.items.iter().any(|m| &m.id == id));
                    self.messages = page;
                    if first_demo {
                        if let Some(first) = self.messages.items.first() {
                            self.request(Request::Open(first.id.clone()));
                        }
                    }
                }
            }
            Reply::Showing(view) => self.panel = Some(view::Panel::new(view)),
            Reply::Frame(frame) => {
                if let Some(panel) = self.panel.as_mut() {
                    panel.receive(frame);
                }
            }
            Reply::Returned => {
                if let Some(panel) = self.panel.take() {
                    if panel.done && matches!(panel.view, crate::view::View::Prepared(_)) {
                        self.editor = None;
                        self.remove_recovery();
                        self.tell("Check Outlook Drafts or Sent to confirm the result.");
                    }
                    if let crate::view::View::ReviewEvent(date) = panel.view {
                        if panel.done {
                            self.editor = None;
                            self.date = date;
                            self.tell("Check Calendar to confirm your changes.");
                        }
                    }
                    if !panel.view.read_only() {
                        self.refresh();
                    }
                }
            }
            Reply::ViewingOutlook => {
                self.outlook_window = true;
                self.events.clear();
                self.tell(
                    "Close the Outlook window and choose Refresh to return to Rusty Outlook.",
                );
            }
            Reply::FolderCreated(folder) => self.list(folder),
            Reply::Opened(mut detail) => {
                if let Some(read) = detail.read {
                    if !read {
                        self.tell(
                            "Outlook couldn’t confirm the read status. Use Mark read to retry.",
                        );
                    }
                    if self.mail_view != MailView::Unread {
                        detail.read = None;
                    }
                    if let Some(row) = self
                        .messages
                        .items
                        .iter_mut()
                        .find(|row| row.id == detail.id)
                    {
                        if row.is_read != read && self.messages.query.is_empty() {
                            adjust_count(&mut self.messages.folders, &self.messages.folder, !read);
                        }
                        row.is_read = read;
                    }
                }
                self.detail = Some(detail);
            }
            Reply::Drawn(id, document) => {
                if let Some(detail) = self.detail.as_mut().filter(|d| d.id == id) {
                    if document.is_some() {
                        detail.drawn = document;
                    }
                }
            }
            Reply::Changed(id, change) => {
                if let Some(row) = self.messages.items.iter_mut().find(|row| row.id == id) {
                    match change {
                        Change::Read(read) => {
                            if row.is_read != read && self.messages.query.is_empty() {
                                adjust_count(
                                    &mut self.messages.folders,
                                    &self.messages.folder,
                                    !read,
                                );
                            }
                            row.is_read = read;
                            if let Some(detail) = self.detail.as_mut().filter(|d| d.id == id) {
                                detail.read = None;
                            }
                        }
                        Change::Flag(on) => {
                            row.flag = on.then(|| Flag {
                                flag_status: "flagged".into(),
                            })
                        }
                        Change::Pin(on) => row.pinned = on,
                        Change::Category(name, on) => row.categorize(&name, on),
                        Change::Move(_) | Change::Report { .. } | Change::Snooze(_) => {
                            let to = match change {
                                Change::Move(to) => to,
                                Change::Snooze(_) => Folder::Snoozed,
                                _ => Folder::Junk,
                            };
                            if !row.is_read && self.messages.query.is_empty() {
                                adjust_count(
                                    &mut self.messages.folders,
                                    &self.messages.folder,
                                    false,
                                );
                                adjust_count(&mut self.messages.folders, &to, true);
                            }
                            self.messages.items.retain(|row| row.id != id);
                            if self.detail.as_ref().is_some_and(|d| d.id == id) {
                                self.detail = None;
                            }
                            self.tell(format!("{} {}.", t("Moved to"), to.display()));
                        }
                    }
                }
                self.commands.selected.remove(&id);
                self.next_change();
            }
            Reply::Review(summary) => {
                self.confirm = Some(Confirmation::Send(crate::text::send_review(summary)))
            }
            Reply::Written(sent) => {
                self.editor = None;
                self.remove_recovery();
                self.detail = None;
                self.tell(if !self.demo {
                    "Submitted to Outlook. Check Sent for confirmation."
                } else if sent {
                    "Demo message saved in Sent."
                } else {
                    "Draft saved."
                });
                self.refresh();
            }
            Reply::Downloaded(path) => self.tell(format!("{} {}", t("Saved"), path.display())),
            Reply::Week(date, events) => {
                self.calendar.preview(date, Ok(events.clone()));
                self.outlook_window = false;
                self.last_sync = Instant::now();
                if self.date != date
                    || !events.iter().any(|e| self.event_id.as_ref() == Some(&e.id))
                {
                    self.event_id = None;
                }
                self.date = date;
                self.screen = Screen::Calendar;
                self.events = events;
            }
            Reply::SavedEvent(date) => {
                self.calendar.invalidate();
                self.editor = None;
                self.tell("Event saved.");
                self.request(Request::Week(date));
            }
            Reply::RemovedEvent => {
                self.calendar.invalidate();
                self.event_id = None;
                self.tell("Event removed.");
                self.refresh();
            }
            Reply::Disconnected => {
                let mut settings = self.settings.clone();
                let has_saved_login = if self.demo {
                    self.has_saved_login
                } else {
                    Settings::stored().remember
                };
                if !self.demo {
                    settings = Settings::stored();
                    settings.choose_account = true;
                }
                let prefs = self.prefs;
                *self = Self::signed_out(settings);
                self.prefs = prefs;
                self.has_saved_login = has_saved_login;
            }
        }
        self.clear_hidden_detail();
    }

    fn feedback(&mut self, ctx: &egui::Context) {
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, time)| time.elapsed() > Duration::from_secs(8))
        {
            self.notice = None;
        }
        if self.error.is_none() && self.busy.is_none() && self.notice.is_none() {
            return;
        }
        let fill = if self.error.is_some() {
            style::colors().error_bg
        } else {
            style::colors().tint
        };
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::new().fill(fill).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(error) = &self.error {
                        if ui.small_button(icon::X).clicked() {
                            self.error = None;
                        } else {
                            ui.colored_label(style::colors().error, t(error));
                        }
                    } else if let Some(status) = self.busy {
                        ui.spinner();
                        ui.label(t(status.label()));
                    } else if let Some((notice, _)) = &self.notice {
                        ui.label(t(notice));
                        ctx.request_repaint_after(Duration::from_secs(1));
                    }
                });
            });
    }

    fn start_send(&mut self) {
        if self.prefs.undo == 0 {
            self.request(Request::ConfirmSend);
        } else {
            self.confirm = Some(Confirmation::Delay(
                Instant::now() + Duration::from_secs(self.prefs.undo.min(30) as u64),
            ));
        }
    }

    fn confirmation(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let (question, action) = match confirm {
            Confirmation::Delay(due) => {
                let left = due.saturating_duration_since(Instant::now());
                let mut undo = false;
                let mut now = false;
                let modal = egui::Modal::new(egui::Id::new("undo send")).show(ctx, |ui| {
                    ui.set_width(340.);
                    ui.heading(format!(
                        "{} {} s",
                        style::t("Sending in"),
                        left.as_millis().div_ceil(1000)
                    ));
                    ui.add(egui::ProgressBar::new(
                        (left.as_secs_f32() / self.prefs.undo.max(1) as f32).min(1.),
                    ));
                    ui.horizontal(|ui| {
                        undo = ui.add(style::primary(style::t("Undo"))).clicked();
                        now = ui.button(style::t("Send now")).clicked();
                    });
                });
                if undo || modal.should_close() {
                    self.confirm = None;
                    self.refresh();
                    self.tell(style::t("Send cancelled. Your message is still open."));
                } else if left.is_zero() || now {
                    self.confirm = None;
                    self.request(Request::ConfirmSend);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                return;
            }
            Confirmation::Apply(_, Change::Report { phishing: true }) => (
                "Report the selected conversations to Microsoft as phishing?",
                "Report phishing",
            ),
            Confirmation::Apply(_, Change::Report { phishing: false }) => (
                "Report the selected conversations to Microsoft as junk?",
                "Report junk",
            ),
            Confirmation::Apply(..) => ("Move the selected conversations to Deleted?", "Delete"),
            Confirmation::Send(_) => ("Send this message?", "Send"),
            Confirmation::Discard => ("Discard your changes?", "Discard"),
            Confirmation::Forget => (
                "Forget this sign-in? Its saved drafts, contacts, settings and offline copy on this device will be deleted.",
                "Forget saved sign-in",
            ),
            Confirmation::SignOut if self.settings.remember => (
                "Sign out and delete this account’s local drafts, contacts, settings and offline copy? Mail and events in Outlook will stay there.",
                "Sign out",
            ),
            Confirmation::SignOut => (
                "Sign out and close Outlook windows? Unsaved edits may be lost.",
                "Sign out",
            ),
            Confirmation::Close if self.outlook_window || self.panel.is_some() => (
                "Close Rusty Outlook and its browser windows? Unsaved edits may be lost.",
                "Close",
            ),
            Confirmation::Close => ("Discard your changes and close Rusty Outlook?", "Close"),
            Confirmation::DeleteEvent(_) => {
                ("Remove this personal event from your calendar?", "Remove")
            }
        };
        let mut accept = false;
        let mut cancel = false;
        let popup = egui::Modal::new(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(if matches!(confirm, Confirmation::Send(_)) {
                460.
            } else {
                330.
            });
            ui.heading(t(question));
            if let Confirmation::Send(summary) = confirm {
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        ui.label(summary);
                    });
                ui.label(style::muted(t("Outlook may keep a draft if you cancel.")));
            }
            ui.add_space(12.);
            ui.horizontal(|ui| {
                cancel = ui.button(t("Cancel")).clicked();
                accept = ui
                    .button(egui::RichText::new(t(action)).color(
                        if matches!(confirm, Confirmation::Send(_)) {
                            style::colors().blue
                        } else {
                            style::colors().error
                        },
                    ))
                    .clicked();
            });
        });
        if accept {
            match self.confirm.take().unwrap() {
                Confirmation::Apply(ids, change) => self.run_changes(ids, vec![change]),
                Confirmation::Delay(_) => unreachable!(),
                Confirmation::Send(_) => self.start_send(),
                Confirmation::DeleteEvent(item) => self.request(Request::RemoveEvent(item)),
                Confirmation::SignOut if self.worker.is_none() && self.settings.remember => {
                    self.connect(ctx, Start::Forget)
                }
                Confirmation::SignOut => self.request(Request::Disconnect),
                Confirmation::Forget => self.connect(ctx, Start::Forget),
                Confirmation::Close => {
                    self.remove_recovery();
                    self.closing = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Confirmation::Discard => {
                    self.editor = None;
                    self.error = None;
                    self.remove_recovery();
                }
            }
        } else if (cancel || popup.should_close())
            && matches!(self.confirm.take(), Some(Confirmation::Send(_)))
        {
            self.refresh();
        }
    }
}

impl Drop for Outlook {
    fn drop(&mut self) {
        self.mcp = None;
        if !self.demo {
            if let Some(worker) = &mut self.worker {
                worker.stop_sign_in_on_exit();
            }
        }
    }
}

impl eframe::App for Outlook {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(viewer) = &mut self.offline {
            if viewer.show(ctx) {
                self.offline = None;
                ctx.memory_mut(|m| m.data.clear());
            }
            return;
        }
        let was_signed_in = self.screen != Screen::Welcome;
        self.poll();
        if was_signed_in && self.screen == Screen::Welcome {
            // Drop old text-edit state, including undo history, at the account boundary.
            ctx.memory_mut(|memory| memory.data.clear());
        }
        if (self.editor.is_some() || self.outlook_window || self.panel.is_some())
            && !self.closing
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.busy.is_none() || self.busy == Some(Activity::Rendering) {
                self.confirm = Some(Confirmation::Close);
            }
        }
        if self.screen == Screen::Welcome {
            self.feedback(ctx);
            self.welcome(ctx);
            self.preferences(ctx);
            self.confirmation(ctx);
            if self.smoke_test
                && !self.demo
                && check_frame(ctx, "RUSTY_OUTLOOK_ACCOUNTS_SCREENSHOT")
            {
                self.connect(ctx, Start::Demo);
            }
            return;
        }
        if self.panel.is_some() {
            self.live_view(ctx);
            self.confirmation(ctx);
            return;
        }
        let opening = !self.editor_visible || self.editor.is_none();
        self.shortcuts(ctx);
        self.sidebar(ctx);
        self.feedback(ctx);
        if self.editor_visible && self.editor.is_none() {
            self.suggestions = Default::default();
        }
        self.editor_visible = self.editor.is_some();
        if self.editor_visible {
            self.edit(ctx, opening);
        } else if self.screen == Screen::Calendar {
            self.agenda(ctx);
        } else {
            self.inbox(ctx);
        }
        self.confirmation(ctx);
        self.preferences(ctx);
        self.create_folder(ctx);
        self.shared_mailbox(ctx);
        self.address_book(ctx);
        self.local_drafts(ctx);
        self.quick_step(ctx);
        self.advanced_search(ctx);
        if self.smoke_test && self.demo && self.busy.is_none() {
            if self.screen == Screen::Mail
                && self.detail.is_some()
                && check_frame(ctx, "RUSTY_OUTLOOK_DEMO_SCREENSHOT")
            {
                self.request(Request::Week(self.date));
            } else if self.screen == Screen::Calendar
                && check_frame(ctx, "RUSTY_OUTLOOK_CALENDAR_SCREENSHOT")
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if !self.demo
            && !self.outlook_window
            && self.worker.is_some()
            && self.busy.is_none()
            && self.editor.is_none()
            && self.confirm.is_none()
            && self.error.is_none()
            && self.screen == Screen::Calendar
        {
            let period = Duration::from_secs(180);
            if self.last_sync.elapsed() >= period {
                self.refresh();
            } else {
                ctx.request_repaint_after(period.saturating_sub(self.last_sync.elapsed()));
            }
        }
    }
}

// Inspect only the app's own framebuffer during the offline smoke test.
fn check_frame(ctx: &egui::Context, output_variable: &'static str) -> bool {
    let captured = ctx.input(|input| {
        input.events.iter().find_map(|event| {
            if let egui::Event::Screenshot {
                image, user_data, ..
            } = event
            {
                if user_data.data.as_ref()?.downcast_ref::<&str>() == Some(&output_variable)
                    && image.pixels.windows(2).any(|pair| pair[0] != pair[1])
                {
                    return Some(image.clone());
                }
            }
            None
        })
    });
    if let Some(frame) = captured {
        if let Some(path) = std::env::var_os(output_variable) {
            let pixels: Vec<_> = frame.pixels.iter().flat_map(|c| c.to_array()).collect();
            image::save_buffer(
                path,
                &pixels,
                frame.width() as u32,
                frame.height() as u32,
                image::ColorType::Rgba8,
            )
            .expect("Could not save the requested preview");
        }
        true
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
            output_variable,
        )));
        ctx.request_repaint_after(Duration::from_millis(100));
        false
    }
}
