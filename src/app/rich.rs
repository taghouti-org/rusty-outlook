use super::{icon, style::*, Compose};
use crate::mail::{runs, BOLD, ITALIC, UNDERLINE};
use eframe::egui::*;
use std::ops::Range;

// TextEdit indexes characters, so an emoji and a Swedish vowel each have one style.
impl TextBuffer for Compose {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        &self.text
    }

    fn insert_text(&mut self, text: &str, at: usize) -> usize {
        self.styles.resize(self.text.chars().count(), 0);
        let at = at.min(self.styles.len());
        let added = self.text.insert_text(text, at);
        self.styles
            .splice(at..at, std::iter::repeat_n(self.typing_style, added));
        added
    }

    fn delete_char_range(&mut self, range: Range<usize>) {
        self.text.delete_char_range(range.clone());
        let end = range.end.min(self.styles.len());
        self.styles.drain(range.start.min(end)..end);
    }

    fn replace_with(&mut self, text: &str) {
        let start = self
            .text
            .chars()
            .zip(text.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let old = self.text.chars().count();
        let new = text.chars().count();
        let suffix = self
            .text
            .chars()
            .rev()
            .zip(text.chars().rev())
            .take(old.min(new) - start)
            .take_while(|(a, b)| a == b)
            .count();
        self.delete_char_range(start..old - suffix);
        self.insert_text(text.char_range(start..new - suffix), start);
    }
}

fn toggle(form: &mut Compose, selection: Range<usize>, bit: u8) {
    if selection.is_empty() {
        form.typing_style = if bit == 0 { 0 } else { form.typing_style ^ bit };
    } else {
        let selected = &mut form.styles[selection];
        let remove = selected.iter().all(|s| s & bit != 0);
        for style in selected {
            if bit == 0 {
                *style = 0
            } else if remove {
                *style &= !bit
            } else {
                *style |= bit
            }
        }
    }
}

fn body_id() -> Id {
    Id::new("compose-body")
}

pub(super) fn toolbar(ui: &mut Ui, form: &mut Compose) {
    let id = body_id();
    form.styles.resize(form.text.chars().count(), 0);
    let range = TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range());
    let selected = range
        .map(|range| {
            let [a, b] = range.sorted();
            a.index.min(form.styles.len())..b.index.min(form.styles.len())
        })
        .unwrap_or(0..0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        for (glyph, name, key, bit) in [
            (icon::TEXT_BOLDER, "Bold", Key::B, BOLD),
            (icon::TEXT_ITALIC, "Italic", Key::I, ITALIC),
            (icon::TEXT_UNDERLINE, "Underline", Key::U, UNDERLINE),
            (icon::ERASER, "Clear formatting", Key::Backslash, 0),
        ] {
            let on = if selected.is_empty() {
                form.typing_style & bit != 0
            } else {
                form.styles[selected.clone()].iter().all(|s| s & bit != 0)
            };
            let hotkey = ui.memory(|m| m.has_focus(id))
                && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
            if ui
                .add_sized(
                    [32., 32.],
                    SelectableLabel::new(on, RichText::new(glyph).size(19.)),
                )
                .on_hover_text(t(name))
                .clicked()
                || hotkey
            {
                toggle(form, selected.clone(), bit);
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    });
}

pub(super) fn body(ui: &mut Ui, form: &mut Compose, hint: &str, focus: bool) {
    let id = body_id();
    let styles = form.styles.clone();
    let mut layout = |ui: &Ui, text: &str, width: f32| {
        let mut job = text::LayoutJob::default();
        for (part, bits) in runs(text, &styles) {
            let bold = bits & BOLD != 0;
            let color = if bold {
                ui.visuals().strong_text_color()
            } else {
                colors().ink
            };
            job.append(
                part,
                0.,
                TextFormat {
                    color,
                    font_id: FontId::proportional(if bold { 16. } else { 15. }),
                    extra_letter_spacing: if bold { 0.35 } else { 0. },
                    italics: bits & ITALIC != 0,
                    underline: if bits & UNDERLINE != 0 {
                        Stroke::new(1_f32, color)
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                },
            );
        }
        if text.is_empty() {
            job.append(
                "",
                0.,
                TextFormat {
                    font_id: FontId::proportional(15.),
                    ..Default::default()
                },
            )
        }
        job.wrap.max_width = width;
        ui.fonts(|f| f.layout_job(job))
    };
    let out = TextEdit::multiline(form)
        .id(id)
        .hint_text(RichText::new(t(hint)).color(colors().muted))
        .cursor_at_end(false)
        .desired_width(f32::INFINITY)
        .desired_rows(1)
        .frame(false)
        .margin(Margin::ZERO)
        .layouter(&mut layout)
        .show(ui);
    if focus
        || (ui.is_enabled()
            && ui.input(|i| i.pointer.primary_clicked())
            && ui.rect_contains_pointer(Rect::from_min_max(
                out.response.rect.left_bottom(),
                ui.clip_rect().max,
            )))
    {
        out.response.request_focus();
    }
    if out.response.changed() {
        ui.ctx().request_repaint();
    }
}

#[test]
fn edits_keep_formatting_on_the_selected_unicode_characters() {
    let mut form = Compose::default();
    form.insert_text("å🙂d", 0);
    toggle(&mut form, 1..3, BOLD);
    toggle(&mut form, 1..2, ITALIC);
    form.delete_char_range(0..1);
    toggle(&mut form, 0..0, UNDERLINE);
    form.insert_text("ö", 1);
    assert_eq!(
        runs(&form.text, &form.styles).collect::<Vec<_>>(),
        [("🙂", BOLD | ITALIC), ("ö", UNDERLINE), ("d", BOLD)]
    );
    form.replace_with("🙂d");
    assert_eq!(form.styles, [BOLD | ITALIC, BOLD]);
    toggle(&mut form, 0..2, BOLD);
    assert_eq!(form.styles, [ITALIC, 0]);
}
