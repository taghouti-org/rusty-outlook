use super::{style::*, Outlook};
use eframe::egui::*;

impl Outlook {
    pub(super) fn advanced_search(&mut self, ctx: &Context) {
        let Some(form) = &mut self.advanced else {
            return;
        };
        let mut close = false;
        let mut submit = false;
        let modal = Modal::new(Id::new("advanced search")).show(ctx, |ui| {
            ui.set_width(440.);
            ui.label(title(t("Advanced search")));
            ui.separator();
            Grid::new("criteria").num_columns(2).show(ui, |ui| {
                for (field, caption, hint) in [
                    (&mut form.keywords, "Keywords", "Search all folders"),
                    (&mut form.from, "From", "Name or address"),
                    (&mut form.to, "To", "Name or address"),
                    (&mut form.subject, "Subject", "Subject"),
                    (&mut form.category, "Category", "Category"),
                    (&mut form.after, "Received from", "YYYY-MM-DD"),
                    (&mut form.before, "Through", "YYYY-MM-DD"),
                ] {
                    ui.label(t(caption));
                    ui.add(
                        TextEdit::singleline(field)
                            .hint_text(t(hint))
                            .desired_width(280.)
                            .margin(Margin::symmetric(8, 6)),
                    );
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut form.attachments, t("Has attachments"));
                ui.checkbox(&mut form.flagged, t("Flagged"));
            });
            let query = form.query();
            if let Err(error) = &query {
                ui.colored_label(colors().error, t(&error.to_string()));
            }
            ui.horizontal(|ui| {
                close = ui.button(t("Cancel")).clicked();
                if ui.button(t("Clear")).clicked() {
                    *form = Default::default();
                }
                submit = ui
                    .add_enabled(query.is_ok(), primary(t("Search")))
                    .clicked()
                    || (query.is_ok() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
        });
        if submit {
            if let Ok(query) = form.query() {
                self.filter = query;
                self.advanced = None;
                self.search();
            }
        } else if close || modal.should_close() {
            self.advanced = None;
        }
    }
}
