use super::{icon, style::*, Activity, Outlook, Request};
use crate::view::{Frame as ViewFrame, Input, Pointer, Update, View};
use eframe::egui::*;
use std::time::{Duration, Instant};

pub(super) struct Panel {
    pub view: View,
    pending: Option<ViewFrame>,
    texture: Option<TextureHandle>,
    events: Vec<Input>,
    pressed: u8,
    last_click: Option<(Instant, Pos2)>,
    last_frame: Option<Instant>,
    back: bool,
    pub done: bool,
}

impl Panel {
    pub fn new(view: View) -> Self {
        Self {
            view,
            pending: None,
            texture: None,
            events: vec![],
            pressed: 0,
            last_click: None,
            last_frame: None,
            back: false,
            done: false,
        }
    }

    pub fn receive(&mut self, frame: Option<ViewFrame>) {
        if frame.is_none() {
            self.texture = None;
            self.events.clear();
            self.pressed = 0;
        }
        self.pending = frame;
    }

    fn input(&mut self, input: &InputState, rect: Rect) {
        let pointer = |pos: Pos2, kind, modifiers| Input::Pointer {
            position: ((pos - rect.min) / rect.size()).into(),
            kind,
            modifiers,
        };
        for event in &input.events {
            match event {
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } => {
                    let Some(pos) = input.pointer.hover_pos().filter(|p| rect.contains(*p)) else {
                        continue;
                    };
                    let scale = match unit {
                        MouseWheelUnit::Point => 1.,
                        MouseWheelUnit::Line => 32.,
                        MouseWheelUnit::Page => rect.height(),
                    };
                    self.events.push(pointer(
                        pos,
                        Pointer::Scroll((-*delta * scale).into()),
                        *modifiers,
                    ));
                }
                _ if self.view.read_only() => (),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers,
                } => {
                    if *pressed && rect.contains(*pos) {
                        let double = self.last_click.is_some_and(|(when, prev)| {
                            when.elapsed() < Duration::from_millis(380) && prev.distance(*pos) < 5.
                        });
                        self.pressed = if double { 2 } else { 1 };
                        self.last_click = Some((Instant::now(), *pos));
                        self.events
                            .push(pointer(*pos, Pointer::Down(self.pressed), *modifiers));
                    } else if !pressed && self.pressed > 0 {
                        self.events
                            .push(pointer(*pos, Pointer::Up(self.pressed), *modifiers));
                        self.pressed = 0;
                    }
                }
                Event::PointerMoved(pos) if rect.contains(*pos) || self.pressed > 0 => {
                    if matches!(
                        self.events.last(),
                        Some(Input::Pointer {
                            kind: Pointer::Move(_),
                            ..
                        })
                    ) {
                        self.events.pop();
                    }
                    self.events.push(pointer(
                        *pos,
                        Pointer::Move(self.pressed > 0),
                        input.modifiers,
                    ));
                }
                Event::Text(text) | Event::Paste(text) => {
                    self.events.push(Input::Text(text.clone()))
                }
                Event::Copy => self.events.push(Input::Copy),
                Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } => self.events.push(Input::Key(*key, *modifiers)),
                _ => (),
            }
        }
    }

    fn draw(&mut self, ctx: &Context, paused: bool) -> [u32; 2] {
        TopBottomPanel::top("Outlook tool")
            .frame(Frame::new().fill(colors().paper).inner_margin(8))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(format!(
                            "{}  {}",
                            icon::ARROW_LEFT,
                            t("Back to Rusty Outlook")
                        ))
                        .clicked()
                    {
                        self.back = true;
                    }
                    if matches!(self.view, View::Prepared(_) | View::ReviewEvent(_))
                        && ui.add(primary(t("Done in Outlook"))).clicked()
                    {
                        self.done = true;
                        self.back = true;
                    }
                    ui.label(label(t(self.view.title())));
                    if let View::Shared(address) = &self.view {
                        ui.label(muted(address));
                    }
                    if !self.view.read_only() {
                        ui.label(muted(t("Save any changes in Outlook before returning.")));
                    }
                });
            });
        if let Some(frame) = self.pending.take() {
            if let Some(text) = frame.copied.filter(|t| !t.is_empty()) {
                ctx.copy_text(text);
            }
            if let Some(texture) = self.texture.as_mut() {
                texture.set(frame.pixels, TextureOptions::LINEAR);
            } else {
                self.texture =
                    Some(ctx.load_texture("Outlook", frame.pixels, TextureOptions::LINEAR));
            }
        }
        CentralPanel::default()
            .frame(Frame::new().fill(colors().canvas))
            .show(ctx, |ui| {
                let size = ui.available_size();
                if let Some(texture) = &self.texture {
                    let pixels = texture.size_vec2();
                    let scale = (size / pixels).min_elem();
                    let rect = Rect::from_center_size(ui.max_rect().center(), pixels * scale);
                    ui.put(rect, Image::new(texture).fit_to_exact_size(rect.size()));
                    if !paused && !self.back {
                        ctx.input(|i| self.input(i, rect));
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.spinner();
                    });
                }
                [size.x as u32, size.y as u32]
            })
            .inner
    }
}

impl Outlook {
    pub(super) fn live_view(&mut self, ctx: &Context) {
        let paused = self.error.is_some() || self.confirm.is_some();
        if self.busy != Some(Activity::Rendering) && (self.error.is_some() || self.busy.is_some()) {
            self.feedback(ctx);
        }
        if let Some(super::Editor::Event(form)) = &self.editor {
            TopBottomPanel::bottom("proposal").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(muted(t("Check before saving")));
                    ui.label(format!(
                        "{}    {} {} – {} {}",
                        form.title, form.date, form.start, form.end_date, form.end
                    ));
                    if form.teams {
                        ui.label(t("Teams meeting"));
                    }
                    if form.repeat != crate::calendar::Repeat::Never {
                        ui.label(t(form.repeat.label()));
                    }
                    if !form.attendees.is_empty() {
                        ui.label(&form.attendees);
                    }
                    if !form.location.is_empty() {
                        ui.label(&form.location);
                    }
                    if !form.notes.is_empty()
                        && form.original.is_none()
                        && ui.button(t("Copy notes")).clicked()
                    {
                        ctx.copy_text(form.notes.clone());
                    }
                });
            });
        }
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        let size = panel.draw(ctx, paused);
        if self.busy.is_some() {
            return;
        }
        if panel.back {
            self.request(Request::Back);
        } else if !paused {
            let period = if panel.texture.is_none() {
                120
            } else if panel.view.read_only() {
                1600
            } else {
                350
            };
            let wait = Duration::from_millis(period);
            if !panel.events.is_empty() || panel.last_frame.is_none_or(|t| t.elapsed() >= wait) {
                panel.last_frame = Some(Instant::now());
                let events = std::mem::take(&mut panel.events);
                self.request(Request::Render(Update { size, events }));
            } else if let Some(last) = panel.last_frame {
                ctx.request_repaint_after(wait.saturating_sub(last.elapsed()));
            }
        }
    }

    pub(super) fn shared_mailbox(&mut self, ctx: &Context) {
        let Some(address) = &mut self.shared else {
            return;
        };
        let mut open = false;
        let mut cancel = false;
        let response = Modal::new(Id::new("shared")).show(ctx, |ui| {
            ui.set_width(390.);
            ui.label(title(t("Open shared mailbox")));
            let field = input(ui, address, t("Mailbox email address"));
            ui.label(muted(t(
                "Use a mailbox your work or school account can access.",
            )));
            ui.horizontal(|ui| {
                open = ui.add(primary(t("Open"))).clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                cancel = ui.button(t("Cancel")).clicked();
            });
        });
        if open {
            let view = View::Shared(address.trim().to_owned());
            self.shared = None;
            self.request(Request::Show(view));
        } else if cancel || response.should_close() {
            self.shared = None;
        }
    }
}
