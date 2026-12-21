use super::{icon, style::*, Confirmation, Editor, Outlook};
use crate::calendar::{EventForm, Repeat};
use crate::mail::{size_label, Compose, ComposeKind};
use crate::service::Request;
use eframe::egui::*;

#[derive(Default)]
pub(super) struct Signature {
    pub detail: Option<crate::mail::Detail>,
    pub loading: bool,
}

impl Signature {
    fn empty(&self) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|d| d.content.is_empty() && d.text.is_empty())
    }

    pub fn preview(&mut self, ui: &mut Ui) {
        match &mut self.detail {
            Some(detail) if !detail.content.is_empty() => {
                super::inbox::formatted(ui, &mut detail.content);
            }
            Some(detail) if !detail.text.is_empty() => {
                ui.label(&detail.text);
            }
            None if self.loading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(muted(t("Loading signature…")));
                });
            }
            Some(_) => {
                ui.label(muted(t("No default signature for new mail in Outlook.")));
            }
            None => {
                ui.label(muted(t(
                    "Signature preview unavailable. Check it before sending.",
                )));
            }
        }
    }
}

fn line(ui: &mut Ui, caption: &str, text: &mut String, hint: &str, editable: bool) -> Response {
    ui.horizontal(|ui| {
        ui.add_sized([98., 34.], Label::new(label(t(caption))).halign(Align::Min));
        if editable {
            input(ui, text, hint)
        } else {
            ui.label(text.as_str())
        }
    })
    .inner
}

fn divider(ui: &mut Ui, focused: bool) {
    let stroke = if focused {
        Stroke::new(2_f32, colors().blue)
    } else {
        Stroke::new(1_f32, colors().line)
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
}

fn addresses(
    ui: &mut Ui,
    form: &mut Compose,
    opening: bool,
    contacts: &mut super::contacts::Suggestions,
) {
    let key = Id::new("compose-copies");
    let mut expanded = ui
        .data(|d| d.get_temp::<[bool; 2]>(key))
        .unwrap_or_default();
    if opening {
        expanded = [false; 2];
    }
    expanded[0] |= !form.cc.is_empty();
    expanded[1] |= !form.bcc.is_empty();
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(t(text).into(), FontId::proportional(14.), colors().ink)
            .size()
            .x
    };
    let labels = ["Cc", "Bcc"];
    let mut caption_width = measure("To").max(34.);
    let mut toggles_width = 0.;
    for (i, title) in labels.iter().enumerate() {
        if expanded[i] {
            caption_width = caption_width.max(measure(title) + 4.);
        } else {
            toggles_width +=
                measure(title) + 2. * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
        }
    }
    let used = format!("{},{},{}", form.to, form.cc, form.bcc);
    for (index, (name, value)) in [
        ("To", &mut form.to),
        ("Cc", &mut form.cc),
        ("Bcc", &mut form.bcc),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 && !expanded[index - 1] && value.is_empty() {
            continue;
        }
        let id = Id::new(("recipient", name));
        let editable =
            index != 0 || !matches!(form.kind, ComposeKind::Reply(_) | ComposeKind::ReplyAll(_));
        let response = ui
            .horizontal(|ui| {
                ui.set_height(38.);
                let caption = ui
                    .allocate_ui_with_layout(
                        vec2(caption_width, 30.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(caption_width);
                            ui.add(Label::new(label(t(name))).sense(Sense::click()))
                        },
                    )
                    .inner;
                let width = ui.available_width() - if index == 0 { toggles_width } else { 0. };
                let response = if editable {
                    ui.add(
                        TextEdit::singleline(value)
                            .id(id)
                            .frame(false)
                            .desired_width(width.max(80.))
                            .margin(Margin::symmetric(0, 6))
                            .hint_text(if index == 0 {
                                muted(t("Add recipients"))
                            } else {
                                muted("")
                            }),
                    )
                    .labelled_by(caption.id)
                } else {
                    ui.add_sized(
                        [width.max(80.), 30.],
                        Label::new(value.as_str()).truncate().halign(Align::Min),
                    )
                };
                if editable && ((opening && index == 0) || caption.clicked()) {
                    response.request_focus();
                }
                if index == 0 {
                    for (i, title) in labels.into_iter().enumerate() {
                        if !expanded[i]
                            && ui
                                .add(
                                    Button::new(RichText::new(t(title)).color(colors().blue))
                                        .frame(false),
                                )
                                .clicked()
                        {
                            expanded[i] = true;
                            ui.memory_mut(|m| m.request_focus(Id::new(("recipient", title))));
                        }
                    }
                }
                response
            })
            .inner;
        divider(ui, response.has_focus());
        if editable {
            contacts.show(ui, value, &response, &used);
        }
    }
    ui.data_mut(|d| d.insert_temp(key, expanded));
}

fn message_fields(
    ui: &mut Ui,
    form: &mut Compose,
    opening: bool,
    demo: bool,
    contacts: &mut super::contacts::Suggestions,
    signature: &mut Signature,
    attach: bool,
) -> anyhow::Result<()> {
    let reply = matches!(form.kind, ComposeKind::Reply(_) | ComposeKind::ReplyAll(_));
    let forward = matches!(form.kind, ComposeKind::Forward(_));
    ui.spacing_mut().item_spacing.y = 3.;
    if reply && !demo {
        ui.horizontal_wrapped(|ui| {
            ui.label(label(t("To")));
            ui.label(if form.to.is_empty() {
                t("Outlook selects the recipients when you review.")
            } else {
                &form.to
            });
            if !form.cc.is_empty() {
                ui.label(label(t("Cc")));
                ui.label(&form.cc);
            }
        });
        divider(ui, false);
    } else {
        addresses(ui, form, opening, contacts);
    }
    if reply || forward {
        ui.add_space(7.);
        ui.add(Label::new(title(&form.subject)).wrap());
        ui.label(muted(t(if reply {
            "Review the recipients selected by Outlook before sending."
        } else {
            "The original message and its attachments will be forwarded."
        })));
        ui.add_space(5.);
        divider(ui, false);
    } else {
        let subject = ui.add(
            TextEdit::singleline(&mut form.subject)
                .id(Id::new("compose-subject"))
                .frame(false)
                .font(FontId::proportional(17.))
                .hint_text(RichText::new(t("Add a subject")).color(colors().muted))
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(0, 11)),
        );
        divider(ui, subject.has_focus());
    }
    if !form.retained_files.is_empty() {
        ui.label(muted(t("Existing attachments are kept.")));
        for name in &form.retained_files {
            ui.label(muted(format!("{}  {name}", icon::PAPERCLIP)));
        }
    }
    if ui.is_enabled() {
        if attach {
            for path in rfd::FileDialog::new().pick_files().unwrap_or_default() {
                form.attach(&path)?;
            }
        }
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            ui.colored_label(colors().blue, t("Drop files here · 25 MB total"));
        }
        for file in ui.input(|i| i.raw.dropped_files.clone()) {
            if let Some(path) = file.path {
                form.attach(&path)?;
            }
        }
    }
    if !form.files.is_empty() || form.receipt {
        let mut remove = None;
        ui.add_space(5.);
        ui.horizontal_wrapped(|ui| {
            for (index, file) in form.files.iter().enumerate() {
                let name = format!(
                    "{}  {}  ·  {}   {}",
                    icon::PAPERCLIP,
                    file.name,
                    size_label(file.data.len() as u64),
                    icon::X
                );
                if ui
                    .add(Button::new(name).truncate())
                    .on_hover_text(t("Remove attachment"))
                    .clicked()
                {
                    remove = Some(index);
                }
            }
            if form.receipt {
                ui.checkbox(&mut form.receipt, t("Request read receipt"));
            }
        });
        if let Some(index) = remove {
            form.files.remove(index);
        }
    }
    ui.add_space(12.);
    let hint = if forward {
        "Add a note"
    } else {
        "Write your message"
    };
    super::rich::body(ui, form, hint, opening && reply);
    if matches!(form.kind, ComposeKind::New) && !demo && !form.omit_signature {
        ui.add_space(16.);
        if !signature.empty() {
            signature.preview(ui);
        }
    }
    Ok(())
}

fn event_fields(
    ui: &mut Ui,
    form: &mut EventForm,
    opening: bool,
    demo: bool,
    contacts: &mut super::contacts::Suggestions,
) {
    let editable = demo || form.original.is_none();
    let title = line(ui, t("Title"), &mut form.title, t("Event title"), editable);
    if opening {
        title.request_focus();
    }
    if editable {
        line(ui, t("Location"), &mut form.location, t("Optional"), true);
        let response = line(
            ui,
            t("Invite"),
            &mut form.attendees,
            t("Attendees, separated by commas"),
            true,
        );
        let used = form.attendees.clone();
        contacts.show(ui, &mut form.attendees, &response, &used);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut form.all_day, t("All day"));
            ui.checkbox(&mut form.teams, t("Teams meeting"));
            ComboBox::from_id_salt("repeat-event")
                .selected_text(t(form.repeat.label()))
                .show_ui(ui, |ui| {
                    for value in [
                        Repeat::Never,
                        Repeat::Daily,
                        Repeat::Weekly,
                        Repeat::Monthly,
                        Repeat::Yearly,
                    ] {
                        ui.selectable_value(&mut form.repeat, value, t(value.label()));
                    }
                });
        });
    } else {
        ui.label(muted(t("Review this move in Outlook before saving it.")));
    }
    ui.add_space(6.);
    ui.label(muted(t("Times use your computer’s local time zone.")));
    for (caption, date, time) in [
        ("Starts", &mut form.date, &mut form.start),
        ("Ends", &mut form.end_date, &mut form.end),
    ] {
        ui.horizontal(|ui| {
            ui.add_sized([98., 34.], Label::new(label(t(caption))).halign(Align::Min));
            ui.add(
                TextEdit::singleline(date)
                    .hint_text(t("YYYY-MM-DD"))
                    .desired_width(135.)
                    .margin(Margin::symmetric(10, 8)),
            );
            ui.add_enabled(
                !form.all_day,
                TextEdit::singleline(time)
                    .hint_text(t("HH:MM"))
                    .desired_width(80.)
                    .margin(Margin::symmetric(10, 8)),
            );
        });
    }
    if form.all_day {
        ui.label(muted(t(
            "For multiple days, Ends is the first day after the event.",
        )));
    }
    if editable {
        ui.add_space(8.);
        ui.add(
            TextEdit::multiline(&mut form.notes)
                .hint_text(t("Add notes"))
                .desired_width(f32::INFINITY)
                .desired_rows(8)
                .margin(Margin::same(12)),
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Send,
    Schedule,
    Save,
    SaveLocal,
    Attach,
    Discard,
    RefreshSignature,
    Settings,
}

fn signature_menu(
    ui: &mut Ui,
    form: &mut Compose,
    signature: &Signature,
    local: &str,
    demo: bool,
) -> Option<Action> {
    ui.set_min_width(210.);
    let mut action = None;
    let has_local = !local.trim().is_empty() && form.text.ends_with(local);
    if !demo {
        let suffix = form
            .text
            .strip_suffix(local)
            .and_then(|s| s.strip_suffix("\n\n"))
            .filter(|_| has_local && form.omit_signature);
        let caption = if suffix.is_some() {
            "Replace local signature with Outlook signature"
        } else {
            "Use Outlook signature"
        };
        if ui
            .selectable_label(!form.omit_signature, t(caption))
            .clicked()
        {
            if let Some(prefix) = suffix {
                form.text.truncate(prefix.len());
                form.styles.truncate(form.text.chars().count());
            }
            form.omit_signature = false;
            if matches!(form.kind, ComposeKind::New) && signature.detail.is_none() {
                action = Some(Action::RefreshSignature);
            }
            ui.close_menu();
        }
        if matches!(form.kind, ComposeKind::New) {
            if ui
                .add_enabled(!signature.loading, Button::new(t("Refresh from Outlook")))
                .clicked()
            {
                action = Some(Action::RefreshSignature);
                ui.close_menu();
            }
            if signature.empty() {
                ui.label(muted(t("No default signature for new mail in Outlook.")));
            }
        }
        if ui
            .add_enabled(
                !form.omit_signature,
                Button::new(t("Remove Outlook signature")),
            )
            .clicked()
        {
            form.omit_signature = true;
            ui.close_menu();
        }
        ui.separator();
    }
    if !local.trim().is_empty()
        && ui
            .add_enabled(!has_local, Button::new(t("Insert local signature")))
            .clicked()
    {
        form.typing_style = 0;
        form.insert_text(&format!("\n\n{local}"), form.text.chars().count());
        form.omit_signature = true;
        ui.close_menu();
    }
    if ui.button(t("Signature settings")).clicked() {
        action = Some(Action::Settings);
        ui.close_menu();
    }
    action
}

fn letter_toolbar(
    ui: &mut Ui,
    form: &mut Compose,
    demo: bool,
    recovery: Option<&super::drafts::Recovery>,
    signature: &Signature,
    local_signature: &str,
) -> Option<Action> {
    let mut action = None;
    let narrow = ui.available_width() < 850.;
    let caption = |glyph: &str, name: &str| {
        if narrow {
            RichText::new(glyph).size(20.)
        } else {
            RichText::new(format!("{glyph}  {}", t(name))).size(15.)
        }
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        ui.spacing_mut().button_padding = vec2(8., 6.);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        let send = t(if demo { "Send" } else { "Review and send" });
        if ui
            .add(primary(format!("{}  {send}", icon::PAPER_PLANE_TILT)))
            .clicked()
        {
            action = Some(Action::Send);
        }
        if matches!(form.kind, ComposeKind::New | ComposeKind::Draft(_))
            && tool(ui, icon::FLOPPY_DISK, t("Save draft")).clicked()
        {
            action = Some(Action::Save);
        }
        if !demo && tool(ui, icon::CLOCK, t("Schedule send")).clicked() {
            action = Some(Action::Schedule);
        }
        ui.separator();
        if ui
            .add(Button::new(caption(icon::PAPERCLIP, "Attach files")).frame(false))
            .on_hover_text(format!(
                "{}\n{}",
                t("Attach files"),
                t("Drop files here · 25 MB total")
            ))
            .clicked()
        {
            action = Some(Action::Attach);
        }
        ui.menu_button(caption(icon::SIGNATURE, "Signature"), |ui| {
            action = signature_menu(ui, form, signature, local_signature, demo).or(action);
        })
        .response
        .on_hover_text(t("Signature"));
        ui.separator();
        super::rich::toolbar(ui, form);
        if !demo {
            ui.menu_button(RichText::new(icon::DOTS_THREE).size(22.), |ui| {
                ui.checkbox(&mut form.receipt, t("Request read receipt"));
                if recovery.is_some() && ui.button(t("Save locally")).clicked() {
                    action = Some(Action::SaveLocal);
                    ui.close_menu();
                }
            })
            .response
            .on_hover_text(t("More options"));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if tool(ui, icon::TRASH, t("Discard")).clicked() {
                action = Some(Action::Discard);
            }
            if let Some(recovery) = recovery.filter(|_| ui.available_width() > 255.) {
                ui.label(muted(t(if recovery.saved() && recovery.matches(form) {
                    "Draft saved on this device"
                } else {
                    "Autosave on this device"
                })));
            }
            if demo && ui.available_width() > 100. {
                ui.label(muted(t("Demo only")));
            }
        });
    });
    divider(ui, false);
    action
}

impl Outlook {
    pub(super) fn receive_signature(&mut self, value: Option<crate::mail::Detail>) {
        if let Some(detail) = value {
            self.signature.detail = Some(detail);
        } else if self.signature.loading && self.signature.detail.is_some() {
            self.tell("Could not refresh the signature. Showing the saved copy.");
        }
        self.signature.loading = false;
    }

    pub(super) fn load_signature(&mut self) {
        if !self.demo
            && !self.outlook_window
            && !self.signature.loading
            && self
                .worker
                .as_ref()
                .is_some_and(|w| w.send(Request::Signature).is_ok())
        {
            self.signature.loading = true;
        }
    }

    pub(super) fn edit(&mut self, ctx: &Context, opening: bool) {
        if opening {
            self.suggestions = Default::default();
            self.suggestions.local = self.correspondents();
            // Reused field IDs must not carry undo history into another message or event.
            ctx.data_mut(|data| data.remove_by_type::<text_edit::TextEditState>());
            if let Some(Editor::Letter(form)) = &mut self.editor {
                if matches!(form.kind, ComposeKind::New)
                    && !form.omit_signature
                    && !self.recovery.saved()
                    && self.personal.auto_signature
                    && form.text.is_empty()
                    && !self.personal.signature.trim().is_empty()
                {
                    form.text = format!("\n\n{}", self.personal.signature);
                    form.omit_signature = true;
                }
            }
        }
        let local = !self.demo && self.settings.remember;
        let Some(editor) = &mut self.editor else {
            return;
        };
        let enabled = self.busy.is_none() && self.confirm.is_none() && !self.show_preferences;
        if enabled {
            let worker = self
                .worker
                .as_ref()
                .filter(|_| !self.demo && !self.outlook_window);
            self.suggestions.update(ctx, worker);
        } else {
            self.suggestions.dismiss();
        }
        let mut action = None;
        if enabled && ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::S)) {
            action = match editor {
                Editor::Letter(form)
                    if !matches!(form.kind, ComposeKind::New | ComposeKind::Draft(_)) =>
                {
                    local.then_some(Action::SaveLocal)
                }
                _ => Some(Action::Save),
            };
        }
        let margin = if matches!(editor, Editor::Letter(_)) {
            Margin::symmetric(20, 12)
        } else {
            Margin::same(24)
        };
        CentralPanel::default()
            .frame(Frame::new().fill(colors().paper).inner_margin(margin))
            .show(ctx, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    match editor {
                        Editor::Letter(form) => {
                            action = letter_toolbar(
                                ui,
                                form,
                                self.demo,
                                local.then_some(&self.recovery),
                                &self.signature,
                                &self.personal.signature,
                            )
                            .or(action);
                        }
                        Editor::Event(form) => {
                            ui.horizontal(|ui| {
                                ui.label(title(t(if form.original.is_some() {
                                    "Edit event"
                                } else {
                                    "New event"
                                })));
                                if self.demo {
                                    ui.label(muted(t("Demo only")));
                                }
                            });
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(primary(t(if self.demo {
                                        "Save event"
                                    } else {
                                        "Review in Outlook"
                                    })))
                                    .clicked()
                                {
                                    action = Some(Action::Save);
                                }
                                if !self.demo && form.original.is_none() {
                                    form.scheduling =
                                        ui.button(t("Scheduling Assistant")).clicked();
                                    if form.scheduling {
                                        action = Some(Action::Save);
                                    }
                                }
                                if ui.button(t("Discard")).clicked() {
                                    action = Some(Action::Discard);
                                }
                            });
                        }
                    }
                    ScrollArea::vertical()
                        .id_salt("editor")
                        .auto_shrink([false, false])
                        .show(ui, |ui| match editor {
                            Editor::Letter(form) => {
                                if let Err(error) = message_fields(
                                    ui,
                                    form,
                                    opening,
                                    self.demo,
                                    &mut self.suggestions,
                                    &mut self.signature,
                                    action == Some(Action::Attach),
                                ) {
                                    action = None;
                                    self.error = Some(error.to_string());
                                }
                            }
                            Editor::Event(form) => {
                                event_fields(ui, form, opening, self.demo, &mut self.suggestions)
                            }
                        });
                });
            });
        match action {
            Some(Action::RefreshSignature) => self.load_signature(),
            Some(Action::Settings) => self.show_preferences = true,
            Some(Action::Discard) => self.confirm = Some(Confirmation::Discard),
            Some(Action::SaveLocal) => self.autosave(ctx, true),
            Some(Action::Send | Action::Schedule | Action::Save) => {
                // TextEdit processes this frame's keystrokes after the toolbar.
                let send = action == Some(Action::Send);
                let schedule = action == Some(Action::Schedule);
                let request = match editor {
                    Editor::Letter(form) => (if !self.demo && (send || schedule) {
                        form.validate_live()
                    } else {
                        form.validate(send)
                    })
                    .map(|()| {
                        if schedule {
                            Request::Schedule(Box::new(form.clone()))
                        } else {
                            Request::Write(Box::new(form.clone()), send)
                        }
                    }),
                    Editor::Event(form) => form.times().map(|_| Request::SaveEvent(form.clone())),
                };
                match request {
                    Ok(request) => self.request(request),
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            None | Some(Action::Attach) if local => self.autosave(ctx, false),
            _ => (),
        }
    }
}
