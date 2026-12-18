use super::{icon, MailView, Outlook, Screen};
use crate::mail::Folder;
use crate::service::Request;
use eframe::egui::*;

pub const WHITE: Color32 = Color32::WHITE;
pub const INK: Color32 = Color32::from_rgb(27, 44, 67);
pub const MUTED: Color32 = Color32::from_rgb(83, 104, 130);
pub const BLUE: Color32 = Color32::from_rgb(17, 91, 195);
pub const TINT: Color32 = Color32::from_rgb(230, 241, 255);
pub const CANVAS: Color32 = Color32::from_rgb(245, 248, 252);
pub const LINE: Color32 = Color32::from_rgb(218, 227, 238);
pub const ERROR: Color32 = Color32::from_rgb(164, 48, 37);
pub const ERROR_BG: Color32 = Color32::from_rgb(255, 237, 233);
const NAVY: Color32 = Color32::from_rgb(20, 39, 67);
const NAV_HOVER: Color32 = Color32::from_rgb(37, 59, 91);
const NAV_TEXT: Color32 = Color32::from_rgb(203, 218, 237);

pub fn configure(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |style| {
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(10., 7.);
        style.spacing.interact_size.y = 30.;
        style.spacing.text_edit_width = 260.;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.5));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(23.));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        let v = &mut style.visuals;
        v.panel_fill = WHITE;
        v.window_fill = WHITE;
        v.faint_bg_color = CANVAS;
        v.extreme_bg_color = CANVAS;
        v.selection.bg_fill = Color32::from_rgb(174, 209, 255);
        v.selection.stroke = Stroke::new(1.0_f32, BLUE);
        v.hyperlink_color = BLUE;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, INK);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, INK);
        v.widgets.inactive.bg_fill = WHITE;
        v.widgets.inactive.weak_bg_fill = CANVAS;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.hovered.weak_bg_fill = TINT;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BLUE);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, BLUE);
        v.widgets.active.weak_bg_fill = TINT;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, BLUE);
        for state in [
            &mut v.widgets.inactive,
            &mut v.widgets.active,
            &mut v.widgets.hovered,
        ] {
            state.corner_radius = CornerRadius::same(6);
            state.expansion = 0.;
        }
    });
}

pub fn logo(ui: &mut Ui, size: f32) {
    let id = Id::new("rusty-outlook-logo");
    let cached = ui.data(|data| data.get_temp::<TextureHandle>(id));
    let texture = cached.unwrap_or_else(|| {
        let icon = eframe::icon_data::from_png_bytes(crate::ICON_PNG).expect("bundled app icon");
        let image = ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        let texture = ui
            .ctx()
            .load_texture("Rusty Outlook", image, TextureOptions::LINEAR);
        ui.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    ui.image((texture.id(), Vec2::splat(size)));
}

pub fn title(text: &str) -> RichText {
    RichText::new(text).size(23.).strong().color(INK)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.5).color(MUTED)
}
pub fn label(text: &str) -> RichText {
    RichText::new(text).size(14.).strong().color(INK)
}

pub fn primary(text: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(text.into()).color(WHITE).size(15.))
        .fill(BLUE)
        .stroke(Stroke::NONE)
        .corner_radius(7)
        .min_size(vec2(0., 36.))
}

pub fn tool(ui: &mut Ui, glyph: &str, hint: &str) -> Response {
    ui.add(
        Button::new(RichText::new(glyph).size(20.))
            .frame(false)
            .min_size(Vec2::splat(30.)),
    )
    .on_hover_text(hint)
}

pub fn input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(
        TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .hint_text(hint)
            .margin(Margin::symmetric(10, 8)),
    )
}

pub fn empty(ui: &mut Ui, glyph: &str, text: &str) {
    ui.add_space((ui.available_height() * 0.32).max(10.));
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(glyph).size(48.).color(BLUE));
        ui.label(RichText::new(text).size(16.).color(MUTED));
    });
}

pub fn avatar(painter: &Painter, center: Pos2, name: &str, radius: f32) {
    let colors = [
        (Color32::from_rgb(223, 237, 254), BLUE),
        (
            Color32::from_rgb(217, 243, 235),
            Color32::from_rgb(22, 107, 91),
        ),
        (
            Color32::from_rgb(243, 231, 251),
            Color32::from_rgb(119, 65, 161),
        ),
        (
            Color32::from_rgb(255, 235, 215),
            Color32::from_rgb(157, 79, 20),
        ),
        (
            Color32::from_rgb(254, 225, 230),
            Color32::from_rgb(162, 53, 79),
        ),
    ];
    let hash = name.bytes().fold(0usize, |sum, byte| sum + byte as usize);
    let initial: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|s| s.chars().next())
        .collect();
    let (fill, ink) = colors[hash % colors.len()];
    painter.circle_filled(center, radius, fill);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        initial.to_uppercase(),
        FontId::proportional(radius * 0.78),
        ink,
    );
}

fn nav_button(ui: &mut Ui, glyph: &str, text: &str, selected: bool, compact: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 39.), Sense::click());
    let p = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(
            rect,
            7,
            if selected {
                Color32::from_rgb(40, 74, 119)
            } else {
                NAV_HOVER
            },
        );
    }
    let ink = if selected { WHITE } else { NAV_TEXT };
    let point = if compact {
        rect.center()
    } else {
        rect.left_center() + vec2(21., 0.)
    };
    p.text(
        point,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(20.),
        ink,
    );
    if !compact {
        p.text(
            rect.left_center() + vec2(44., 0.),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(15.),
            ink,
        );
    }
    response.on_hover_text(text).clicked()
}

fn folder_icon(folder: Folder) -> &'static str {
    match folder {
        Folder::Inbox => icon::TRAY,
        Folder::Drafts => icon::NOTE_PENCIL,
        Folder::Sent => icon::PAPER_PLANE_TILT,
        Folder::Archive => icon::ARCHIVE,
        Folder::Junk => icon::SHIELD_WARNING,
        Folder::Trash => icon::TRASH,
    }
}

impl Outlook {
    pub(super) fn sidebar(&mut self, ctx: &Context) {
        let compact = ctx.screen_rect().width() < 990.;
        let space = if compact { 48. } else { 188. };
        SidePanel::left("sidebar")
            .exact_width(space + 24.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(NAVY)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                let enabled = self.editor.is_none() && self.busy.is_none();
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.add_space(6.);
                    logo(ui, 28.);
                    if !compact {
                        ui.label(
                            RichText::new("Rusty Outlook")
                                .size(19.)
                                .strong()
                                .color(WHITE),
                        );
                    }
                });
                ui.add_space(16.);
                ui.add_enabled_ui(enabled, |ui| {
                    if self.screen == Screen::Calendar || self.can_write() {
                        let is_event = self.screen == Screen::Calendar;
                        let (glyph, text) = if is_event {
                            (icon::CALENDAR_PLUS, "New event")
                        } else {
                            (icon::PENCIL_SIMPLE, "New message")
                        };
                        let caption = if compact {
                            glyph.to_owned()
                        } else {
                            format!("{glyph}   {text}")
                        };
                        if ui
                            .add_sized([space, 40.], primary(caption))
                            .on_hover_text(text)
                            .clicked()
                        {
                            self.new_item();
                        }
                    } else {
                        ui.label(
                            RichText::new(if compact {
                                icon::LOCK
                            } else {
                                "Read-only mail"
                            })
                            .color(NAV_TEXT),
                        );
                    }
                    ui.add_space(12.);
                    ui.spacing_mut().item_spacing.y = 3.;
                    for folder in Folder::ALL {
                        let selected =
                            self.screen == Screen::Mail && self.messages.folder == folder;
                        if nav_button(ui, folder_icon(folder), folder.label(), selected, compact) {
                            self.filter.clear();
                            self.mail_view = MailView::All;
                            self.list(folder, String::new());
                        }
                    }
                    if self.has_calendar() {
                        ui.add_space(10.);
                        ui.visuals_mut().widgets.noninteractive.bg_stroke =
                            Stroke::new(1.0_f32, NAV_HOVER);
                        ui.separator();
                        ui.add_space(10.);
                        if nav_button(
                            ui,
                            icon::CALENDAR_BLANK,
                            "Calendar",
                            self.screen == Screen::Calendar,
                            compact,
                        ) {
                            self.request(Request::Week(self.date));
                        }
                    }
                });
                let show_account = !compact && ui.available_height() >= 70.;
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        let caption = if self.demo { "Leave demo" } else { "Sign out" };
                        if nav_button(ui, icon::SIGN_OUT, caption, false, compact) {
                            self.request(Request::Disconnect);
                        }
                    });
                    if show_account {
                        let user = if self.demo {
                            "Demo mailbox"
                        } else {
                            self.account.as_str()
                        };
                        ui.add(Label::new(RichText::new(user).size(13.5).color(WHITE)).truncate())
                            .on_hover_text(&self.account);
                    }
                });
            });
    }
}
