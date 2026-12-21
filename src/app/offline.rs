use super::{inbox::row, style::*, Outlook, Request};
use crate::offline::Snapshot;
use eframe::egui::*;

pub(super) struct Viewer {
    data: Snapshot,
    calendar: bool,
    selected: Option<usize>,
    filter: String,
}

impl Outlook {
    pub(super) fn work_offline(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let Some(path) = Snapshot::path(&self.settings).filter(|path| path.is_file()) else {
            self.error = Some(
                t("No offline copy found. Enable offline reading in Settings while signed in.")
                    .into(),
            );
            return;
        };
        match Snapshot::load(&path, &self.settings.name) {
            Ok(data) => {
                self.error = None;
                self.offline = Some(Viewer {
                    data,
                    calendar: false,
                    selected: None,
                    filter: String::new(),
                });
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(super) fn set_offline_copy(&mut self, enabled: bool) {
        self.request(Request::Offline(enabled.then(|| {
            let mut data = Snapshot::new(self.account.clone());
            data.list(&self.messages);
            if let Some(detail) = &self.detail {
                data.opened(detail);
            }
            for (week, events) in &self.calendar.weeks {
                data.week(*week, events);
            }
            Box::new(data)
        })));
    }
}

impl Viewer {
    pub(super) fn show(&mut self, ctx: &Context) -> bool {
        let mut close = false;
        TopBottomPanel::top("offline header")
            .frame(Frame::new().fill(BRAND).inner_margin(12))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    logo(ui, 28.);
                    ui.label(RichText::new(t("Offline")).color(WHITE).strong());
                    ui.add(Label::new(RichText::new(&self.data.account).color(WHITE)).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button(t("Back to sign-in")).clicked();
                    });
                });
            });
        TopBottomPanel::top("offline search").show(ctx, |ui| {
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.calendar, false, t("Mail"));
                ui.selectable_value(&mut self.calendar, true, t("Calendar"));
                if ui
                    .add(TextEdit::singleline(&mut self.filter).hint_text(t("Search offline")))
                    .changed()
                {
                    self.selected = None;
                }
                ui.label(muted(format!(
                    "{} {}",
                    t("Updated"),
                    self.data.updated.format("%Y-%m-%d %H:%M")
                )));
            });
            ui.add_space(5.);
        });
        let filter = self.filter.trim().to_lowercase();
        if self.calendar {
            CentralPanel::default().show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    let mut events = self
                        .data
                        .weeks
                        .iter()
                        .flat_map(|(_, items)| items)
                        .filter(|event| {
                            filter.is_empty()
                                || [&event.title, &event.notes, &event.location]
                                    .iter()
                                    .any(|text| text.to_lowercase().contains(&filter))
                        })
                        .collect::<Vec<_>>();
                    events.sort_by_key(|event| event.start);
                    events.dedup_by_key(|event| (&event.id, event.start));
                    if events.is_empty() {
                        ui.label(muted(t("No matching events saved.")));
                    }
                    for event in events {
                        ui.label(muted(format!(
                            "{} · {}",
                            event.start.format("%Y-%m-%d"),
                            t(&event.hours())
                        )));
                        ui.label(label(&event.title));
                        if !event.location.is_empty() {
                            ui.label(&event.location);
                        }
                        ui.separator();
                    }
                });
            });
        } else {
            SidePanel::left("offline list")
                .default_width(345.)
                .width_range(235. ..=430.)
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        let mut count = 0;
                        for (n, item) in self.data.mail.iter().enumerate() {
                            if !item.message.matches(&filter)
                                && !item
                                    .text
                                    .as_ref()
                                    .is_some_and(|s| s.to_lowercase().contains(&filter))
                            {
                                continue;
                            }
                            count += 1;
                            if row(
                                ui,
                                &item.message,
                                item.message.correspondent(&item.folder),
                                self.selected == Some(n),
                            )
                            .clicked()
                            {
                                self.selected = Some(n);
                            }
                        }
                        if count == 0 {
                            ui.label(muted(t("No matching mail saved.")));
                        }
                    });
                });
            CentralPanel::default().show(ctx, |ui| {
                let Some(item) = self.selected.and_then(|index| self.data.mail.get(index)) else {
                    empty(
                        ui,
                        super::icon::ENVELOPE_SIMPLE_OPEN,
                        t("Select a message to read"),
                    );
                    return;
                };
                ScrollArea::vertical()
                    .id_salt(&item.message.id)
                    .show(ui, |ui| {
                        ui.label(title(item.message.title()));
                        ui.label(label(item.message.sender()));
                        ui.label(muted(item.message.timestamp(true)));
                        ui.separator();
                        if let Some(text) = &item.text {
                            ui.label(text);
                        } else {
                            ui.label(muted(t(
                                "Preview only. Open this message online to save its text.",
                            )));
                            ui.label(item.message.body_preview.as_deref().unwrap_or_default());
                        }
                    });
            });
        }
        close
    }
}

#[test]
fn offline_mail_and_calendar_do_not_start_a_worker() {
    use crate::{app::tests::finish, Launch};
    let ctx = Context::default();
    let mut demo = Outlook::new(&ctx, Launch::Demo);
    finish(&mut demo);
    let mut data = Snapshot::new(demo.account.clone());
    data.list(&demo.messages);
    data.opened(demo.detail.as_ref().unwrap());
    demo.request(Request::Week(demo.date));
    finish(&mut demo);
    data.week(demo.date, &demo.events);
    let mut app = Outlook::signed_out(Default::default());
    app.offline = Some(Viewer {
        data,
        calendar: false,
        selected: Some(0),
        filter: String::new(),
    });
    for calendar in [false, true] {
        let viewer = app.offline.as_mut().unwrap();
        viewer.calendar = calendar;
        let output = ctx.run(Default::default(), |ctx| {
            assert!(!viewer.show(ctx));
        });
        assert!(!output.shapes.is_empty());
        assert!(app.worker.is_none());
    }
}
