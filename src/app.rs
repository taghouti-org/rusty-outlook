mod agenda;
mod editor;
mod inbox;
mod style;
pub(crate) mod web;
mod welcome;

#[cfg(test)]
mod tests;

use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate};
use eframe::egui;
use egui_phosphor::regular as icon;

use crate::calendar::{Appointment, EventForm};
use crate::graph::ItemVersion;
use crate::mail::{Compose, Detail, Flag, Folder};
use crate::service::{Activity, Change, Event, Messages, Reply, Request, Start, Worker};
use crate::session::{Prompt, Settings};
use crate::Launch;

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
}

enum Editor {
    Letter(Compose),
    Event(EventForm),
}

enum Confirmation {
    Discard,
    Close,
    DeleteEvent(ItemVersion),
}

pub struct Outlook {
    settings: Settings,
    #[cfg(not(target_os = "linux"))]
    web: Option<web::Page>,
    native_setup: bool,
    reopen_web: bool,
    has_saved_login: bool,
    worker: Option<Worker>,
    demo: bool,
    smoke_test: bool,
    prompt: Option<Prompt>,
    account: String,
    busy: Option<Activity>,
    error: Option<String>,
    notice: Option<(String, Instant)>,
    screen: Screen,
    messages: Messages,
    detail: Option<Detail>,
    filter: String,
    mail_view: MailView,
    paged: bool,
    last_sync: Instant,
    date: NaiveDate,
    events: Vec<Appointment>,
    event_id: Option<String>,
    editor: Option<Editor>,
    editor_visible: bool,
    confirm: Option<Confirmation>,
    closing: bool,
}

impl Outlook {
    pub fn startup_error(&mut self, message: Option<String>) {
        self.error = message;
    }

    pub fn new(ctx: &egui::Context, launch: Launch) -> Self {
        style::configure(ctx);
        let settings = if matches!(
            launch,
            Launch::Demo | Launch::SmokeTest | Launch::WebSmokeTest
        ) {
            Settings::default()
        } else {
            Settings::load()
        };
        let restore = settings.remember && launch != Launch::Accounts;
        let mut app = Self::signed_out(settings);
        app.smoke_test = launch == Launch::SmokeTest;
        #[cfg(not(target_os = "linux"))]
        if let Some(account) = web::Account::for_launch(launch) {
            app.web = Some(web::Page::new(account, launch == Launch::WebSmokeTest));
            return app;
        }
        app.native_setup = launch == Launch::Native || restore;
        if launch == Launch::Demo {
            app.connect(ctx, Start::Demo);
        } else if restore {
            app.connect(ctx, Start::Restore);
        }
        app
    }

    fn signed_out(settings: Settings) -> Self {
        Self {
            has_saved_login: settings.remember,
            settings,
            #[cfg(not(target_os = "linux"))]
            web: None,
            native_setup: false,
            reopen_web: true,
            worker: None,
            demo: false,
            smoke_test: false,
            prompt: None,
            account: String::new(),
            busy: None,
            error: None,
            notice: None,
            screen: Screen::Welcome,
            messages: Messages::default(),
            detail: None,
            filter: String::new(),
            mail_view: MailView::All,
            paged: false,
            last_sync: Instant::now(),
            date: Local::now().date_naive(),
            events: Vec::new(),
            event_id: None,
            editor: None,
            editor_visible: false,
            confirm: None,
            closing: false,
        }
    }

    fn connect(&mut self, ctx: &egui::Context, start: Start) {
        if matches!(start, Start::SignIn | Start::Restore) {
            if let Err(error) = self.settings.normalize() {
                self.error = Some(error.to_string());
                return;
            }
        }
        self.error = None;
        self.demo = start == Start::Demo;
        self.busy = Some(match start {
            Start::Demo => Activity::Working("Opening demo…"),
            Start::SignIn | Start::Restore => Activity::Working("Connecting to Microsoft…"),
            Start::Forget => Activity::SigningOut,
        });
        self.worker = Some(Worker::start(ctx, self.settings.clone(), start));
    }

    fn can_write(&self) -> bool {
        self.demo || self.settings.manage_mail
    }
    fn has_calendar(&self) -> bool {
        self.demo || self.settings.calendar
    }

    fn tell(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn request(&mut self, request: Request) {
        if self.busy.is_some() {
            return;
        }
        let Some(worker) = &self.worker else {
            if matches!(request, Request::Disconnect) {
                *self = Self::signed_out(self.settings.clone());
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

    fn list(&mut self, folder: Folder, search: String) {
        self.request(Request::List {
            folder,
            search,
            next: None,
        });
    }

    fn refresh(&mut self) {
        self.last_sync = Instant::now();
        match self.screen {
            Screen::Calendar => self.request(Request::Week(self.date)),
            Screen::Mail => self.list(self.messages.folder, self.messages.search.clone()),
            Screen::Welcome => (),
        }
    }

    fn new_event(&mut self) {
        match EventForm::new(self.date) {
            Ok(form) => self.editor = Some(Editor::Event(form)),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn new_item(&mut self) {
        match self.screen {
            Screen::Calendar if self.has_calendar() => self.new_event(),
            Screen::Mail if self.can_write() => {
                self.editor = Some(Editor::Letter(Compose::default()));
            }
            _ => (),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Id, Key, Modifiers};
        if self.busy.is_some() || self.confirm.is_some() || self.screen == Screen::Welcome {
            return;
        }
        let pressed = |modifiers, key| ctx.input_mut(|input| input.consume_key(modifiers, key));
        if self.editor.is_some() {
            if pressed(Modifiers::NONE, Key::Escape) {
                self.confirm = Some(Confirmation::Discard);
            }
            return;
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            self.new_item();
        } else if pressed(Modifiers::NONE, Key::F5) {
            self.refresh();
        } else if self.screen == Screen::Mail {
            if pressed(Modifiers::COMMAND, Key::F) {
                if ctx.screen_rect().width() < inbox::SPLIT_WIDTH {
                    self.detail = None;
                }
                ctx.memory_mut(|mem| mem.request_focus(Id::new("mail-filter")));
            } else if pressed(Modifiers::NONE, Key::Escape) {
                if !self.filter.is_empty() || !self.messages.search.is_empty() {
                    self.filter.clear();
                    if !self.messages.search.is_empty() {
                        self.list(self.messages.folder, String::new());
                    }
                } else {
                    self.detail = None;
                }
            } else if self.can_write()
                && self.messages.folder != Folder::Sent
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
                    self.worker = None;
                    self.error =
                        Some("The mailbox connection closed. Please sign in again.".into());
                    break;
                }
            };
            match event {
                Event::Prompt(prompt) => self.prompt = Some(prompt),
                Event::Connected => {
                    self.busy = None;
                    self.prompt = None;
                    self.request(Request::Profile);
                }
                Event::Warning(message) => self.tell(message),
                Event::Finished(result) => {
                    let busy = self.busy.take();
                    match result {
                        Ok(reply) => self.apply(reply),
                        Err(error) => {
                            if busy == Some(Activity::SigningOut) {
                                // Even if the OS keyring is locked, clear the open mailbox.
                                *self = Self::signed_out(self.settings.clone());
                                self.has_saved_login = Settings::stored().remember;
                            }
                            if self.screen == Screen::Welcome {
                                if busy == Some(Activity::Profile) {
                                    self.tell(format!("Could not load the account name. {error}"));
                                    self.apply(Reply::Profile("Microsoft account".into()));
                                    continue;
                                }
                                self.prompt = None;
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
            Reply::Profile(name) => {
                self.account = name;
                self.screen = Screen::Mail;
                self.list(Folder::Inbox, String::new());
            }
            Reply::Messages(page, append) => {
                let first_demo = self.demo
                    && self.messages.items.is_empty()
                    && page.folder == Folder::Inbox
                    && page.search.is_empty();
                self.last_sync = Instant::now();
                self.paged = append;
                if append {
                    self.messages.append(page);
                } else {
                    if self.screen != Screen::Mail
                        || page.folder != self.messages.folder
                        || self.messages.search != page.search
                    {
                        self.mail_view = MailView::All;
                        self.filter.clear();
                    }
                    let mut reload = None;
                    if let Some(detail) = &self.detail {
                        let before = self.messages.items.iter().find(|m| m.id == detail.id);
                        let after = page.items.iter().find(|m| m.id == detail.id);
                        if let Some(current) = after {
                            if before.is_none_or(|old| {
                                old.change_key != current.change_key || old.etag != current.etag
                            }) {
                                // A draft may have changed in another client since it was opened.
                                reload = Some(current.id.clone());
                                self.detail = None;
                            }
                        } else {
                            self.detail = None;
                        }
                    }
                    self.screen = Screen::Mail;
                    self.messages = page;
                    if let Some(id) = reload {
                        self.request(Request::Open(id));
                    } else if first_demo {
                        if let Some(first) = self.messages.items.first() {
                            self.request(Request::Open(first.id.clone()));
                        }
                    }
                }
            }
            Reply::Opened(detail) => self.detail = Some(detail),
            Reply::Changed(id, change) => {
                if let Some(row) = self.messages.items.iter_mut().find(|row| row.id == id) {
                    match change {
                        Change::Read(read) => row.is_read = read,
                        Change::Flag(on) => {
                            row.flag = on.then(|| Flag {
                                flag_status: "flagged".into(),
                            })
                        }
                        Change::Move(to) => {
                            self.messages.items.retain(|row| row.id != id);
                            self.detail = None;
                            self.tell(format!("Moved to {}.", to.label()));
                        }
                    }
                }
            }
            Reply::Written(sent) => {
                self.editor = None;
                self.detail = None;
                let label = match (sent, self.demo) {
                    (true, true) => "Demo message saved in Sent.",
                    (true, false) => "Microsoft accepted the message for delivery.",
                    (false, _) => "Draft saved.",
                };
                self.tell(label);
                self.refresh();
            }
            Reply::Downloaded(path) => self.tell(format!("Saved {}", path.display())),
            Reply::Week(date, events) => {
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
                self.editor = None;
                self.tell("Event saved.");
                self.request(Request::Week(date));
            }
            Reply::RemovedEvent => {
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
                    settings.remember = false;
                }
                *self = Self::signed_out(settings);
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
            style::ERROR_BG
        } else {
            style::TINT
        };
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::new().fill(fill).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(error) = &self.error {
                        if ui.small_button(icon::X).clicked() {
                            self.error = None;
                        } else {
                            ui.colored_label(style::ERROR, error);
                        }
                    } else if let Some(status) = self.busy {
                        ui.spinner();
                        ui.label(status.label());
                    } else if let Some((notice, _)) = &self.notice {
                        ui.label(notice);
                        ctx.request_repaint_after(Duration::from_secs(1));
                    }
                });
            });
    }

    fn confirmation(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let (question, action) = match confirm {
            Confirmation::Discard => ("Discard your changes?", "Discard"),
            Confirmation::Close => ("Discard your changes and close Rusty Outlook?", "Close"),
            Confirmation::DeleteEvent(_) => {
                ("Remove this personal event from your calendar?", "Remove")
            }
        };
        let mut accept = false;
        let mut cancel = false;
        let popup = egui::Modal::new(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(330.);
            ui.heading(question);
            ui.add_space(12.);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                accept = ui
                    .button(egui::RichText::new(action).color(style::ERROR))
                    .clicked();
            });
        });
        if accept {
            match self.confirm.take().unwrap() {
                Confirmation::DeleteEvent(item) => self.request(Request::RemoveEvent(item)),
                Confirmation::Close => {
                    self.closing = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Confirmation::Discard => {
                    self.editor = None;
                    self.error = None;
                }
            }
        } else if cancel || popup.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for Outlook {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "linux")]
        web::finish_closing(ctx);
        #[cfg(not(target_os = "linux"))]
        if self.web.is_some() {
            self.show_web(ctx, _frame);
            return;
        }
        let was_signed_in = self.screen != Screen::Welcome;
        self.poll();
        if was_signed_in && self.screen == Screen::Welcome {
            // Drop old text-edit state, including undo history, at the account boundary.
            ctx.memory_mut(|memory| memory.data.clear());
        }
        if self.editor.is_some() && !self.closing && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.busy.is_none() {
                self.confirm = Some(Confirmation::Close);
            }
        }
        if self.screen == Screen::Welcome {
            self.feedback(ctx);
            self.welcome(ctx);
            if self.smoke_test
                && !self.demo
                && check_frame(ctx, "RUSTY_OUTLOOK_ACCOUNTS_SCREENSHOT")
            {
                self.connect(ctx, Start::Demo);
            }
            return;
        }
        let opening = !self.editor_visible || self.editor.is_none();
        self.shortcuts(ctx);
        self.sidebar(ctx);
        self.feedback(ctx);
        self.editor_visible = self.editor.is_some();
        if self.editor_visible {
            self.edit(ctx, opening);
        } else if self.screen == Screen::Calendar {
            self.agenda(ctx);
        } else {
            self.inbox(ctx);
        }
        self.confirmation(ctx);
        if self.smoke_test
            && self.demo
            && self.detail.is_some()
            && self.busy.is_none()
            && check_frame(ctx, "RUSTY_OUTLOOK_DEMO_SCREENSHOT")
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if !self.demo
            && self.worker.is_some()
            && self.busy.is_none()
            && self.editor.is_none()
            && self.confirm.is_none()
            && self.error.is_none()
            && (self.screen == Screen::Calendar || (!self.paged && self.messages.search.is_empty()))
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
fn check_frame(ctx: &egui::Context, output_variable: &str) -> bool {
    let captured = ctx.input(|input| {
        input.events.iter().find_map(|event| {
            if let egui::Event::Screenshot { image, .. } = event {
                if image.pixels.windows(2).any(|pair| pair[0] != pair[1]) {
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
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        ctx.request_repaint_after(Duration::from_millis(100));
        false
    }
}
