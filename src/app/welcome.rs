use super::{icon, style::*, Activity, Outlook, Start};
use eframe::egui::*;

impl Outlook {
    pub(super) fn welcome(&mut self, ctx: &Context) {
        CentralPanel::default()
            .frame(Frame::new().fill(colors().canvas))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    let id = ui.make_persistent_id("sign-in height");
                    let card_height = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_default();
                    ui.add_space(((ui.available_height() - card_height) * 0.48).max(16.));
                    let card = ui.vertical_centered(|ui| {
                        ui.set_max_width(470.);
                        Frame::new()
                            .fill(colors().paper)
                            .stroke(Stroke::new(1.0_f32, colors().line))
                            .corner_radius(8)
                            .inner_margin(28)
                            .show(ui, |ui| {
                                ui.set_width(410.);
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.horizontal(|ui| {
                                        logo(ui, 36.);
                                        ui.label(title("Rusty Outlook"));
                                        if tool(ui, icon::GEAR, t("Settings")).clicked() {
                                            self.show_preferences = true;
                                        }
                                        ui.label(muted(concat!("v", env!("CARGO_PKG_VERSION"))));
                                    });
                                    ui.add_space(8.);
                                    if self.worker.is_some() {
                                        self.wait_for_login(ui);
                                    } else {
                                        self.login_fields(ui);
                                    }
                                });
                            });
                    });
                    let height = card.response.rect.height();
                    if (height - card_height).abs() > 1. {
                        ui.data_mut(|d| d.insert_temp(id, height));
                        ctx.request_discard("Center the sign-in form after its size changes");
                    }
                    ui.add_space(16.);
                });
            });
    }

    fn wait_for_login(&mut self, ui: &mut Ui) {
        if self.busy == Some(Activity::SigningOut) {
            ui.label(t("Removing saved sign-in…"));
            return;
        }
        if self.busy == Some(Activity::Profile) {
            ui.label(t("Opening your mailbox…"));
            return;
        }
        if self.prompt {
            ui.label(t("Complete Microsoft sign-in in the separate window. Your mailbox will open automatically."));
        } else {
            ui.label(t("Checking for a Microsoft session in the background…"));
        }
        if ui.button(t("Cancel sign-in")).clicked() {
            self.worker = None;
            self.busy = None;
            self.prompt = false;
            self.demo = false;
        }
    }

    fn login_fields(&mut self, ui: &mut Ui) {
        ui.add_space(6.);
        ui.label(title(t("Sign in to your account")));
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.settings.personal, false, t("Work or school"));
            ui.radio_value(&mut self.settings.personal, true, t("Personal"));
        });
        ui.checkbox(
            &mut self.settings.remember,
            t("Stay signed in on this device"),
        )
        .on_hover_text(t("Keep a separate browser profile for your next sign-in."));
        ui.add_space(10.);
        if ui
            .add_sized(
                [ui.available_width(), 42.],
                primary(t("Sign in with Microsoft")),
            )
            .clicked()
        {
            self.connect(ui.ctx(), Start::SignIn);
        }
        if !self.smoke_test && ui.button(t("Switch or add account")).clicked() {
            self.show_accounts = true;
        }
        if self.has_saved_login
            && crate::offline::Snapshot::path(&self.settings).is_some_and(|p| p.is_file())
            && ui.button(t("Work offline")).clicked()
        {
            self.work_offline();
        }
        if self.has_saved_login && ui.button(t("Forget saved sign-in")).clicked() {
            self.confirm = Some(super::Confirmation::Forget);
        }
        ui.add_space(8.);
        ui.label(muted(t("Mail and calendar use a separate browser in the background. Opening a conversation marks it as read.")));
        ui.add_space(10.);
        ui.separator();
        if ui
            .add_sized(
                [ui.available_width(), 36.],
                Button::new(t("Explore demo mailbox")),
            )
            .clicked()
        {
            self.connect(ui.ctx(), Start::Demo);
        }
    }
}
