use super::{icon, style::*, MailView, Outlook, Request};
use crate::mail::{Folder, InboxTab};
use eframe::egui::*;

impl Outlook {
    pub(super) fn folder_list(&mut self, ui: &mut Ui, compact: bool) {
        let folders = self.messages.folders();
        ScrollArea::vertical()
            .id_salt("folder tree")
            .show(ui, |ui| {
                if !compact && !self.personal.favorites.is_empty() {
                    ui.label(label(t("Favorites")));
                    for folder in self.personal.favorites.clone() {
                        if folders.contains(&folder) {
                            self.folder_button(ui, &folder, false);
                        }
                    }
                    ui.add_space(6.);
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    if !compact {
                        ui.label(label(t("Folders")));
                    }
                    if tool(ui, icon::FOLDER_PLUS, t("New folder")).clicked() {
                        self.new_folder = Some(String::new());
                    }
                });
                ui.spacing_mut().item_spacing.y = 1.;
                for folder in folders {
                    self.folder_button(ui, &folder, compact);
                }
            });
    }

    fn folder_button(&mut self, ui: &mut Ui, folder: &Folder, compact: bool) {
        let active = self.messages.query.is_empty() && folder == &self.messages.folder;
        let count = self
            .messages
            .folders
            .iter()
            .find(|f| f.folder == *folder)
            .and_then(|f| f.unread)
            .or_else(|| active.then(|| self.messages.items.iter().filter(|m| !m.is_read).count()))
            .unwrap_or(0);
        let name = folder.display();
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
        let p = ui.painter();
        if active || response.hovered() {
            p.rect_filled(
                rect,
                4,
                if active {
                    colors().selected
                } else {
                    colors().line
                },
            );
        }
        let ink = if active { colors().blue } else { colors().ink };
        let pos = rect.left_center();
        p.text(
            pos + vec2(20., 0.),
            Align2::CENTER_CENTER,
            folder_icon(folder),
            FontId::proportional(19.),
            ink,
        );
        if !compact {
            let mut end = rect.right() - 10.;
            if count > 0 {
                let badge = p.text(
                    pos2(end, pos.y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::proportional(14.),
                    colors().blue,
                );
                end = badge.left() - 5.;
            }
            let mut job =
                text::LayoutJob::simple_singleline(name.into(), FontId::proportional(14.5), ink);
            job.wrap = text::TextWrapping::truncate_at_width((end - pos.x - 39.).max(1.));
            let galley = p.layout_job(job);
            p.galley(pos + vec2(39., -galley.size().y * 0.5), galley, ink);
        } else if count > 0 {
            p.circle_filled(rect.right_top() + vec2(-6., 7.), 3.5, colors().blue);
        }
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), active, name)
        });
        let response = response.on_hover_text(format!("{name} · {count} {}", t("unread")));
        if response.clicked() {
            self.filter.clear();
            self.mail_view = MailView::All;
            self.list(folder.clone());
        }
        response.context_menu(|ui| {
            let favorite = self.personal.favorites.contains(folder);
            if ui
                .button(t(if favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                }))
                .clicked()
            {
                if favorite {
                    self.personal.favorites.retain(|f| f != folder);
                } else {
                    self.personal.favorites.push(folder.clone());
                }
                self.save_personal();
                ui.close_menu();
            }
        });
    }

    pub(super) fn create_folder(&mut self, ctx: &Context) {
        let Some(name) = &mut self.new_folder else {
            return;
        };
        let mut create = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("new folder")).show(ctx, |ui| {
            ui.set_width(320.);
            ui.label(title(t("New folder")));
            let field = input(ui, name, t("Folder name"));
            if !field.has_focus() {
                field.request_focus();
            }
            let trimmed = name.trim();
            let valid = !trimmed.is_empty()
                && trimmed.len() <= 255
                && !trimmed.contains(['/', '\\', '\n', '\r'])
                && !self
                    .messages
                    .folders()
                    .iter()
                    .any(|f| f.display().eq_ignore_ascii_case(trimmed));
            ui.horizontal(|ui| {
                cancel = ui.button(t("Cancel")).clicked();
                create = ui.add_enabled(valid, primary(t("Create"))).clicked()
                    || (valid && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
        });
        if create {
            let name = name.trim().to_owned();
            self.new_folder = None;
            self.request(Request::CreateFolder(name));
        } else if cancel || modal.should_close() {
            self.new_folder = None;
        }
    }

    pub(super) fn focus_tabs(&mut self, ui: &mut Ui) {
        let Some(tab) = self.messages.tab else { return };
        for (value, caption) in [(InboxTab::Focused, "Focused"), (InboxTab::Other, "Other")] {
            if value == InboxTab::Other {
                ui.add_space(11.);
            }
            let selected = tab == value;
            let response = ui.add(
                Button::new(RichText::new(t(caption)).size(15.).color(if selected {
                    colors().blue
                } else {
                    colors().muted
                }))
                .frame(false),
            );
            if selected {
                ui.painter().hline(
                    response.rect.x_range(),
                    response.rect.bottom(),
                    Stroke::new(2.5_f32, colors().blue),
                );
            } else if response.clicked() {
                self.request(Request::List {
                    folder: Folder::Inbox,
                    tab: Some(value),
                    query: String::new(),
                    next: None,
                });
            }
        }
    }
}
