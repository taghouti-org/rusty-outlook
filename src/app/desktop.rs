use super::{notify, style::t, Folder, Messages, Outlook, Request, Screen};
use crate::calendar::{monday, Appointment};
use crate::mail::Message;
use chrono::{DateTime, Local};
use eframe::egui::{Context, ViewportCommand, ViewportEvent};
use std::collections::HashSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Reminders {
    last_check: Option<Instant>,
    shown: HashSet<(String, DateTime<Local>)>,
}

impl Reminders {
    fn due(
        &mut self,
        now: DateTime<Local>,
        lead: u32,
        events: &[Appointment],
    ) -> Option<DateTime<Local>> {
        self.shown.retain(|(_, at)| *at > now);
        let event = events
            .iter()
            .filter(|e| {
                !e.all_day
                    && e.start > now
                    && e.start <= now + chrono::Duration::minutes(lead.min(60).into())
            })
            .filter(|e| !self.shown.contains(&(e.id.clone(), e.start)))
            .min_by_key(|e| e.start)?;
        self.shown.insert((event.id.clone(), event.start));
        Some(event.start)
    }
}

impl Outlook {
    pub(super) fn notify(&mut self, summary: String, body: String, click: Click) {
        if self.demo || self.smoke_test || cfg!(test) {
            return;
        }
        let sender = self.notices.sender.clone();
        let wake = self.notices.wake.clone();
        notify::send(notify::Notice {
            summary,
            body,
            clicked: Box::new(move || {
                let _ = sender.send(click);
                if let Some(ctx) = wake {
                    ctx.request_repaint();
                }
            }),
        });
    }

    /// Nothing is open that a notification click could disturb.
    pub(super) fn free(&self) -> bool {
        self.screen != Screen::Welcome
            && self.busy.is_none()
            && self.editor.is_none()
            && self.panel.is_none()
            && self.confirm.is_none()
            && !self.outlook_window
            && !self.show_accounts
            && !self.show_preferences
    }

    /// Continues to a clicked message as soon as the mailbox is idle.
    pub(super) fn follow_notice(&mut self) {
        let Some(target) = &mut self.go_to else {
            return;
        };
        if target.asked.elapsed() > Duration::from_secs(30) {
            self.go_to = None;
            return;
        }
        if !self.free() {
            return;
        }
        let inbox = self.screen == Screen::Mail
            && self.messages.folder == Folder::Inbox
            && self.messages.query.is_empty();
        let target = self.go_to.as_mut().unwrap();
        let found = target
            .message
            .as_ref()
            .filter(|id| inbox && self.messages.items.iter().any(|m| m.id == **id));
        if let Some(id) = found {
            let id = id.clone();
            self.go_to = None;
            self.request(Request::Open(id));
        } else if target.listed || (inbox && target.message.is_none()) {
            self.go_to = None;
        } else {
            target.listed = true;
            self.list(Folder::Inbox);
        }
    }

    pub(super) fn check_reminders(&mut self, ctx: &Context) {
        if self.notices.wake.is_none() {
            self.notices.wake = Some(ctx.clone());
        }
        if self.demo
            || self.smoke_test
            || self.screen == Screen::Welcome
            || self.prefs.reminder == 0
        {
            return;
        }
        let now = Local::now();
        let week = monday(now.date_naive());
        if let Some(at) = self.reminders.due(
            now,
            self.prefs.reminder,
            self.calendar.weeks.get(&week).map_or(&[], Vec::as_slice),
        ) {
            let message = format!("{} {}", t("Meeting at"), at.format("%H:%M"));
            self.tell(message.clone());
            self.notify(message, String::new(), Click::Window);
        }
        if self.screen == Screen::Mail
            && self.editor.is_none()
            && self.busy.is_none()
            && self.panel.is_none()
            && !self.outlook_window
            && self.calendar.loading.is_none()
            && self.last_sync.elapsed() >= Duration::from_secs(8)
            && self
                .reminders
                .last_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(120))
        {
            self.reminders.last_check = Some(Instant::now());
            self.prefetch_week(week);
        }
        ctx.request_repaint_after(Duration::from_secs(10));
    }

    pub(super) fn unread(&self) -> usize {
        let shown = &self.messages;
        let count = shown
            .folders
            .iter()
            .find(|f| f.folder == Folder::Inbox)
            .and_then(|f| f.unread);
        count.unwrap_or_else(|| {
            // Some layouts have no folder counts.
            if shown.folder == Folder::Inbox && shown.query.is_empty() {
                shown.items.iter().filter(|m| !m.is_read).count()
            } else {
                0
            }
        })
    }

    /// Search results and later pages aren't watched for new mail. Leave them before the window
    /// goes to the tray, so notifications keep coming.
    fn watch_inbox(&mut self) {
        if self.screen == Screen::Mail
            && (self.paged || !self.messages.query.is_empty())
            && self.editor.is_none()
            && self.panel.is_none()
            && self.confirm.is_none()
            && !self.outlook_window
        {
            self.list(Folder::Inbox);
        }
    }

    pub(super) fn update_mail(&mut self, mut page: Messages, arrived: bool) {
        if self.paged
            || !self.messages.query.is_empty()
            || self.messages.tab != page.tab
            || self.messages.folder != page.folder
            || self.screen == Screen::Welcome
        {
            return;
        }
        let notice = arrived.then(|| {
            let fresh = fresh(&self.messages, &page);
            arrival(&fresh, self.prefs.notification_details)
        });
        // Keep the open conversation and checked rows when Outlook virtualizes them off the page.
        for row in &self.messages.items {
            if (self.detail.as_ref().is_some_and(|d| d.id == row.id)
                || self.commands.selected.contains(&row.id))
                && !page.items.iter().any(|m| m.id == row.id)
            {
                page.items.push(row.clone());
            }
        }
        self.messages = page;
        if let Some((summary, body, id)) = notice.filter(|_| self.prefs.notifications) {
            self.tell(t("New mail in your inbox"));
            self.notify(summary, body, Click::Inbox(id));
        }
    }
}

/// Unread messages at the top of the inbox that were not there before. Empty when Outlook only
/// reported a higher count, for example while another folder or tab is open.
fn fresh<'a>(old: &Messages, new: &'a Messages) -> Vec<&'a Message> {
    if new.folder != Folder::Inbox {
        return Vec::new();
    }
    new.items
        .iter()
        .filter(|m| !m.pinned)
        .take_while(|m| {
            !old.items
                .iter()
                .any(|o| o.id == m.id && o.body_preview == m.body_preview)
        })
        .filter(|m| !m.is_read)
        .collect()
}

/// Title, text and the message to open.
fn arrival(fresh: &[&Message], details: bool) -> (String, String, Option<String>) {
    let subject = |m: &Message| m.subject.clone().unwrap_or_default();
    match fresh {
        [one] if details => (one.sender().into(), subject(one), Some(one.id.clone())),
        [_, _, ..] if details => {
            let lines: Vec<_> = fresh
                .iter()
                .take(3)
                .map(|m| format!("{}: {}", m.sender(), subject(m)))
                .collect();
            (
                format!("{} {}", fresh.len(), t("new messages")),
                lines.join("\n"),
                None,
            )
        }
        _ => {
            let id = (fresh.len() == 1).then(|| fresh[0].id.clone());
            (t("New mail in your inbox").into(), String::new(), id)
        }
    }
}

/// What a clicked notification opens.
pub(super) enum Click {
    Window,
    Inbox(Option<String>),
}

pub(super) struct Notices {
    sender: mpsc::Sender<Click>,
    clicks: mpsc::Receiver<Click>,
    wake: Option<Context>,
}

impl Default for Notices {
    fn default() -> Self {
        let (sender, clicks) = mpsc::channel();
        Self {
            sender,
            clicks,
            wake: None,
        }
    }
}

impl Notices {
    pub fn next(&mut self) -> Option<Click> {
        self.clicks.try_iter().last()
    }
}

pub(super) struct Destination {
    message: Option<String>,
    listed: bool,
    asked: Instant,
}

impl Destination {
    pub fn new(message: Option<String>) -> Self {
        Self {
            message,
            listed: false,
            asked: Instant::now(),
        }
    }
}

/// How long a start at login waits for the panel to offer a tray.
const PANEL_WAIT: Duration = Duration::from_secs(40);

#[derive(Default)]
pub(super) struct Tray {
    icon: Option<super::tray::Icon>,
    commands: Option<mpsc::Receiver<&'static str>>,
    language: Option<bool>,
    unread: Option<usize>,
    pub hidden: bool,
    quitting: bool,
    /// Set while a start at login has no tray icon yet.
    starting: Option<Instant>,
    retry: Option<Instant>,
    /// The missing tray has been mentioned once.
    told: bool,
}

// Wayland can't hide a window, so it is minimized there instead.
fn hide(ctx: &Context) {
    let wayland = cfg!(target_os = "linux")
        && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    ctx.send_viewport_cmd(if wayland {
        ViewportCommand::Minimized(true)
    } else {
        ViewportCommand::Visible(false)
    });
}

fn focus(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
}

impl Tray {
    pub fn new(background: bool) -> Self {
        Self {
            hidden: background,
            starting: background.then(Instant::now),
            ..Default::default()
        }
    }

    /// `elsewhere` counts unread mail in the other signed-in accounts.
    pub(super) fn update(&mut self, ctx: &Context, app: &mut Outlook, elsewhere: usize) {
        if self.starting.is_some() && self.hidden {
            // The window library shows the window after its first frame.
            hide(ctx);
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if !app.prefs.tray || app.demo || app.smoke_test || app.screen == Screen::Welcome {
            let restoring = app.prefs.tray
                && !app.demo
                && app.worker.is_some()
                && app.busy.is_some()
                && !app.prompt
                && self.starting.is_some();
            if self.hidden && !restoring {
                // Without an icon there would be no way back to the window.
                focus(ctx);
                self.hidden = false;
                self.starting = None;
            }
            if self.language.is_some() {
                *self = Self::default();
            }
            return;
        }
        if self.language != Some(app.prefs.swedish)
            && self.retry.is_none_or(|at| at <= Instant::now())
        {
            self.language = Some(app.prefs.swedish);
            self.icon = None;
            self.unread = None;
            let (sender, commands) = mpsc::channel();
            let wake = ctx.clone();
            match super::tray::Icon::new(move |id| {
                let _ = sender.send(id);
                wake.request_repaint();
            }) {
                Ok(icon) => {
                    self.icon = Some(icon);
                    self.commands = Some(commands);
                    self.starting = None;
                }
                Err(_) if self.starting.is_some_and(|at| at.elapsed() < PANEL_WAIT) => {
                    // At login the panel can start after the app.
                    self.language = None;
                    self.retry = Some(Instant::now() + Duration::from_secs(2));
                }
                Err(_) => {
                    if self.hidden {
                        focus(ctx);
                        self.hidden = false;
                    }
                    self.starting = None;
                    if !std::mem::replace(&mut self.told, true) {
                        app.tell(t("The system tray is unavailable."));
                    }
                    // GNOME has no tray while the screen is locked, so look again later.
                    self.language = None;
                    self.retry = Some(Instant::now() + Duration::from_secs(20));
                }
            }
        }
        if let Some(icon) = &self.icon {
            let unread = app.unread() + elsewhere;
            if self.unread != Some(unread) {
                self.unread = Some(unread);
                icon.set_unread(unread > 0);
                icon.set_tooltip(if unread == 0 {
                    "Rusty Outlook".into()
                } else {
                    format!("Rusty Outlook · {unread} {}", t("unread"))
                });
            }
        }
        let commands: Vec<_> = self.commands.iter().flat_map(|c| c.try_iter()).collect();
        for id in commands {
            self.run(ctx, app, id);
        }
    }

    /// Hides the window instead of closing it while the tray icon can bring it back.
    pub(super) fn catch_close(&mut self, ctx: &Context, app: &mut Outlook) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let quitting = std::mem::take(&mut self.quitting) || app.closing;
        if quitting || self.icon.is_none() || !app.prefs.tray || !app.prefs.close_to_tray {
            return;
        }
        // The rest of the frame must not see the request, or it would ask about unsaved edits.
        ctx.input_mut(|i| {
            let id = i.raw.viewport_id;
            if let Some(viewport) = i.raw.viewports.get_mut(&id) {
                viewport.events.retain(|e| *e != ViewportEvent::Close);
            }
        });
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        hide(ctx);
        self.hidden = true;
        app.watch_inbox();
    }

    pub(super) fn run(&mut self, ctx: &Context, app: &mut Outlook, id: &str) {
        focus(ctx);
        self.hidden = false;
        self.starting = None;
        if matches!(id, "quit" | "restart") {
            crate::update::restart_after_exit(id == "restart");
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if app.free() {
            match id {
                "mail" => app.list(Folder::Inbox),
                "calendar" => app.request(Request::Week(Local::now().date_naive())),
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::finish;
    use crate::Launch;

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires an isolated session bus"]
    fn tray_registers_and_follows_settings() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        let mut tray = Tray::default();
        tray.update(&ctx, &mut app, 0);
        assert!(tray.icon.is_none());
        app.demo = false;
        tray.update(&ctx, &mut app, 0);
        assert!(tray.icon.is_some());
        app.prefs.swedish = true;
        tray.update(&ctx, &mut app, 0);
        assert!(tray.icon.is_some());
        assert_eq!(tray.language, Some(true));
        app.prefs.tray = false;
        tray.update(&ctx, &mut app, 0);
        assert!(tray.icon.is_none());
    }

    fn close(ctx: &Context, tray: &mut Tray, app: &mut Outlook) -> (Vec<ViewportCommand>, bool) {
        let mut input = eframe::egui::RawInput::default();
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.events.push(ViewportEvent::Close);
        let mut seen = false;
        let output = ctx.run(input, |ctx| {
            tray.catch_close(ctx, app);
            seen = ctx.input(|i| i.viewport().close_requested());
        });
        let commands = output
            .viewport_output
            .into_values()
            .flat_map(|v| v.commands);
        (commands.collect(), seen)
    }

    #[test]
    fn closing_without_a_tray_icon_still_quits() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        let mut tray = Tray::default();
        assert!(app.prefs.close_to_tray);
        assert_eq!(close(&ctx, &mut tray, &mut app), (vec![], true));
        assert!(!tray.hidden);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires an isolated session bus"]
    fn closing_hides_to_the_tray_until_quit() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        app.demo = false;
        let mut tray = Tray::default();
        tray.update(&ctx, &mut app, 0);
        let (commands, seen) = close(&ctx, &mut tray, &mut app);
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(tray.hidden && !seen);
        // Quit closes for real, once: a cancelled quit goes back to hiding.
        tray.run(&ctx, &mut app, "quit");
        assert!(!tray.hidden);
        assert!(close(&ctx, &mut tray, &mut app).1);
        assert!(!close(&ctx, &mut tray, &mut app).1);
        app.closing = true;
        assert!(close(&ctx, &mut tray, &mut app).1);
        app.closing = false;
        app.prefs.close_to_tray = false;
        assert!(close(&ctx, &mut tray, &mut app).1);
        // Losing the icon, for example when the session ends, brings the window back.
        app.screen = Screen::Welcome;
        assert!(tray.hidden);
        let output = ctx.run(Default::default(), |ctx| tray.update(ctx, &mut app, 0));
        assert!(output
            .viewport_output
            .into_values()
            .any(|v| v.commands.contains(&ViewportCommand::Visible(true))));
        assert!(!tray.hidden && tray.icon.is_none());
    }

    #[test]
    fn unread_mail_is_counted_and_hiding_returns_to_the_inbox() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        let inbox = |app: &mut Outlook, count| {
            for entry in &mut app.messages.folders {
                if entry.folder == Folder::Inbox {
                    entry.unread = count;
                }
            }
        };
        inbox(&mut app, Some(3));
        assert_eq!(app.unread(), 3);
        inbox(&mut app, None);
        app.messages.items.iter_mut().for_each(|m| m.is_read = true);
        assert_eq!(app.unread(), 0);
        app.messages.items[0].is_read = false;
        assert_eq!(app.unread(), 1);
        app.watch_inbox();
        assert!(app.busy.is_none(), "the inbox is already watched");
        app.messages.query = "plan".into();
        assert_eq!(app.unread(), 0);
        app.watch_inbox();
        finish(&mut app);
        assert!(app.messages.query.is_empty() && app.messages.folder == Folder::Inbox);
    }

    #[test]
    fn new_mail_names_the_sender_and_opens_the_right_message() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        let old = app.messages.clone();
        let mail = |id: &str, name: &str| Message {
            id: id.into(),
            subject: Some(format!("About {id}")),
            from: serde_json::from_value(
                serde_json::json!({"emailAddress":{"name":name,"address":"a@example.org"}}),
            )
            .unwrap(),
            ..Default::default()
        };
        let mut page = old.clone();
        page.items.insert(0, mail("one", "Ada"));
        // An older message that scrolled into view is not new.
        page.items.push(mail("older", "Bo"));
        let one = arrival(&fresh(&old, &page), true);
        assert_eq!(one, ("Ada".into(), "About one".into(), Some("one".into())));
        let private = arrival(&fresh(&old, &page), false);
        assert_eq!(private.0, t("New mail in your inbox"));
        assert_eq!(
            (private.1.as_str(), private.2.as_deref()),
            ("", Some("one"))
        );
        page.items.insert(0, mail("two", "Cy"));
        let (title, text, id) = arrival(&fresh(&old, &page), true);
        assert!(title.starts_with("2 ") && text == "Cy: About two\nAda: About one");
        assert!(id.is_none());
        let elsewhere = Messages {
            folder: Folder::Archive,
            ..page
        };
        assert!(fresh(&old, &elsewhere).is_empty());

        // From another folder, the click goes through the inbox to the message.
        let wanted = old.items[1].id.clone();
        app.list(Folder::Archive);
        finish(&mut app);
        app.go_to = Some(Destination::new(Some(wanted.clone())));
        for _ in 0..3 {
            app.follow_notice();
            finish(&mut app);
        }
        assert!(app.go_to.is_none());
        assert_eq!(app.detail.as_ref().unwrap().id, wanted);
        app.go_to = Some(Destination::new(Some("gone".into())));
        for _ in 0..3 {
            app.follow_notice();
            finish(&mut app);
        }
        assert!(app.go_to.is_none());
    }

    #[test]
    fn a_background_start_shows_the_window_when_sign_in_is_needed() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        app.demo = false;
        app.screen = Screen::Welcome;
        app.busy = Some(super::super::Activity::Profile);
        let mut tray = Tray::new(true);
        tray.update(&ctx, &mut app, 0);
        assert!(tray.hidden, "still restoring the saved sign-in");
        app.prompt = true;
        tray.update(&ctx, &mut app, 0);
        assert!(!tray.hidden);
    }

    #[test]
    fn idle_update_preserves_view_and_skips_stale_mail() {
        let ctx = Context::default();
        let mut app = Outlook::new(&ctx, Launch::Demo);
        finish(&mut app);
        let id = app.detail.as_ref().unwrap().id.clone();
        app.screen = Screen::Calendar;
        let mut page = app.messages.clone();
        page.items.retain(|m| m.id != id);
        app.update_mail(page.clone(), true);
        assert!(app.screen == Screen::Calendar);
        assert!(app.messages.items.iter().any(|m| m.id == id));
        assert!(app.notice.is_some());
        page.folder = Folder::Trash;
        app.update_mail(page, false);
        assert_eq!(app.messages.folder, Folder::Inbox);
    }

    #[test]
    fn reminders_observe_lead_time_and_fire_once_per_occurrence() {
        let now = Local::now();
        let mut alerts = Reminders::default();
        let super::super::Reply::Week(_, mut events) = crate::demo::Demo::new()
            .perform(Request::Week(now.date_naive()))
            .unwrap()
        else {
            panic!()
        };
        let mut event = events.pop().unwrap();
        event.all_day = false;
        event.start = now + chrono::Duration::minutes(15);
        assert_eq!(alerts.due(now, 0, std::slice::from_ref(&event)), None);
        assert_eq!(
            alerts.due(now, 15, std::slice::from_ref(&event)),
            Some(event.start)
        );
        assert_eq!(alerts.due(now, 15, std::slice::from_ref(&event)), None);
        event.start += chrono::Duration::minutes(2);
        assert_eq!(alerts.due(now, 15, std::slice::from_ref(&event)), None);
        assert_eq!(
            alerts.due(now, 30, std::slice::from_ref(&event)),
            Some(event.start)
        );
        let mut other = event.clone();
        event.start = now + chrono::Duration::minutes(8);
        other.start = now + chrono::Duration::minutes(12);
        let both = [other.clone(), event.clone()];
        assert_eq!(alerts.due(now, 15, &both), Some(event.start));
        assert_eq!(alerts.due(now, 15, &both), Some(other.start));
        assert_eq!(alerts.due(now, 15, &both), None);
        event.all_day = true;
        event.start = now + chrono::Duration::minutes(5);
        assert_eq!(alerts.due(now, 15, &[event]), None);
    }
}
