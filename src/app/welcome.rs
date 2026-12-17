use super::{icon, style::*, web::Account, Activity, Outlook, Start};
use eframe::egui::*;

impl Outlook {
    pub(super) fn welcome(&mut self, ctx: &Context) {
        CentralPanel::default()
            .frame(Frame::new().fill(CANVAS))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(((ui.available_height() - 510.) * 0.36).max(16.));
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(470.);
                        Frame::new()
                            .fill(WHITE)
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .corner_radius(16)
                            .inner_margin(28)
                            .show(ui, |ui| {
                                ui.set_width(410.);
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(icon::ENVELOPE_SIMPLE)
                                                .size(34.)
                                                .color(BLUE),
                                        );
                                        ui.label(title("Rusty Outlook"));
                                        ui.label(muted(concat!("v", env!("CARGO_PKG_VERSION"))));
                                    });
                                    ui.add_space(8.);
                                    if self.worker.is_some() {
                                        self.wait_for_login(ui);
                                    } else if self.native_setup {
                                        self.login_fields(ui);
                                    } else {
                                        self.choose_account(ui);
                                    }
                                });
                            });
                    });
                    ui.add_space(16.);
                });
            });
    }

    fn choose_account(&mut self, ui: &mut Ui) {
        ui.label(
            "Sign in directly with Microsoft to open Outlook mail and calendar in this window.",
        );
        ui.add_space(12.);
        let width = ui.available_width();
        if ui
            .add_sized(
                [width, 44.],
                primary(format!("{}   Work or school account", icon::BRIEFCASE)),
            )
            .clicked()
        {
            self.open_web(Account::Work, ui.ctx());
        }
        if ui
            .add_sized(
                [width, 44.],
                Button::new(format!("{}   Personal Microsoft account", icon::USER)),
            )
            .clicked()
        {
            self.open_web(Account::Personal, ui.ctx());
        }
        ui.checkbox(&mut self.reopen_web, "Open this account type next time");
        ui.add_space(4.);
        ui.label(muted(
            "If your organization requires a browser, open Outlook there instead.",
        ));
        ui.horizontal(|ui| {
            ui.hyperlink_to("Work or school", Account::Work.url());
            ui.label(muted("·"));
            ui.hyperlink_to("Personal Outlook.com", Account::Personal.url());
        });
        ui.add_space(6.);
        ui.separator();
        ui.add_space(4.);
        if ui
            .add_sized([width, 36.], Button::new("Explore demo mailbox"))
            .clicked()
        {
            self.connect(ui.ctx(), Start::Demo);
        }
        ui.label(muted(
            "Try the native Rust interface offline with sample mail and events.",
        ));
        if ui.link("Advanced · Connect with Microsoft Graph").clicked() {
            self.native_setup = true;
            self.error = None;
        }
    }

    fn wait_for_login(&mut self, ui: &mut Ui) {
        if self.busy == Some(Activity::SigningOut) {
            ui.label("Removing saved sign-in…");
            return;
        }
        if self.busy == Some(Activity::Profile) {
            ui.label("Opening your mailbox…");
            return;
        }
        if let Some(prompt) = &self.prompt {
            if let Some(code) = &prompt.code {
                ui.label("Open Microsoft sign-in and enter this code.");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(code).monospace().size(22.));
                    if tool(ui, icon::COPY, "Copy code").clicked() {
                        ui.ctx().copy_text(code.clone());
                    }
                });
            } else {
                ui.label("Complete sign-in in your browser, then return here.");
            }
            if ui.add(primary("Open Microsoft sign-in")).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(prompt.url.clone()));
            }
        }
        if ui.button("Cancel sign-in").clicked() {
            self.worker = None;
            self.busy = None;
            self.prompt = None;
            self.demo = false;
        }
    }

    fn login_fields(&mut self, ui: &mut Ui) {
        if ui
            .link(format!("{}  Back to Microsoft sign-in", icon::ARROW_LEFT))
            .clicked()
        {
            self.native_setup = false;
            self.error = None;
            return;
        }
        ui.label(label("Microsoft application (client) ID"));
        input(ui, &mut self.settings.client_id, "Enter your Entra app ID");
        ui.hyperlink_to(
            "How to register a desktop app",
            "https://github.com/Max-Gulda/rusty-outlook#connect-a-mailbox",
        );
        ui.add_space(6.);
        ui.label(label("Account access"));
        ui.label(muted("Reading mail and your profile is included."));
        ui.checkbox(&mut self.settings.manage_mail, "Send and organize mail");
        ui.checkbox(
            &mut self.settings.calendar,
            "View and manage calendar events",
        );
        ui.checkbox(
            &mut self.settings.remember,
            "Stay signed in using the system keyring",
        );
        ui.collapsing("Sign-in options", |ui| {
            ui.label(muted("Tenant ID or domain for a single organization"));
            input(ui, &mut self.settings.tenant, "Common (default)");
            ui.checkbox(
                &mut self.settings.device_code,
                "Use a device code instead of a browser redirect",
            );
        });
        ui.add_space(6.);
        let enabled = !self.settings.client_id.trim().is_empty();
        if ui
            .add_enabled(
                enabled,
                primary(format!("{}   Sign in with Microsoft", icon::SIGN_IN))
                    .min_size(vec2(ui.available_width(), 40.)),
            )
            .clicked()
        {
            self.connect(ui.ctx(), Start::SignIn);
        }
        if self.has_saved_login && ui.button("Forget saved sign-in").clicked() {
            self.connect(ui.ctx(), Start::Forget);
        }
    }
}
