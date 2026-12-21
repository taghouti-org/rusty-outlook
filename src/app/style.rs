use super::{icon, Outlook, Screen};
use crate::mail::Folder;
use crate::service::Request;
use crate::view::View;
use eframe::egui::*;

pub(super) use crate::text::{date as date_label, t};

pub const BRAND: Color32 = Color32::from_rgb(15, 108, 189);
pub const WHITE: Color32 = Color32::WHITE;

pub struct Palette {
    pub paper: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub blue: Color32,
    pub tint: Color32,
    pub canvas: Color32,
    pub line: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub selected: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
static LIGHT: Palette = Palette {
    paper: WHITE,
    ink: rgb(36, 36, 36),
    muted: rgb(90, 90, 90),
    blue: BRAND,
    tint: rgb(229, 241, 252),
    canvas: rgb(245, 245, 245),
    line: rgb(227, 227, 227),
    error: rgb(164, 48, 37),
    error_bg: rgb(255, 237, 233),
    selected: rgb(207, 228, 250),
};
static DARK: Palette = Palette {
    paper: rgb(32, 32, 32),
    ink: rgb(245, 245, 245),
    muted: rgb(193, 193, 193),
    blue: rgb(119, 193, 255),
    tint: rgb(31, 59, 82),
    canvas: rgb(43, 43, 43),
    line: rgb(65, 65, 65),
    error: rgb(255, 165, 155),
    error_bg: rgb(80, 40, 41),
    selected: rgb(33, 74, 108),
};

thread_local! {
    static PALETTE: std::cell::Cell<&'static Palette> = const { std::cell::Cell::new(&LIGHT) };
}

pub fn colors() -> &'static Palette {
    PALETTE.get()
}

pub fn configure(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    apply_theme(ctx, false);
}

pub fn apply_theme(ctx: &Context, dark: bool) {
    PALETTE.set(if dark { &DARK } else { &LIGHT });
    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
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
        v.panel_fill = colors().paper;
        v.window_fill = colors().paper;
        v.hyperlink_color = colors().blue;
        v.faint_bg_color = colors().canvas;
        v.extreme_bg_color = colors().canvas;
        v.selection.bg_fill = colors().selected;
        v.selection.stroke = Stroke::new(1.0_f32, colors().blue);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors().line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors().ink);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors().ink);
        v.widgets.inactive.bg_fill = colors().paper;
        v.widgets.inactive.weak_bg_fill = colors().canvas;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors().line);
        v.widgets.hovered.weak_bg_fill = colors().tint;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors().blue);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors().blue);
        v.widgets.active.weak_bg_fill = colors().tint;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors().blue);
        for state in [
            &mut v.widgets.inactive,
            &mut v.widgets.active,
            &mut v.widgets.hovered,
        ] {
            state.corner_radius = CornerRadius::same(4);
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
    RichText::new(text).size(20.).strong().color(colors().ink)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.5).color(colors().muted)
}
pub fn label(text: &str) -> RichText {
    RichText::new(text).size(14.).strong().color(colors().ink)
}

pub fn primary(text: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(text.into()).color(WHITE).size(15.))
        .fill(BRAND)
        .stroke(Stroke::NONE)
        .corner_radius(4)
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
        ui.label(RichText::new(glyph).size(48.).color(colors().blue));
        ui.label(RichText::new(text).size(16.).color(colors().muted));
    });
}

pub fn avatar(painter: &Painter, center: Pos2, name: &str, radius: f32) {
    let colors = [
        (Color32::from_rgb(223, 237, 254), BRAND),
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
            4,
            if selected {
                colors().selected
            } else {
                colors().line
            },
        );
    }
    if compact && selected {
        p.rect_filled(
            Rect::from_min_size(rect.left_top() + vec2(0., 5.), vec2(3., 29.)),
            2,
            colors().blue,
        );
    }
    let ink = if selected {
        colors().blue
    } else {
        colors().ink
    };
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
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, text)
    });
    response.on_hover_text(text).clicked()
}

pub(super) fn folder_icon(folder: &Folder) -> &'static str {
    match folder {
        Folder::Inbox => icon::TRAY,
        Folder::Drafts => icon::NOTE_PENCIL,
        Folder::Sent => icon::PAPER_PLANE_TILT,
        Folder::Archive => icon::ARCHIVE,
        Folder::Junk => icon::SHIELD_WARNING,
        Folder::Trash => icon::TRASH,
        Folder::Snoozed => icon::CLOCK,
        Folder::Custom(_) => icon::FOLDER,
    }
}

impl Outlook {
    pub(super) fn refresh_button(&mut self, ui: &mut Ui) {
        let calendar = self.screen == Screen::Calendar;
        let width = if calendar {
            34.
        } else if self.prefs.swedish {
            139.
        } else {
            124.
        };
        let size = vec2(width, 34.);
        if self.refreshing && self.busy.is_some() {
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, 4, colors().tint);
            Spinner::new().color(colors().blue).paint_at(
                ui,
                Rect::from_center_size(rect.left_center() + vec2(17., 0.), Vec2::splat(18.)),
            );
            if !calendar {
                ui.painter().text(
                    rect.left_center() + vec2(33., 0.),
                    Align2::LEFT_CENTER,
                    t("Refreshing…"),
                    FontId::proportional(14.),
                    colors().blue,
                );
            }
            response.widget_info(|| {
                WidgetInfo::labeled(WidgetType::ProgressIndicator, true, t("Refreshing"))
            });
            response.on_hover_text(t("Refreshing…"));
            return;
        }
        let remaining =
            std::time::Duration::from_millis(1400).saturating_sub(self.last_sync.elapsed());
        let (glyph, caption) = if self.refreshing && !remaining.is_zero() {
            ui.ctx().request_repaint_after(remaining);
            (icon::CHECK, t("Updated"))
        } else {
            (icon::ARROWS_CLOCKWISE, t("Refresh"))
        };
        let text = if calendar {
            RichText::new(glyph).size(20.)
        } else {
            RichText::new(format!("{glyph}  {caption}"))
        };
        let button = Button::new(text).frame(!calendar).min_size(size);
        if ui
            .add_enabled(self.busy.is_none(), button)
            .on_hover_text(t("Refresh (F5)"))
            .clicked()
        {
            self.refresh();
        }
    }

    fn header(&mut self, ctx: &Context) {
        TopBottomPanel::top("Outlook header")
            .frame(
                Frame::new()
                    .fill(BRAND)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(34.);
                    logo(ui, 30.);
                    ui.label(
                        RichText::new("Rusty Outlook")
                            .size(18.)
                            .strong()
                            .color(WHITE),
                    );
                    if let Some(super::Editor::Letter(form)) = &self.editor {
                        use crate::mail::ComposeKind;
                        ui.separator();
                        ui.label(
                            RichText::new(t(match form.kind {
                                ComposeKind::New => "New message",
                                ComposeKind::Reply(_) => "Reply",
                                ComposeKind::ReplyAll(_) => "Reply all",
                                ComposeKind::Forward(_) => "Forward",
                                ComposeKind::Draft(_) => "Edit draft",
                            }))
                            .size(16.)
                            .color(WHITE),
                        );
                    }
                    if self.screen == Screen::Mail && self.editor.is_none() {
                        ui.add_space(if ui.available_width() > 730. { 78. } else { 6. });
                        let width = (ui.available_width() - 136.).clamp(150., 480.);
                        Frame::new()
                            .fill(colors().paper)
                            .corner_radius(5)
                            .inner_margin(Margin::symmetric(10, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let idle = self.busy.is_none() && !self.outlook_window;
                                    let submit = ui
                                        .add_enabled(
                                            idle,
                                            Button::new(
                                                RichText::new(icon::MAGNIFYING_GLASS)
                                                    .size(19.)
                                                    .color(colors().blue),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(t("Search all folders (Enter)"))
                                        .clicked();
                                    ui.set_min_width(width);
                                    let field = ui.add_enabled(
                                        idle,
                                        TextEdit::singleline(&mut self.filter)
                                            .id(Id::new("mail-filter"))
                                            .desired_width(width - 92.)
                                            .hint_text(t("Search all folders (Enter)"))
                                            .frame(false),
                                    );
                                    if ui
                                        .add_enabled(
                                            idle,
                                            Button::new(
                                                RichText::new(icon::SLIDERS_HORIZONTAL).size(18.),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text(t("Advanced search"))
                                        .clicked()
                                    {
                                        self.advanced = Some(crate::search::Search {
                                            keywords: self.filter.clone(),
                                            ..Default::default()
                                        });
                                    }
                                    if field.changed()
                                        && self.filter.is_empty()
                                        && !self.messages.query.is_empty()
                                    {
                                        self.clear_search();
                                    } else if submit
                                        || (field.lost_focus()
                                            && idle
                                            && ui.input(|i| i.key_pressed(Key::Enter)))
                                    {
                                        self.search();
                                    }
                                    if (!self.filter.is_empty() || !self.messages.query.is_empty())
                                        && ui
                                            .add_enabled(idle, Button::new(icon::X).frame(false))
                                            .on_hover_text(t("Clear search"))
                                            .clicked()
                                    {
                                        self.clear_search();
                                    }
                                });
                            });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(RichText::new(icon::GEAR).color(WHITE).size(20.))
                                    .frame(false),
                            )
                            .on_hover_text(t("Settings"))
                            .clicked()
                        {
                            self.show_preferences = true;
                        }
                        if self.mcp.is_some()
                            && ui
                                .add(
                                    Button::new(RichText::new("MCP").color(WHITE).strong())
                                        .frame(false),
                                )
                                .on_hover_text(t("Local MCP access is on"))
                                .clicked()
                        {
                            self.show_preferences = true;
                        }
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(32.), Sense::click());
                        avatar(ui.painter(), rect.center(), &self.account, 16.);
                        if response.on_hover_text(t("Switch or add account")).clicked()
                            && self.busy.is_none()
                            && self.editor.is_none()
                            && !self.outlook_window
                        {
                            self.show_accounts = true;
                        }
                        if ui.available_width() > 140. {
                            let name = if self.demo {
                                t("Demo mailbox")
                            } else {
                                &self.account
                            };
                            ui.add(Label::new(RichText::new(name).color(WHITE)).truncate());
                        }
                    });
                });
            });
    }

    pub(super) fn sidebar(&mut self, ctx: &Context) {
        self.header(ctx);
        if matches!(self.editor, Some(super::Editor::Letter(_))) {
            return;
        }
        self.ribbon(ctx);
        let enabled = self.editor.is_none() && self.busy.is_none();
        let mail = self.screen == Screen::Mail;
        SidePanel::left("apps")
            .exact_width(52.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(colors().paper)
                    .inner_margin(Margin::symmetric(4, 8)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    if nav_button(ui, icon::ENVELOPE_SIMPLE, t("Mail"), mail, true) {
                        self.list(self.messages.folder.clone());
                    }
                    if nav_button(ui, icon::CALENDAR_BLANK, t("Calendar"), !mail, true) {
                        if mail {
                            self.screen = Screen::Calendar;
                            self.event_id = None;
                            if let Some(cached) =
                                self.calendar.weeks.get(&crate::calendar::monday(self.date))
                            {
                                self.events.clone_from(cached);
                            }
                        }
                        self.request(Request::Week(self.date));
                    }
                    if !self.outlook_window && nav_button(ui, icon::USERS, t("People"), false, true)
                    {
                        self.contacts = Some(Default::default());
                    }
                    if !self.demo && !self.outlook_window {
                        for (glyph, view) in [
                            (icon::LIST_CHECKS, View::Tasks),
                            (icon::FLOW_ARROW, View::Rules),
                        ] {
                            if nav_button(ui, glyph, t(view.title()), false, true) {
                                self.request(Request::Show(view));
                            }
                        }
                        if !self.settings.personal
                            && nav_button(ui, icon::MAILBOX, t("Open shared mailbox"), false, true)
                        {
                            self.shared = Some(String::new());
                        }
                    }
                });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        let caption = t(if self.demo { "Leave demo" } else { "Sign out" });
                        if nav_button(ui, icon::SIGN_OUT, caption, false, true) {
                            if self.outlook_window || (!self.demo && self.settings.remember) {
                                self.confirm = Some(super::Confirmation::SignOut);
                            } else {
                                self.request(Request::Disconnect);
                            }
                        }
                    });
                });
            });
        if self.screen == Screen::Calendar || self.editor.is_some() {
            return;
        }
        let compact = ctx.screen_rect().width() < 1020.;
        let space = if compact { 42. } else { 188. };
        SidePanel::left("folders")
            .exact_width(space + 20.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(colors().canvas)
                    .inner_margin(Margin::symmetric(10, 14)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let (glyph, caption) = (icon::PENCIL_SIMPLE, t("New mail"));
                    let text = if compact {
                        glyph.to_owned()
                    } else {
                        format!("{glyph}   {caption}")
                    };
                    if !self.prefs.ribbon
                        && ui
                            .add_sized([space, 36.], primary(text))
                            .on_hover_text(caption)
                            .clicked()
                    {
                        if self.outlook_window {
                            self.tell(
                                "Close the Outlook window and choose Refresh to compose a message.",
                            );
                        } else {
                            self.new_item();
                        }
                    }
                    if !self.demo
                        && nav_button(
                            ui,
                            icon::ARROW_SQUARE_OUT,
                            t("Open Outlook"),
                            false,
                            compact,
                        )
                    {
                        self.request(Request::ViewOutlook);
                    }
                    if !self.demo
                        && self.settings.remember
                        && nav_button(ui, icon::FLOPPY_DISK, t("Local drafts"), false, compact)
                    {
                        self.show_drafts();
                    }
                    ui.add_space(6.);
                    self.folder_list(ui, compact);
                });
            });
    }
}
