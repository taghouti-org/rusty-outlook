use super::{icon, style::*, Confirmation, Editor, Outlook};
use crate::calendar::EventForm;
use crate::mail::{size_label, Compose, ComposeKind};
use crate::service::Request;
use eframe::egui::*;

fn line(ui: &mut Ui, caption: &str, text: &mut String, hint: &str, editable: bool) -> Response {
    ui.horizontal(|ui| {
        ui.add_sized([68., 34.], Label::new(label(caption)).halign(Align::Min));
        if editable {
            input(ui, text, hint)
        } else {
            ui.label(text.as_str())
        }
    })
    .inner
}

fn message_fields(ui: &mut Ui, form: &mut Compose, opening: bool) -> anyhow::Result<()> {
    let reply = matches!(form.kind, ComposeKind::Reply(_));
    let forward = matches!(form.kind, ComposeKind::Forward(_));
    let to = line(
        ui,
        "To",
        &mut form.to,
        "name@example.org, person@example.org",
        !reply,
    );
    if opening && !reply {
        to.request_focus();
    }
    line(ui, "Cc", &mut form.cc, "Copy recipients", true);
    line(ui, "Bcc", &mut form.bcc, "Blind copy recipients", true);
    line(
        ui,
        "Subject",
        &mut form.subject,
        "Subject",
        !reply && !forward,
    );
    if reply || forward {
        ui.label(muted(if reply {
            "Your reply will be added to the conversation."
        } else {
            "The original message and its attachments will be forwarded."
        }));
    }
    if matches!(form.kind, ComposeKind::Draft(_)) {
        ui.label(muted(
            "Saving updates this draft as plain text and keeps existing attachments.",
        ));
        for name in &form.retained_files {
            ui.label(muted(format!("{}  {name}", icon::PAPERCLIP)));
        }
    }
    if matches!(form.kind, ComposeKind::New) {
        let mut files = Vec::new();
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("{}  Attach files", icon::PAPERCLIP))
                .clicked()
            {
                files = rfd::FileDialog::new().pick_files().unwrap_or_default();
            }
            ui.label(muted("2.5 MB total"));
        });
        for path in files {
            form.attach(&path)?;
        }
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (index, file) in form.files.iter().enumerate() {
                let name = format!(
                    "{}  ·  {}   {}",
                    file.name,
                    size_label(file.data.len() as u64),
                    icon::X
                );
                if ui.button(name).on_hover_text("Remove attachment").clicked() {
                    remove = Some(index);
                }
            }
        });
        if let Some(index) = remove {
            form.files.remove(index);
        }
    }
    let hint = if forward {
        "Add a note"
    } else {
        "Write your message"
    };
    let body = ui.add(
        TextEdit::multiline(&mut form.text)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .desired_rows(13)
            .margin(Margin::same(14)),
    );
    if opening && reply {
        body.request_focus();
    }
    Ok(())
}

fn event_fields(ui: &mut Ui, form: &mut EventForm, opening: bool) {
    let title = line(ui, "Title", &mut form.title, "Event title", true);
    if opening {
        title.request_focus();
    }
    line(ui, "Location", &mut form.location, "Optional", true);
    ui.add_space(6.);
    ui.label(muted("Times use your computer’s local time zone."));
    for (caption, date, time) in [
        ("Starts", &mut form.date, &mut form.start),
        ("Ends", &mut form.end_date, &mut form.end),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized([68., 34.], Label::new(label(caption)).halign(Align::Min));
            ui.add(
                TextEdit::singleline(date)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(135.)
                    .margin(Margin::symmetric(10, 8)),
            );
            ui.add(
                TextEdit::singleline(time)
                    .hint_text("HH:MM")
                    .desired_width(80.)
                    .margin(Margin::symmetric(10, 8)),
            );
        });
    }
    if form.id.is_none() {
        ui.add_space(8.);
        ui.add(
            TextEdit::multiline(&mut form.notes)
                .hint_text("Add notes")
                .desired_width(f32::INFINITY)
                .desired_rows(8)
                .margin(Margin::same(12)),
        );
    }
}

impl Outlook {
    pub(super) fn edit(&mut self, ctx: &Context, opening: bool) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let mut submit = None;
        let mut discard = false;
        let save = self.busy.is_none()
            && self.confirm.is_none()
            && ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::S));
        CentralPanel::default()
            .frame(Frame::new().fill(WHITE).inner_margin(24))
            .show(ctx, |ui| {
                let heading = match editor {
                    Editor::Letter(form) => match form.kind {
                        ComposeKind::New => "New message",
                        ComposeKind::Reply(_) => "Reply",
                        ComposeKind::Forward(_) => "Forward",
                        ComposeKind::Draft(_) => "Edit draft",
                    },
                    Editor::Event(form) if form.id.is_some() => "Edit event",
                    Editor::Event(_) => "New personal event",
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(title(heading));
                    if self.demo {
                        ui.label(muted("Demo only"));
                    }
                });
                ui.separator();
                ui.add_enabled_ui(self.busy.is_none(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        match editor {
                            Editor::Letter(form) => {
                                let send = ui
                                    .add(primary(format!("{}  Send", icon::PAPER_PLANE_TILT)))
                                    .clicked();
                                let draft =
                                    matches!(form.kind, ComposeKind::New | ComposeKind::Draft(_))
                                        && (ui
                                            .button(format!("{}  Save draft", icon::FLOPPY_DISK))
                                            .clicked()
                                            || save);
                                if send || draft {
                                    match form.validate(send) {
                                        Ok(()) => {
                                            submit =
                                                Some(Request::Write(Box::new(form.clone()), send))
                                        }
                                        Err(error) => self.error = Some(error.to_string()),
                                    }
                                }
                            }
                            Editor::Event(form) => {
                                if ui.add(primary("Save event")).clicked() || save {
                                    match form.times() {
                                        Ok(_) => submit = Some(Request::SaveEvent(form.clone())),
                                        Err(error) => self.error = Some(error.to_string()),
                                    }
                                }
                            }
                        }
                        discard = ui.button("Discard").clicked();
                    });
                    ui.add_space(8.);
                    ScrollArea::vertical()
                        .id_salt("editor")
                        .show(ui, |ui| match editor {
                            Editor::Letter(form) => {
                                if let Err(error) = message_fields(ui, form, opening) {
                                    self.error = Some(error.to_string());
                                }
                            }
                            Editor::Event(form) => event_fields(ui, form, opening),
                        });
                });
            });
        if let Some(request) = submit {
            self.request(request);
        }
        if discard {
            self.confirm = Some(Confirmation::Discard);
        }
    }
}
