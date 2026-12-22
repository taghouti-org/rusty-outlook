use super::{style::t, Folder, Messages, Outlook, Request, Screen};
use crate::calendar::{monday, Appointment};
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
    fn alert(&mut self, message: String) {
        self.tell(message.clone());
        if !self.demo && !self.smoke_test && !cfg!(test) {
            // Keep names, addresses, subjects and meeting details off the lock screen.
            std::thread::spawn(move || {
                let _ = notify_rust::Notification::new()
                    .summary("Rusty Outlook")
                    .body(&message)
                    .show();
            });
        }
    }

    pub(super) fn check_reminders(&mut self, ctx: &Context) {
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
            self.alert(format!("{} {}", t("Meeting at"), at.format("%H:%M")));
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
        if arrived && self.prefs.notifications {
            self.alert(t("New mail in your inbox").into());
        }
    }
}

#[derive(Default)]
pub(super) struct Tray {
    icon: Option<super::tray::Icon>,
    commands: Option<mpsc::Receiver<&'static str>>,
    language: Option<bool>,
    unread: Option<usize>,
    hidden: bool,
    quitting: bool,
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
    /// `elsewhere` counts unread mail in the other signed-in accounts.
    pub(super) fn update(&mut self, ctx: &Context, app: &mut Outlook, elsewhere: usize) {
        if !app.prefs.tray || app.demo || app.smoke_test || app.screen == Screen::Welcome {
            if self.hidden {
                // Without an icon there would be no way back to the window.
                focus(ctx);
            }
            if self.language.is_some() {
                *self = Self::default();
            }
            return;
        }
        if self.language != Some(app.prefs.swedish) {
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
                }
                Err(_) => app.tell(t("The system tray is unavailable.")),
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
        if matches!(id, "quit" | "restart") {
            crate::update::restart_after_exit(id == "restart");
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if app.screen != Screen::Welcome
            && app.busy.is_none()
            && app.editor.is_none()
            && app.panel.is_none()
            && app.confirm.is_none()
            && !app.outlook_window
            && !app.show_accounts
            && !app.show_preferences
        {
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
