use super::{icon, style::*, Outlook};
use crate::session::{config_dir, save_json};
use eframe::egui::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub dark: bool,
    pub swedish: bool,
    pub ribbon: bool,
    pub notifications: bool,
    pub notification_details: bool,
    pub reminder: u32,
    pub undo: u32,
    pub tray: bool,
    pub close_to_tray: bool,
    pub updates: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: true,
            swedish: false,
            ribbon: true,
            notifications: true,
            notification_details: true,
            reminder: 15,
            undo: 10,
            tray: true,
            close_to_tray: true,
            updates: true,
        }
    }
}

impl Preferences {
    pub fn load() -> Self {
        config_dir()
            .ok()
            .and_then(|dir| std::fs::read(dir.join("preferences.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn apply(self, ctx: &Context) {
        crate::text::set_swedish(self.swedish);
        apply_theme(ctx, self.dark);
    }
}

impl Outlook {
    pub(super) fn preferences(&mut self, ctx: &Context) {
        if !self.show_preferences {
            return;
        }
        let before = self.prefs;
        let mut done = false;
        let modal = Modal::new(Id::new("preferences")).show(ctx, |ui| {
            ui.set_width(410.);
            ui.horizontal(|ui| {
                ui.label(title(t("Settings")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    done = tool(ui, icon::X, t("Close")).clicked();
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height(ctx.screen_rect().height() - 190.)
                .show(ui, |ui| {
                    ui.label(label(t("Appearance")));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.prefs.swedish, false, "English");
                        ui.selectable_value(&mut self.prefs.swedish, true, "Svenska");
                    });
                    ui.checkbox(&mut self.prefs.dark, t("Dark mode"));
                    ui.checkbox(&mut self.prefs.ribbon, t("Show the mail ribbon"));
                    ui.separator();
                    if self.screen != super::Screen::Welcome {
                        if !self.demo {
                            ui.label(label(t("Outlook signature")));
                            self.signature.preview(ui);
                            if ui.add_enabled(!self.outlook_window && !self.signature.loading,
                                Button::new(t("Refresh from Outlook"))).clicked() {
                                self.load_signature();
                            }
                            ui.label(muted(t("Rusty Outlook checks for changes at sign-in and every 15 minutes. Outlook applies your reply signature during review.")));
                        }
                        ui.label(label(t("Local signature")));
                        ui.add(
                            TextEdit::multiline(&mut self.personal.signature)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text(t("Your email signature")),
                        );
                        ui.checkbox(
                            &mut self.personal.auto_signature,
                            t("Add to new messages automatically"),
                        );
                        ui.separator();
                    }
                    if !self.demo && !self.account.is_empty() && self.settings.remember {
                        let mut enabled = self.cache_enabled;
                        let keep = Checkbox::new(&mut enabled, t("Keep a copy for offline reading"));
                        if ui.add_enabled(self.busy.is_none(), keep).changed() {
                            self.set_offline_copy(enabled);
                        }
                        ui.label(muted(t("Saves recent mail and calendar text on this device without encryption. Turn off to delete the copy.")));
                        ui.separator();
                    }
                    if !self.demo && !self.account.is_empty() {
                        self.mcp_settings(ui);
                        ui.separator();
                    }
                    if !self.demo && self.worker.is_some() && self.screen == super::Screen::Mail {
                        ui.label(label(t("A message is incomplete or doesn’t open?")));
                        ui.label(muted(t("The report describes the page layout. Words, names and addresses are masked. It stays on this device.")));
                        if ui
                            .add_enabled(self.busy.is_none(), Button::new(t("Save layout report")))
                            .clicked()
                        {
                            match config_dir() {
                                Ok(dir) => self.request(super::Request::LayoutReport(dir.join("layout-report.txt"))),
                                Err(error) => self.error = Some(error.to_string()),
                            }
                        }
                        ui.separator();
                    }
                    if let Some(status) = &self.update_status {
                        ui.label(label(t("Updates")));
                        ui.checkbox(&mut self.prefs.updates, t("Check for updates automatically"));
                        ui.horizontal_wrapped(|ui| {
                            self.check_updates |= ui.button(t("Check now")).clicked();
                            ui.label(muted(format!("{} · {status}", env!("CARGO_PKG_VERSION"))));
                        });
                        ui.separator();
                    }
                    ui.label(label(t("Desktop")));
                    ui.checkbox(&mut self.prefs.notifications, t("Notify me about new mail"));
                    ui.add_enabled(
                        self.prefs.notifications,
                        Checkbox::new(
                            &mut self.prefs.notification_details,
                            t("Show the sender and subject"),
                        ),
                    );
                    ui.checkbox(&mut self.prefs.tray, t("Show the system tray icon"));
                    ui.add_enabled(
                        self.prefs.tray,
                        Checkbox::new(
                            &mut self.prefs.close_to_tray,
                            t("Keep running in the tray when I close the window"),
                        ),
                    );
                    if let Some(entry) = crate::autostart::entry().filter(|_| !self.demo) {
                        let mut enabled = entry.exists();
                        if ui
                            .checkbox(&mut enabled, t("Open in the tray when I log in"))
                            .changed()
                        {
                            if let Err(error) = crate::autostart::set(&entry, enabled) {
                                self.error = Some(error.to_string());
                            }
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t("Meeting reminders"));
                        for min in [0, 5, 10, 15, 30, 60] {
                            let caption = if min == 0 {
                                t("Off").into()
                            } else {
                                format!("{min} min")
                            };
                            ui.selectable_value(&mut self.prefs.reminder, min, caption);
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(t("Undo send"));
                        for seconds in [0, 5, 10, 20, 30] {
                            let caption = if seconds == 0 {
                                t("Off").into()
                            } else {
                                format!("{seconds} s")
                            };
                            ui.selectable_value(&mut self.prefs.undo, seconds, caption);
                        }
                    });
                });
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                done |= ui.add(primary(t("Done"))).clicked();
            });
        });
        if self.prefs != before {
            self.prefs.apply(ctx);
            if !self.demo && !self.smoke_test {
                if let Err(error) = config_dir()
                    .and_then(|dir| save_json(&dir.join("preferences.json"), &self.prefs))
                {
                    self.error = Some(error.to_string());
                }
            }
        }
        if done || modal.should_close() {
            if self.screen != super::Screen::Welcome {
                self.save_personal();
            }
            self.show_preferences = false;
        }
    }
}

impl Outlook {
    fn mcp_settings(&mut self, ui: &mut Ui) {
        use crate::mcp::Server;
        ui.label(label("MCP"));
        ui.label(muted(t("Clients with the token can read your mail and calendar and may share data with an AI provider. Only connect clients you trust.")));
        let mut enabled = self.mcp.is_some();
        let change = ui
            .add_enabled(
                self.worker.is_some(),
                Checkbox::new(
                    &mut enabled,
                    t("Allow local AI clients to read this account"),
                ),
            )
            .changed();
        if change && enabled {
            if let Some(commands) = self.worker.as_ref().and_then(super::Worker::mailbox) {
                match Server::enable(&self.settings, commands) {
                    Ok(server) => {
                        self.mcp = Some(server);
                        self.mcp_error = None;
                    }
                    Err(error) => self.mcp_error = Some(error.to_string()),
                }
            }
        }
        let mut revoke = change && !enabled;
        if let Some(error) = &self.mcp_error {
            ui.colored_label(colors().error, t(error));
            revoke |= ui.button(t("Revoke access")).clicked();
        }
        if revoke {
            self.mcp = None;
            self.mcp_error = Server::disable(&self.settings)
                .err()
                .map(|error| error.to_string());
        }
        if let Some(server) = &mut self.mcp {
            let url = format!("http://127.0.0.1:{}/mcp", server.port);
            ui.monospace(&url);
            let mut allow = server.open_unread();
            if ui
                .checkbox(&mut allow, t("Allow opening unread mail"))
                .changed()
            {
                self.mcp_error = server
                    .set_unread(&self.settings, allow)
                    .err()
                    .map(|error| error.to_string());
            }
            ui.label(muted(t(
                "Outlook may mark it as read. Otherwise clients only get previews.",
            )));
            ui.label(muted(t(
                "For Codex, set RUSTY_OUTLOOK_MCP_TOKEN to the copied token in your shell.",
            )));
            let copied = ui.horizontal_wrapped(|ui| {
                if ui.button(t("Copy URL")).clicked() {
                    ui.ctx().copy_text(url.clone());
                } else if ui.button(t("Copy token")).clicked() {
                    ui.ctx().copy_text(server.token().to_owned());
                } else if ui.button(t("Copy Codex command")).clicked() {
                    ui.ctx().copy_text(format!(
                        "codex mcp add rusty-outlook --url {url} --bearer-token-env-var RUSTY_OUTLOOK_MCP_TOKEN"
                    ));
                } else {
                    return false;
                }
                true
            }).inner;
            if copied {
                self.tell(t("Copied"));
            }
        }
    }
}
