use super::{icon, style::*, Editor, MailView, Outlook};
use crate::mail::{addresses, size_label, Compose, Detail, Folder, Message};
use crate::service::{Change, Request};
use eframe::egui::*;

pub(super) const SPLIT_WIDTH: f32 = 810.;

fn row(ui: &mut Ui, msg: &Message, folder: Folder, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 92.), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0, TINT);
    } else if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 0, CANVAS);
    }
    if selected {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(3., rect.height())),
            0,
            BLUE,
        );
    }
    let name = msg.correspondent(folder);
    avatar(p, rect.min + vec2(32., 32.), name, 18.);
    let left = rect.left() + 62.;
    let right = rect.right() - 16.;
    let time = p.text(
        pos2(right, rect.top() + 14.),
        Align2::RIGHT_TOP,
        msg.timestamp(false),
        FontId::proportional(12.5),
        if msg.is_read { MUTED } else { BLUE },
    );
    let text = |top: f32, end: f32, value: &str, size: f32, color: Color32| {
        let mut job =
            text::LayoutJob::simple_singleline(value.to_owned(), FontId::proportional(size), color);
        job.wrap = text::TextWrapping::truncate_at_width((end - left).max(0.));
        p.galley(pos2(left, rect.top() + top), p.layout_job(job), color);
    };
    text(
        12.,
        time.left() - 6.,
        name,
        15.5,
        if msg.is_read { INK } else { BLUE },
    );
    let mut end = right;
    if msg.flagged() {
        p.text(
            pos2(end, rect.top() + 37.),
            Align2::RIGHT_TOP,
            icon::FLAG,
            FontId::proportional(15.),
            ERROR,
        );
        end -= 19.;
    }
    if msg.has_attachments {
        p.text(
            pos2(end, rect.top() + 37.),
            Align2::RIGHT_TOP,
            icon::PAPERCLIP,
            FontId::proportional(15.),
            MUTED,
        );
        end -= 19.;
    }
    text(35., end, msg.title(), 14.5, INK);
    text(
        58.,
        right,
        msg.body_preview.as_deref().unwrap_or_default(),
        13.5,
        MUTED,
    );
    if !msg.is_read {
        p.circle_filled(rect.min + vec2(32., 61.), 3.8, BLUE);
    }
    p.hline(
        rect.left() + 12. ..=rect.right() - 12.,
        rect.bottom(),
        Stroke::new(1.0_f32, LINE),
    );
    response
}

fn actions(
    ui: &mut Ui,
    msg: &Message,
    folder: Folder,
    detail: &Detail,
    account: &str,
) -> (Option<Compose>, Option<Change>) {
    let mut compose = None;
    let mut change = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        if msg.is_draft {
            if ui
                .button(format!("{}  Edit draft", icon::PENCIL_SIMPLE))
                .clicked()
            {
                compose = Some(Compose::edit(msg, detail));
            }
        } else {
            if folder != Folder::Sent
                && ui
                    .button(format!("{}  Reply", icon::ARROW_BEND_UP_LEFT))
                    .clicked()
            {
                compose = Some(Compose::reply(msg));
            }
            if folder != Folder::Sent
                && !msg.reply_copies(account).is_empty()
                && ui.button("Reply all").clicked()
            {
                compose = Some(Compose::reply_all(msg, account));
            }
            if ui
                .button(format!("{}  Forward", icon::ARROW_BEND_UP_RIGHT))
                .clicked()
            {
                compose = Some(Compose::forward(msg));
            }
            let (glyph, hint) = if msg.is_read {
                (icon::ENVELOPE, "Mark unread")
            } else {
                (icon::ENVELOPE_OPEN, "Mark read")
            };
            if tool(ui, glyph, hint).clicked() {
                change = Some(Change::Read(!msg.is_read));
            }
            let hint = if msg.flagged() { "Remove flag" } else { "Flag" };
            if tool(ui, icon::FLAG, hint).clicked() {
                change = Some(Change::Flag(!msg.flagged()));
            }
            if folder != Folder::Archive && tool(ui, icon::ARCHIVE, "Archive").clicked() {
                change = Some(Change::Move(Folder::Archive));
            }
        }
        if folder != Folder::Inbox && (folder != Folder::Drafts || !msg.is_draft) {
            let to = if msg.is_draft {
                Folder::Drafts
            } else {
                Folder::Inbox
            };
            if tool(
                ui,
                icon::TRAY_ARROW_DOWN,
                &format!("Move to {}", to.label()),
            )
            .clicked()
            {
                change = Some(Change::Move(to));
            }
        }
        if folder != Folder::Trash && tool(ui, icon::TRASH, "Move to Deleted").clicked() {
            change = Some(Change::Move(Folder::Trash));
        }
    });
    (compose, change)
}

pub(super) fn web_link(ui: &mut Ui, link: Option<&str>) {
    let Some(url) = link.and_then(|s| reqwest::Url::parse(s).ok()) else {
        return;
    };
    if url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some(
                "outlook.office.com"
                    | "outlook.office365.com"
                    | "outlook.live.com"
                    | "outlook.cloud.microsoft"
            )
        )
    {
        ui.hyperlink_to(
            format!("Open in Outlook  {}", icon::ARROW_SQUARE_OUT),
            url.as_str(),
        );
    }
}

impl Outlook {
    fn shows_message(&self, msg: &Message) -> bool {
        let included = match self.mail_view {
            MailView::All => true,
            MailView::Unread => !msg.is_read,
            MailView::Flagged => msg.flagged(),
        };
        included && msg.matches(&self.filter)
    }

    pub(super) fn clear_hidden_detail(&mut self) {
        if let Some(detail) = &self.detail {
            if !self
                .messages
                .items
                .iter()
                .any(|msg| msg.id == detail.id && self.shows_message(msg))
            {
                self.detail = None;
            }
        }
    }

    pub(super) fn inbox(&mut self, ctx: &Context) {
        let compact = ctx.screen_rect().width() < SPLIT_WIDTH;
        if compact && self.detail.is_none() {
            CentralPanel::default()
                .frame(Frame::new().fill(WHITE))
                .show(ctx, |ui| self.message_list(ui));
            return;
        }
        if !compact {
            SidePanel::left("message list")
                .default_width(354.)
                .width_range(285. ..=440.)
                .frame(Frame::new().fill(WHITE))
                .show(ctx, |ui| self.message_list(ui));
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(WHITE)
                    .inner_margin(Margin::symmetric(22, 18)),
            )
            .show(ctx, |ui| {
                if compact
                    && ui
                        .button(format!(
                            "{}   {}",
                            icon::ARROW_LEFT,
                            self.messages.folder.label()
                        ))
                        .clicked()
                {
                    self.detail = None;
                    return;
                }
                self.reader(ui);
            });
    }

    fn message_list(&mut self, ui: &mut Ui) {
        let folder = self.messages.folder;
        let idle = self.busy.is_none();
        Frame::new()
            .inner_margin(Margin::symmetric(15, 13))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(title(folder.label()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(idle, |ui| {
                            if tool(ui, icon::ARROWS_CLOCKWISE, "Refresh folder").clicked() {
                                self.refresh();
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    let clear = !self.filter.is_empty() || !self.messages.search.is_empty();
                    let width = ui.available_width() - if clear { 72. } else { 36. };
                    let field = ui.add(
                        TextEdit::singleline(&mut self.filter)
                            .id(Id::new("mail-filter"))
                            .desired_width(width - 20.)
                            .hint_text("Filter loaded mail")
                            .margin(Margin::symmetric(9, 8)),
                    );
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.add_enabled_ui(idle, |ui| {
                        if tool(ui, icon::MAGNIFYING_GLASS, "Search this folder (Enter)").clicked()
                            || enter
                        {
                            let query = self.filter.trim().to_owned();
                            self.list(folder, query);
                        }
                        if clear && tool(ui, icon::X, "Clear search").clicked() {
                            self.filter.clear();
                            if !self.messages.search.is_empty() {
                                self.list(folder, String::new());
                            }
                        }
                    });
                });
                if !self.messages.search.is_empty() {
                    ui.add(
                        Label::new(muted(format!("Results for “{}”", self.messages.search)))
                            .truncate(),
                    );
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().button_padding = vec2(8., 4.);
                    ui.selectable_value(&mut self.mail_view, MailView::All, "All");
                    ui.selectable_value(&mut self.mail_view, MailView::Unread, "Unread");
                    ui.selectable_value(&mut self.mail_view, MailView::Flagged, "Flagged");
                });
            });
        self.clear_hidden_detail();
        ui.spacing_mut().item_spacing.y = 0.;
        ui.separator();
        let scroll_id = (
            folder.id(),
            &self.messages.search,
            &self.filter,
            self.mail_view,
        );
        ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0;
                let mut open = None;
                for msg in &self.messages.items {
                    if !self.shows_message(msg) {
                        continue;
                    }
                    shown += 1;
                    let selected = self.detail.as_ref().is_some_and(|d| d.id == msg.id);
                    if row(ui, msg, folder, selected).clicked() && idle {
                        open = Some(msg.id.clone());
                    }
                }
                if let Some(id) = open {
                    self.request(Request::Open(id));
                }
                if shown == 0 && idle && self.error.is_none() {
                    let text = if self.messages.items.is_empty() && self.messages.search.is_empty()
                    {
                        "This folder is empty"
                    } else {
                        "No matching messages"
                    };
                    empty(ui, icon::TRAY, text);
                }
                if let Some(link) = &self.messages.next {
                    let next = Some(link.clone());
                    ui.add_space(12.);
                    ui.vertical_centered(|ui| {
                        if ui.add_enabled(idle, Button::new("Load more")).clicked() {
                            self.request(Request::List {
                                folder,
                                search: self.messages.search.clone(),
                                next,
                            });
                        }
                    });
                }
            });
    }

    fn reader(&mut self, ui: &mut Ui) {
        let Some(detail) = &self.detail else {
            empty(ui, icon::ENVELOPE_SIMPLE_OPEN, "Select a message to read");
            return;
        };
        let Some(msg) = self.messages.items.iter().find(|msg| msg.id == detail.id) else {
            return;
        };
        let idle = self.busy.is_none();
        let mut next = None;
        if self.can_write() {
            let (compose, change) = ui
                .add_enabled_ui(idle, |ui| {
                    actions(ui, msg, self.messages.folder, detail, &self.account)
                })
                .inner;
            if let Some(form) = compose {
                self.editor = Some(Editor::Letter(form));
            }
            if let Some(change) = change {
                next = Some(Request::Change(msg.id.clone(), change));
            }
            ui.add_space(6.);
            ui.separator();
            ui.add_space(8.);
        }
        ScrollArea::vertical()
            .id_salt(&msg.id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(title(msg.title()));
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.), Sense::hover());
                    avatar(ui.painter(), rect.center(), msg.sender(), 20.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.label(label(msg.sender()));
                        if let Some(person) = &msg.from {
                            ui.add(Label::new(muted(person.email())).truncate())
                                .on_hover_text(person.email());
                        }
                    });
                });
                ui.label(muted(msg.timestamp(true)));
                for (field, people) in [
                    ("To", &msg.to_recipients),
                    ("Cc", &msg.cc_recipients),
                    ("Bcc", &msg.bcc_recipients),
                ] {
                    if !people.is_empty() {
                        let text = format!("{field}   {}", addresses(people));
                        ui.add(Label::new(muted(&text)).truncate())
                            .on_hover_text(text);
                    }
                }
                if !detail.attachments.is_empty() {
                    ui.add_space(4.);
                    ui.horizontal_wrapped(|ui| {
                        for file in &detail.attachments {
                            let name = file.filename();
                            let caption = format!(
                                "{}  {}  ·  {}",
                                icon::PAPERCLIP,
                                name,
                                size_label(file.size)
                            );
                            let button = ui
                                .add_enabled(
                                    idle && file.downloadable(),
                                    Button::new(caption).truncate(),
                                )
                                .on_hover_text(format!("Save {name}"))
                                .on_disabled_hover_text("Open this attachment in Outlook.");
                            if button.clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Save attachment")
                                    .set_file_name(name)
                                    .save_file()
                                {
                                    next = Some(Request::Download {
                                        message: msg.id.clone(),
                                        file: file.id.clone(),
                                        path,
                                    });
                                }
                            }
                        }
                    });
                }
                ui.add_space(8.);
                ui.separator();
                ui.add_space(10.);
                ui.add(
                    Label::new(RichText::new(&detail.text).size(16.).color(INK))
                        .wrap()
                        .selectable(true),
                );
                ui.add_space(12.);
                web_link(ui, msg.web_link.as_deref());
            });
        if let Some(request) = next {
            self.request(request);
        }
    }
}
