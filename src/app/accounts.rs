use super::{desktop::Click, style::*, Launch, Outlook, Screen, Settings, Start};
use crate::instance::Instance;
use crate::update::{Action, Updater};
use eframe::egui;
use std::sync::mpsc;

pub struct Desktop {
    active: Outlook,
    others: Vec<Outlook>,
    saved: Vec<Settings>,
    tray: super::desktop::Tray,
    launches: Option<mpsc::Receiver<&'static str>>,
    updater: Updater,
}

impl Desktop {
    pub fn new(ctx: &egui::Context, launch: Launch, instance: Option<Instance>) -> Self {
        let launches = instance.map(|instance| {
            let (sender, launches) = mpsc::channel();
            let wake = ctx.clone();
            instance.listen(move |view| {
                let _ = sender.send(view);
                wake.request_repaint();
            });
            launches
        });
        Self {
            active: Outlook::new(ctx, launch),
            others: Vec::new(),
            saved: Vec::new(),
            tray: super::desktop::Tray::new(launch == Launch::Background),
            launches,
            updater: Default::default(),
        }
    }

    fn switch(&mut self, ctx: &egui::Context, mut next: Outlook) {
        self.active.show_accounts = false;
        next.prefs = self.active.prefs;
        std::mem::swap(&mut self.active, &mut next);
        if next.screen != Screen::Welcome || next.worker.is_some() {
            self.others.push(next);
        }
        // Never reuse an account's search box, undo history, scroll positions or popups.
        ctx.memory_mut(|m| {
            m.data.clear();
            m.close_popup();
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.request_repaint();
    }

    fn updates(&mut self, ctx: &egui::Context) {
        let app = &mut self.active;
        if app.demo || app.smoke_test {
            return;
        }
        if std::mem::take(&mut app.check_updates) {
            self.updater.check_now(ctx);
        }
        let mut restart = self.updater.poll(ctx, app.prefs.updates);
        let away = self.tray.hidden || !ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if let Some(message) = away.then(|| self.updater.announce()).flatten() {
            app.notify(message, String::new(), Click::Window);
        }
        match self.updater.banner(ctx) {
            Some(Action::Restart) => restart = true,
            Some(Action::Open(url)) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            None => (),
        }
        app.update_status = self.updater.supported().then(|| self.updater.status());
        if restart {
            self.tray.run(ctx, app, "restart");
        }
    }

    /// Opens what was clicked in a notification, switching account when nothing is being edited.
    fn clicks(&mut self, ctx: &egui::Context) {
        let mut target = self.active.notices.next().map(|click| (None, click));
        for (i, app) in self.others.iter_mut().enumerate() {
            if let Some(click) = app.notices.next() {
                target = Some((Some(i), click));
            }
        }
        let Some((account, click)) = target else {
            return;
        };
        self.tray.run(ctx, &mut self.active, "show");
        if let Some(i) = account {
            if !self.active.free() {
                return;
            }
            let next = self.others.remove(i);
            self.switch(ctx, next);
        }
        if let Click::Inbox(message) = click {
            self.active.go_to = Some(super::desktop::Destination::new(message));
        }
    }

    fn accounts(&mut self, ctx: &egui::Context) {
        let mut switch = None;
        let mut open = None;
        let mut offline = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::new("accounts")).show(ctx, |ui| {
            ui.set_width(380.);
            ui.label(title(t("Accounts")));
            if !self.active.account.is_empty() {
                ui.label(muted(&self.active.account));
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(280.)
                .show(ui, |ui| {
                    for (i, app) in self.others.iter().enumerate() {
                        let name = if app.account.is_empty() {
                            t("Signing in…")
                        } else {
                            &app.account
                        };
                        ui.horizontal(|ui| {
                            if ui.button(name).clicked() {
                                switch = Some(i);
                            }
                            if app.mcp.is_some() {
                                ui.label(label("MCP"))
                                    .on_hover_text(t("Local MCP access is on"));
                            }
                        });
                    }
                    for account in &self.saved {
                        if self.others.iter().chain([&self.active]).any(|app| {
                            app.screen != Screen::Welcome && app.settings.same_profile(account)
                        }) {
                            continue;
                        }
                        let name = if account.name.is_empty() {
                            t("Saved account")
                        } else {
                            &account.name
                        };
                        ui.horizontal(|ui| {
                            if ui.button(name).clicked() {
                                open = Some(account.clone());
                            }
                            if crate::offline::Snapshot::path(account).is_some_and(|p| p.is_file())
                                && ui.button(t("Work offline")).clicked()
                            {
                                open = Some(account.clone());
                                offline = true;
                            }
                        });
                    }
                });
            ui.horizontal(|ui| {
                if ui.add(primary(t("Add account"))).clicked() {
                    open = Some(Settings::new_account());
                }
                close = ui.button(t("Cancel")).clicked();
            });
        });
        if let Some(i) = switch {
            let next = self.others.remove(i);
            self.switch(ctx, next);
        } else if let Some(settings) = open {
            let restore = settings.remember;
            let mut next = Outlook::signed_out(settings);
            if offline {
                next.work_offline();
            } else if restore {
                next.connect(ctx, Start::Restore);
            }
            self.switch(ctx, next);
        } else if close || response.should_close() {
            self.active.show_accounts = false;
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        for app in &mut self.others {
            app.prefs = self.active.prefs;
            app.poll();
            app.check_reminders(ctx);
        }
        self.tray.catch_close(ctx, &mut self.active);
        self.updates(ctx);
        self.clicks(ctx);
        self.active.follow_notice();
        let menu = self.active.show_accounts;
        self.active.update(ctx, frame);
        self.active.check_reminders(ctx);
        let elsewhere = self.others.iter().map(Outlook::unread).sum();
        self.tray.update(ctx, &mut self.active, elsewhere);
        if let Some(launches) = &self.launches {
            for view in launches.try_iter() {
                self.tray.run(ctx, &mut self.active, view);
            }
        }
        if self.active.show_accounts {
            if !menu {
                self.saved = Settings::saved_accounts();
            }
            self.accounts(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::finish;

    #[test]
    fn switching_accounts_keeps_workers_and_views_independent() {
        let ctx = egui::Context::default();
        let mut desktop = Desktop::new(&ctx, Launch::Demo, None);
        finish(&mut desktop.active);
        desktop.active.filter = "first mailbox only".to_owned();
        let mut next = Outlook::new(&ctx, Launch::Demo);
        finish(&mut next);
        next.filter = "second".to_owned();
        desktop.switch(&ctx, next);
        assert_eq!(desktop.active.filter, "second");
        assert_eq!(desktop.others.len(), 1);
        let back = desktop.others.remove(0);
        desktop.switch(&ctx, back);
        assert_eq!(desktop.active.filter, "first mailbox only");
        desktop.active.refresh();
        finish(&mut desktop.active);
        assert!(desktop.others[0].worker.is_some());
    }
}
