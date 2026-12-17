use super::{icon, inbox::web_link, style::*, Confirmation, Editor, Outlook};
use crate::calendar::{monday, EventForm};
use crate::mail::addresses;
use crate::service::Request;
use chrono::{Duration, Local, NaiveDate};
use eframe::egui::*;

impl Outlook {
    pub(super) fn agenda(&mut self, ctx: &Context) {
        let week = monday(self.date);
        let today = Local::now().date_naive();
        let mut go = None;
        CentralPanel::default()
            .frame(Frame::new().fill(WHITE).inner_margin(20))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(title("Calendar"));
                    ui.add_space(6.);
                    ui.add_enabled_ui(self.busy.is_none(), |ui| {
                        if tool(ui, icon::CARET_LEFT, "Previous week").clicked() {
                            go = Some(self.date - Duration::weeks(1));
                        }
                        if ui.button("Today").clicked() {
                            go = Some(today);
                        }
                        if tool(ui, icon::CARET_RIGHT, "Next week").clicked() {
                            go = Some(self.date + Duration::weeks(1));
                        }
                        if tool(ui, icon::ARROWS_CLOCKWISE, "Refresh calendar").clicked() {
                            self.refresh();
                        }
                    });
                    ui.label(muted(self.date.format("%B %Y").to_string()));
                });
                ui.add_space(10.);
                ui.columns(7, |days| {
                    for (offset, day) in days.iter_mut().enumerate() {
                        let date = week + Duration::days(offset as i64);
                        let active = date == self.date;
                        let count = self.events.iter().filter(|e| e.on_day(date)).count();
                        let text = format!("{}\n{}", date.format("%a"), date.format("%-d"));
                        let fill = if active {
                            BLUE
                        } else if count > 0 {
                            TINT
                        } else {
                            CANVAS
                        };
                        let stroke = if date == today {
                            Stroke::new(1.5_f32, BLUE)
                        } else {
                            Stroke::NONE
                        };
                        let button = Button::new(RichText::new(text).size(15.).color(if active {
                            WHITE
                        } else {
                            INK
                        }))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(8);
                        if self.busy.is_some() {
                            day.disable();
                        }
                        if day
                            .add_sized([day.available_width(), 62.], button)
                            .on_hover_text(format!("{count} events"))
                            .clicked()
                        {
                            self.date = date;
                            self.event_id = None;
                        }
                    }
                });
                ui.add_space(14.);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(self.date.format("%A, %e %B").to_string())
                            .size(18.)
                            .strong()
                            .color(INK),
                    );
                    ui.label(muted("Local time"));
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt(self.date)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.day_events(ui, self.date);
                    });
            });
        if let Some(date) = go {
            if monday(date) == week {
                self.date = date;
                self.event_id = None;
            } else {
                self.request(Request::Week(date));
            }
        }
    }

    fn day_events(&mut self, ui: &mut Ui, date: NaiveDate) {
        let mut count = 0;
        for event in self.events.iter().filter(|event| event.on_day(date)) {
            count += 1;
            let selected = self.event_id.as_ref() == Some(&event.id);
            Frame::new()
                .fill(if selected { TINT } else { CANVAS })
                .inner_margin(14)
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(BLUE, event.hours());
                        if ui
                            .add(Button::new(label(&event.title)).frame(false))
                            .clicked()
                        {
                            self.event_id = if selected {
                                None
                            } else {
                                Some(event.id.clone())
                            };
                        }
                        if !event.location.is_empty() {
                            ui.label(muted(format!("{}  {}", icon::MAP_PIN, event.location)));
                        }
                    });
                    if selected {
                        if let Some(organizer) = &event.organizer {
                            ui.label(muted(format!("Organizer   {}", organizer.name())));
                        }
                        if !event.attendees.is_empty() {
                            ui.label(muted(format!(
                                "Attendees   {}",
                                addresses(&event.attendees)
                            )));
                        }
                        if !event.notes.is_empty() {
                            ui.add(Label::new(&event.notes).wrap().selectable(true));
                        }
                        ui.add_enabled_ui(self.busy.is_none(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if event.personal {
                                    if ui.button("Edit").clicked() {
                                        self.editor = Some(Editor::Event(EventForm::edit(event)));
                                    }
                                    if ui.button(RichText::new("Remove").color(ERROR)).clicked() {
                                        self.confirm =
                                            Some(Confirmation::DeleteEvent(event.id.clone()));
                                    }
                                }
                                web_link(ui, event.link.as_deref());
                            });
                        });
                    }
                });
        }
        if count == 0 && self.busy.is_none() {
            empty(ui, icon::CALENDAR_BLANK, "No events on this day");
        }
    }
}
