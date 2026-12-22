use super::{icon, style::*, Editor, MailView, Outlook};
use crate::mail::{addresses, size_label, Compose, Detail, Folder, Message};
use crate::service::{Change, Request};
use crate::view::View;
use eframe::egui::*;

pub(super) const SPLIT_WIDTH: f32 = 865.;

pub(super) fn row(ui: &mut Ui, msg: &Message, name: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 84.), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0, colors().tint);
    } else if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 0, colors().canvas);
    }
    if selected {
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(3., rect.height())),
            0,
            colors().blue,
        );
    }
    avatar(p, rect.min + vec2(32., 32.), name, 18.);
    let left = rect.left() + 62.;
    let right = rect.right() - 16.;
    let time = p.text(
        pos2(right, rect.top() + 14.),
        Align2::RIGHT_TOP,
        msg.timestamp(false),
        FontId::proportional(12.5),
        if msg.is_read {
            colors().muted
        } else {
            colors().blue
        },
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
        if msg.is_read {
            colors().ink
        } else {
            colors().blue
        },
    );
    let mut end = right;
    if msg.pinned {
        p.text(
            pos2(end, rect.top() + 37.),
            Align2::RIGHT_TOP,
            icon::PUSH_PIN,
            FontId::proportional(14.5),
            colors().blue,
        );
        end -= 19.;
    }
    for name in msg.categories.iter().take(3) {
        p.circle_filled(
            pos2(end - 5., rect.top() + 43.),
            4.,
            super::commands::category_color(name),
        );
        end -= 12.;
    }
    if msg.flagged() {
        p.text(
            pos2(end, rect.top() + 37.),
            Align2::RIGHT_TOP,
            icon::FLAG,
            FontId::proportional(14.5),
            colors().error,
        );
        end -= 19.;
    }
    if msg.has_attachments {
        p.text(
            pos2(end, rect.top() + 37.),
            Align2::RIGHT_TOP,
            icon::PAPERCLIP,
            FontId::proportional(14.5),
            colors().muted,
        );
        end -= 19.;
    }
    text(
        35.,
        end,
        msg.title(),
        14.5,
        if msg.is_read {
            colors().ink
        } else {
            colors().blue
        },
    );
    text(
        58.,
        right,
        msg.body_preview.as_deref().unwrap_or_default(),
        13.5,
        colors().muted,
    );
    if !msg.is_read {
        p.circle_filled(rect.min + vec2(32., 61.), 3.8, colors().blue);
    }
    p.hline(
        rect.left() + 12. ..=rect.right() - 12.,
        rect.bottom(),
        Stroke::new(1.0_f32, colors().line),
    );
    response
}

fn actions(
    ui: &mut Ui,
    msg: &Message,
    messages: &crate::service::Messages,
    detail: &Detail,
    account: &str,
    live: bool,
) -> (Option<Compose>, Option<Change>) {
    let searching = !messages.query.is_empty();
    let folder = &messages.folder;
    let mut compose = None;
    let mut change = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        if msg.is_draft {
            if ui
                .button(format!("{}  {}", icon::PENCIL_SIMPLE, t("Edit draft")))
                .clicked()
            {
                compose = Some(Compose::edit(msg, detail));
            }
        } else {
            if (searching || folder != &Folder::Sent)
                && ui
                    .button(format!("{}  {}", icon::ARROW_BEND_UP_LEFT, t("Reply")))
                    .clicked()
            {
                compose = Some(Compose::reply(msg));
            }
            if (searching || folder != &Folder::Sent)
                && (live || !msg.reply_copies(account).is_empty())
                && ui.button(t("Reply all")).clicked()
            {
                compose = Some(Compose::reply_all(msg, account));
            }
            if ui
                .button(format!("{}  {}", icon::ARROW_BEND_UP_RIGHT, t("Forward")))
                .clicked()
            {
                compose = Some(Compose::forward(msg));
            }
            let hint = if msg.is_read {
                "Mark unread"
            } else {
                "Mark read"
            };
            if ui.button(t(hint)).clicked() {
                change = Some(Change::Read(!msg.is_read));
            }
            let hint = if msg.flagged() { "Remove flag" } else { "Flag" };
            if tool(ui, icon::FLAG, t(hint)).clicked() {
                change = Some(Change::Flag(!msg.flagged()));
            }
            if (searching || folder != &Folder::Archive)
                && tool(ui, icon::ARCHIVE, t("Archive")).clicked()
            {
                change = Some(Change::Move(Folder::Archive));
            }
            ui.menu_button(format!("{}  {}", icon::FOLDER_OPEN, t("Move")), |ui| {
                for to in messages.folders() {
                    if matches!(to, Folder::Snoozed | Folder::Sent | Folder::Drafts) {
                        continue;
                    }
                    if (searching || &to != folder) && ui.button(to.display()).clicked() {
                        change = Some(Change::Move(to));
                        ui.close_menu();
                    }
                }
            });
        }
        if (searching || folder != &Folder::Trash)
            && tool(ui, icon::TRASH, t("Move to Deleted")).clicked()
        {
            change = Some(Change::Move(Folder::Trash));
        }
    });
    (compose, change)
}

impl Outlook {
    pub(super) fn shows_message(&self, msg: &Message) -> bool {
        let included = match self.mail_view {
            MailView::All => true,
            // Opening an unread item can mark it read in Outlook. Keep it open until the user moves on.
            MailView::Unread => {
                !msg.is_read
                    || self
                        .detail
                        .as_ref()
                        .is_some_and(|d| d.id == msg.id && d.read == Some(true))
            }
            MailView::Flagged => msg.flagged(),
            MailView::Pinned => msg.pinned,
            MailView::Attachments => msg.has_attachments,
        };
        included && (self.messages.query == self.filter.trim() || msg.matches(&self.filter))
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
                .frame(Frame::new().fill(colors().paper))
                .show(ctx, |ui| self.message_list(ui));
            return;
        }
        if !compact {
            SidePanel::left("message list")
                .default_width(354.)
                .width_range(285. ..=440.)
                .frame(Frame::new().fill(colors().paper))
                .show(ctx, |ui| self.message_list(ui));
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(colors().paper)
                    .inner_margin(Margin::symmetric(22, 18)),
            )
            .show(ctx, |ui| {
                if compact
                    && ui
                        .button(format!(
                            "{}   {}",
                            icon::ARROW_LEFT,
                            self.messages.folder.display()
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
        let folder = self.messages.folder.clone();
        let idle = self.busy.is_none() && !self.outlook_window;
        Frame::new()
            .inner_margin(Margin::symmetric(15, 13))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let name = if self.messages.query.is_empty() {
                        folder.display()
                    } else {
                        t("Results")
                    };
                    let width = (ui.available_width()
                        - if self.prefs.swedish { 150. } else { 135. })
                    .max(65.);
                    ui.add_sized(
                        vec2(width, 34.),
                        Label::new(title(name)).halign(Align::Min).truncate(),
                    )
                    .on_hover_text(name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.refresh_button(ui);
                    });
                });
                ui.add_enabled_ui(idle, |ui| ui.horizontal(|ui| self.filter_bar(ui)));
            });
        self.clear_hidden_detail();
        ui.spacing_mut().item_spacing.y = 0.;
        ui.separator();
        let scroll_id = (&folder, &self.filter, self.mail_view, self.messages.tab);
        ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let rows = self.ordered();
                let shown = rows.len();
                let mut next = None;
                let mut check = None;
                for msg in &rows {
                    let mut checked = self.commands.selected.contains(&msg.id);
                    let selected = checked || self.detail.as_ref().is_some_and(|d| d.id == msg.id);
                    let name = if !self.demo {
                        msg.sender()
                    } else {
                        msg.correspondent(&folder)
                    };
                    let response = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            ui.add_space(6.);
                            if ui
                                .add_enabled(idle, Checkbox::without_text(&mut checked))
                                .on_hover_text(t("Select"))
                                .changed()
                            {
                                check = Some((msg.id.clone(), checked));
                            }
                            row(ui, msg, name, selected)
                        })
                        .inner;
                    if !idle {
                        continue;
                    }
                    if response.clicked() {
                        if ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                            check = Some((msg.id.clone(), !checked));
                        } else if !self.demo && msg.is_draft {
                            next = Some(Request::Show(View::Draft(msg.id.clone())));
                        } else {
                            next = Some(Request::Open(msg.id.clone()));
                        }
                    }
                    response.context_menu(|ui| {
                        for (title, change) in [
                            (
                                if msg.is_read {
                                    "Mark unread"
                                } else {
                                    "Mark read"
                                },
                                Change::Read(!msg.is_read),
                            ),
                            (
                                if msg.flagged() { "Remove flag" } else { "Flag" },
                                Change::Flag(!msg.flagged()),
                            ),
                        ] {
                            if ui.button(t(title)).clicked() {
                                next = Some(Request::Change(msg.id.clone(), change));
                                ui.close_menu();
                            }
                        }
                    });
                }
                if let Some((id, checked)) = check {
                    if ui.input(|i| i.modifiers.shift) {
                        let ids = rows.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
                        self.commands.select_range(&ids, &id);
                    } else {
                        self.commands.check(&id, checked);
                    }
                }
                if let Some(request) = next {
                    self.commands.reset_selection();
                    self.request(request);
                }
                if shown == 0 && idle && self.error.is_none() {
                    let text = if !self.messages.query.is_empty() {
                        "No matching messages"
                    } else if !self.demo && self.messages.items.is_empty() {
                        "No messages visible. Refresh or open Outlook."
                    } else if self.messages.items.is_empty() {
                        "This folder is empty"
                    } else {
                        "No matching messages"
                    };
                    empty(ui, icon::TRAY, t(text));
                }
                if let Some(link) = &self.messages.next {
                    let next = Some(link.clone());
                    ui.add_space(12.);
                    ui.vertical_centered(|ui| {
                        if ui.add_enabled(idle, Button::new(t("Load more"))).clicked() {
                            self.request(Request::List {
                                folder: folder.clone(),
                                tab: self.messages.tab,
                                query: self.messages.query.clone(),
                                next,
                            });
                        }
                    });
                }
            });
    }

    fn reader(&mut self, ui: &mut Ui) {
        let Some(detail) = &mut self.detail else {
            empty(
                ui,
                icon::ENVELOPE_SIMPLE_OPEN,
                t("Select a message to read"),
            );
            return;
        };
        let Some(msg) = self.messages.items.iter().find(|msg| msg.id == detail.id) else {
            return;
        };
        let idle = self.busy.is_none() && !self.outlook_window;
        let mut next = None;
        if !self.outlook_window
            && self.commands.selected.is_empty()
            && (!self.prefs.ribbon || msg.is_draft)
        {
            let (compose, change) = ui
                .add_enabled_ui(idle, |ui| {
                    actions(ui, msg, &self.messages, detail, &self.account, !self.demo)
                })
                .inner;
            if let Some(form) = compose {
                if msg.is_draft && !self.demo {
                    next = Some(Request::Show(View::Draft(msg.id.clone())));
                } else {
                    self.editor = Some(Editor::Letter(form));
                }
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
                if !self.demo {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(idle, Button::new(t("View original HTML")))
                            .clicked()
                        {
                            next = Some(Request::Show(View::Original(msg.id.clone())));
                        }
                        if detail.drawn.is_some() {
                            let caption = if detail.plain {
                                "Show as HTML"
                            } else {
                                "Show as text"
                            };
                            if ui
                                .button(t(caption))
                                .on_hover_text(t("Text can be selected and copied"))
                                .clicked()
                            {
                                detail.plain = !detail.plain;
                            }
                        }
                        if detail.invitation
                            && ui
                                .add_enabled(idle, primary(t("Respond to invitation")))
                                .clicked()
                        {
                            next = Some(Request::Show(View::Invitation(msg.id.clone())));
                        }
                    });
                }
                if !msg.categories.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for name in &msg.categories {
                            ui.colored_label(
                                super::commands::category_color(name),
                                format!("{}  {name}", icon::TAG),
                            );
                        }
                    });
                }
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.), Sense::hover());
                    avatar(ui.painter(), rect.center(), msg.sender(), 20.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.label(label(msg.sender()));
                        if let Some(person) = msg
                            .from
                            .as_ref()
                            .filter(|person| !person.email().is_empty())
                        {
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
                        let text = format!("{}   {}", t(field), addresses(people));
                        ui.add(Label::new(muted(&text)).truncate())
                            .on_hover_text(text);
                    }
                }
                if msg.to_recipients.is_empty() {
                    for line in &detail.recipients {
                        ui.add(Label::new(muted(line)).truncate())
                            .on_hover_text(line);
                    }
                }
                if !detail.attachments.is_empty() {
                    ui.add_space(4.);
                    ui.horizontal_wrapped(|ui| {
                        for file in &detail.attachments {
                            let name = file.filename();
                            let caption = if file.size == 0 {
                                format!("{}  {name}", icon::PAPERCLIP)
                            } else {
                                format!(
                                    "{}  {}  ·  {}",
                                    icon::PAPERCLIP,
                                    name,
                                    size_label(file.size)
                                )
                            };
                            let button = ui
                                .add_enabled(idle, Button::new(caption).truncate())
                                .on_hover_text(format!("{} {name}", t("Save")));
                            if button.clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title(t("Save attachment"))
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
                if detail.expandable
                    && ui
                        .add_enabled(idle, Button::new(t("Show previous messages")))
                        .clicked()
                {
                    next = Some(Request::Expand(msg.id.clone()));
                }
                let width = ui.available_width() as u32;
                let dark = ui.visuals().dark_mode;
                if detail.html
                    && idle
                    && next.is_none()
                    && (detail.asked.0.abs_diff(width) > 8 || detail.asked.1 != dark)
                    && !ui.input(|i| i.pointer.any_down())
                {
                    detail.asked = (width, dark);
                    next = Some(Request::Draw {
                        id: detail.id.clone(),
                        width,
                        scale: ui.ctx().pixels_per_point(),
                        dark,
                    });
                }
                match &mut detail.drawn {
                    Some(document) if !detail.plain => drawn_message(ui, document),
                    _ => message_body(ui, detail),
                }
            });
        if let Some(request) = next {
            self.request(request);
        }
    }
}

fn drawn_message(ui: &mut Ui, document: &mut crate::view::Document) {
    let origin = ui.cursor().min;
    let zoom = (ui.available_width() / document.width as f32).min(1.);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        for tile in &mut document.tiles {
            if let Some(pixels) = tile.pixels.take() {
                tile.texture = Some(ui.ctx().load_texture(
                    "message",
                    pixels,
                    TextureOptions::LINEAR,
                ));
            }
            if let Some(texture) = &tile.texture {
                let [width, height] = tile.size.map(|v| v as f32 * zoom);
                ui.add(Image::new(texture).fit_to_exact_size(vec2(width, height)));
            }
        }
    });
    for (index, link) in document.links.iter().enumerate() {
        let [x, y, width, height] = link.area.map(|v| v * zoom);
        let area = Rect::from_min_size(origin + vec2(x, y), vec2(width, height));
        if !ui.is_rect_visible(area) {
            continue;
        }
        let response = ui
            .interact(area, ui.id().with(("link", index)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&link.url);
        if response.clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(&link.url));
        }
    }
    if document.truncated {
        ui.add_space(8.);
        ui.label(muted(t(
            "This exchange is very long. Choose Show as text to read the rest.",
        )));
    }
}

fn message_body(ui: &mut Ui, detail: &mut Detail) {
    if detail.content.is_empty() {
        if detail.text.trim().is_empty() {
            ui.label(muted(t("This message has no text.")));
            return;
        }
        ui.add(Label::new(&detail.text).wrap().selectable(true));
        return;
    }
    let mut content = &mut detail.content[..];
    if !content[0].section {
        return formatted(ui, content);
    }
    let mut number = 0;
    while let Some((header, parts)) = content.split_first_mut() {
        let end = parts.iter().position(|p| p.section).unwrap_or(parts.len());
        let (body, rest) = parts.split_at_mut(end);
        CollapsingHeader::new(&header.text)
            .id_salt((&detail.id, number))
            .default_open(number == 0)
            .show(ui, |ui| formatted(ui, body));
        number += 1;
        content = rest;
    }
}

pub(super) fn formatted(ui: &mut Ui, content: &mut [crate::mail::Part]) {
    ui.spacing_mut().item_spacing.y = 4.;
    for line in content
        .split_mut(|part| part.text == "\n")
        .filter(|line| !line.is_empty())
    {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(0., 4.);
            for part in line {
                if let Some(data) = part.image.take() {
                    part.texture = Some(ui.ctx().load_texture(
                        "inline mail image",
                        data,
                        TextureOptions::LINEAR,
                    ));
                }
                if let Some(texture) = &part.texture {
                    ui.add(Image::new(texture).max_width(ui.max_rect().width()))
                        .on_hover_text(&part.text);
                } else {
                    let mut text = RichText::new(&part.text);
                    if part.bold {
                        text = text.strong();
                    }
                    if part.heading {
                        text = text.size(19.);
                    }
                    if part.underline {
                        text = text.underline();
                    }
                    if part.italic {
                        text = text.italics();
                    }
                    if part.link.starts_with("https://") || part.link.starts_with("http://") {
                        ui.hyperlink_to(text, &part.link).on_hover_text(&part.link);
                    } else {
                        ui.add(Label::new(text).wrap().selectable(true));
                    }
                }
            }
        });
    }
}
