use super::{icon, style::*, Confirmation, Editor, Outlook};
use crate::calendar::{monday, month_weeks, Appointment, EventForm};
use crate::mail::addresses;
use crate::service::Request;
use crate::view::View;
use chrono::{Datelike, Duration, Local, Months, NaiveDate, Timelike};
use eframe::egui::*;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Day,
    Week,
    Month,
    Agenda,
}

#[derive(Default)]
pub(super) struct Calendar {
    pub mode: Option<Mode>,
    pub weeks: BTreeMap<NaiveDate, Vec<Appointment>>,
    pub loading: Option<NaiveDate>,
    failed: HashSet<NaiveDate>,
}

impl Calendar {
    pub fn preview(&mut self, date: NaiveDate, result: anyhow::Result<Vec<Appointment>>) {
        let week = monday(date);
        if self.loading == Some(week) {
            self.loading = None;
        }
        match result {
            Ok(items) => {
                self.failed.remove(&week);
                self.weeks.insert(week, items);
            }
            Err(_) => {
                self.failed.insert(week);
            }
        }
    }

    pub fn invalidate(&mut self) {
        self.weeks.clear();
        self.failed.clear();
    }
}

impl Outlook {
    pub(super) fn prefetch_week(&mut self, week: NaiveDate) {
        let passive = self.screen == super::Screen::Mail;
        if self.busy.is_some() || self.outlook_window || self.calendar.loading.is_some() {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let request = Request::PrefetchWeek {
            date: week,
            passive,
        };
        if worker.send(request).is_ok() && !passive {
            self.calendar.loading = Some(week);
        }
    }

    pub(super) fn agenda(&mut self, ctx: &Context) {
        let week = monday(self.date);
        let today = Local::now().date_naive();
        let mut go = None;
        CentralPanel::default()
            .frame(Frame::new().fill(colors().paper).inner_margin(18))
            .show(ctx, |ui| {
                let view = ui.id().with("calendar agenda");
                let mut mode = self
                    .calendar
                    .mode
                    .unwrap_or(if ui.available_width() >= 810. {
                        Mode::Week
                    } else {
                        Mode::Agenda
                    });
                ui.horizontal_wrapped(|ui| {
                    ui.label(title(t("Calendar")));
                    let idle = self.busy.is_none() && !self.outlook_window;
                    if ui
                        .add_enabled(
                            idle,
                            primary(format!("{}  {}", icon::CALENDAR_PLUS, t("New event"))),
                        )
                        .clicked()
                    {
                        self.new_item();
                    }
                    if !self.demo
                        && ui
                            .add_enabled(
                                idle,
                                Button::new(format!("{}  {}", icon::USERS, t("Shared calendars"))),
                            )
                            .clicked()
                    {
                        self.request(Request::Show(View::Calendars));
                    }
                    ui.add_enabled_ui(idle, |ui| {
                        let step = |forward: bool| {
                            let n = if forward { 1 } else { -1 };
                            match mode {
                                Mode::Day => self.date + Duration::days(n),
                                Mode::Month => {
                                    if forward {
                                        self.date + Months::new(1)
                                    } else {
                                        self.date - Months::new(1)
                                    }
                                }
                                _ => self.date + Duration::weeks(n),
                            }
                        };
                        if tool(ui, icon::CARET_LEFT, t("Previous")).clicked() {
                            go = Some(step(false));
                        }
                        if ui.button(t("Today")).clicked() {
                            go = Some(today);
                        }
                        if tool(ui, icon::CARET_RIGHT, t("Next")).clicked() {
                            go = Some(step(true));
                        }
                    });
                    self.refresh_button(ui);
                    ui.label(label(&date_label(self.date, "%B %Y")));
                    for (value, name) in [
                        (Mode::Day, "Day"),
                        (Mode::Week, "Week"),
                        (Mode::Month, "Month"),
                        (Mode::Agenda, "Agenda"),
                    ] {
                        if ui.selectable_value(&mut mode, value, t(name)).clicked() {
                            self.calendar.mode = Some(mode);
                        }
                    }
                });
                ui.add_space(10.);
                if mode == Mode::Month {
                    if let Some(date) = self.month_grid(ui) {
                        self.calendar.mode = Some(Mode::Day);
                        go = Some(date);
                    }
                    return;
                }
                if mode != Mode::Agenda {
                    ui.data_mut(|d| d.remove::<NaiveDate>(view));
                    let selected = ScrollArea::horizontal()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let single = mode == Mode::Day;
                            ui.set_width(ui.available_width().max(if single {
                                360.
                            } else {
                                800.
                            }));
                            self.week_grid(
                                ui,
                                if single { self.date } else { week },
                                if single { 1 } else { 7 },
                            )
                        })
                        .inner;
                    if selected {
                        self.calendar.mode = Some(Mode::Agenda);
                    }
                    return;
                }
                ui.columns(7, |days| {
                    for (offset, day) in days.iter_mut().enumerate() {
                        let date = week + Duration::days(offset as i64);
                        let active = date == self.date;
                        let count = self.events.iter().filter(|e| e.on_day(date)).count();
                        let text = format!("{}\n{}", date_label(date, "%a"), date.format("%-d"));
                        let fill = if active {
                            BRAND
                        } else if count > 0 {
                            colors().tint
                        } else {
                            colors().canvas
                        };
                        let stroke = if date == today {
                            Stroke::new(1.5_f32, colors().blue)
                        } else {
                            Stroke::NONE
                        };
                        let button = Button::new(RichText::new(text).size(15.).color(if active {
                            WHITE
                        } else {
                            colors().ink
                        }))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(8);
                        if self.busy.is_some() {
                            day.disable();
                        }
                        if day
                            .add_sized([day.available_width(), 62.], button)
                            .on_hover_text(format!("{count} {}", t("events")))
                            .clicked()
                        {
                            self.date = date;
                            day.data_mut(|d| d.remove::<NaiveDate>(view));
                            self.event_id = None;
                        }
                    }
                });
                ui.add_space(14.);
                ScrollArea::vertical()
                    .id_salt(("agenda", week))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for offset in 0..7 {
                            let day = week + Duration::days(offset);
                            ui.add_space(8.);
                            let heading = ui.label(
                                RichText::new(date_label(day, "%A, %e %B"))
                                    .size(18.)
                                    .strong()
                                    .color(if self.date == day {
                                        colors().blue
                                    } else {
                                        colors().ink
                                    }),
                            );
                            if self.date == day
                                && ui.data(|d| d.get_temp::<NaiveDate>(view)) != Some(day)
                            {
                                heading.scroll_to_me(Some(Align::TOP));
                                ui.data_mut(|d| d.insert_temp(view, day));
                            }
                            ui.separator();
                            self.day_events(ui, day);
                        }
                    });
            });
        if let Some(date) = go {
            if monday(date) == week && self.error.is_none() {
                self.date = date;
                self.event_id = None;
            } else {
                self.request(Request::Week(date));
            }
        }
    }

    fn month_grid(&mut self, ui: &mut Ui) -> Option<NaiveDate> {
        let weeks = month_weeks(self.date).collect::<Vec<_>>();
        let mut go = None;
        if let Some(date) = weeks
            .iter()
            .find(|w| !self.calendar.weeks.contains_key(w) && !self.calendar.failed.contains(w))
        {
            self.prefetch_week(*date);
        }
        let today = Local::now().date_naive();
        let pending = weeks.iter().any(|d| !self.calendar.weeks.contains_key(d));
        let height = ((ui.available_height() - 32. - if pending { 36. } else { 0. })
            / weeks.len() as f32)
            .max(78.);
        let width = ui.available_width() / 7.;
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
        for i in 0..7 {
            let day = weeks[0] + Duration::days(i);
            ui.painter().text(
                header.left_top() + vec2(i as f32 * width + 10., 2.),
                Align2::LEFT_TOP,
                date_label(day, "%a"),
                FontId::proportional(14.),
                colors().muted,
            );
        }
        if pending {
            ui.horizontal(|ui| {
                if self.calendar.loading.is_some() {
                    ui.spinner();
                    ui.label(muted(t("Loading the remaining weeks…")));
                } else if ui.button(t("Retry missing weeks")).clicked() {
                    self.calendar.failed.clear();
                }
            });
        }
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for week in weeks {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    let events = self.calendar.weeks.get(&week);
                    for i in 0..7 {
                        let date = week + Duration::days(i);
                        let rect = Rect::from_min_size(
                            row.min + vec2(i as f32 * width, 0.),
                            vec2(width, height),
                        );
                        let response = ui.interact(rect, ui.id().with(date), Sense::click());
                        if response.clicked() && self.busy.is_none() {
                            go = Some(date);
                        }
                        let p = ui.painter().with_clip_rect(rect);
                        let dim = date.month() != self.date.month();
                        p.rect_filled(
                            rect,
                            0,
                            if response.hovered() || date == self.date {
                                colors().tint
                            } else if dim {
                                colors().canvas
                            } else {
                                colors().paper
                            },
                        );
                        p.rect_stroke(
                            rect,
                            0,
                            Stroke::new(1_f32, colors().line),
                            StrokeKind::Inside,
                        );
                        let center = rect.min + vec2(17., 15.);
                        if date == today {
                            p.circle_filled(center, 12., BRAND);
                        }
                        p.text(
                            center,
                            Align2::CENTER_CENTER,
                            date.day().to_string(),
                            FontId::proportional(14.),
                            if date == today {
                                WHITE
                            } else if dim {
                                colors().muted
                            } else {
                                colors().ink
                            },
                        );
                        let Some(events) = events else {
                            p.text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                if self.calendar.failed.contains(&week) {
                                    "?"
                                } else {
                                    "…"
                                },
                                FontId::proportional(15.),
                                colors().muted,
                            );
                            continue;
                        };
                        let entries = events.iter().filter(|e| e.on_day(date)).collect::<Vec<_>>();
                        let limit = ((height - 28.) / 22.) as usize;
                        for (n, item) in entries.iter().take(limit).enumerate() {
                            let top = rect.min + vec2(4., 28. + 22. * n as f32);
                            let tag = Rect::from_min_size(top, vec2(width - 8., 20.));
                            let title = if n + 1 == limit && entries.len() > limit {
                                format!("+{} {}", entries.len() - n, t("more"))
                            } else if item.all_day || item.start.date_naive() != date {
                                item.title.clone()
                            } else {
                                format!("{}  {}", item.start.format("%H:%M"), item.title)
                            };
                            p.rect_filled(tag, 3, colors().selected);
                            p.with_clip_rect(tag).text(
                                tag.left_center() + vec2(5., 0.),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(13.),
                                colors().ink,
                            );
                        }
                        if !entries.is_empty() {
                            response.on_hover_text(
                                entries
                                    .iter()
                                    .map(|e| format!("{}   {}", e.hours(), e.title))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            );
                        }
                    }
                }
            });
        go
    }

    fn week_grid(&mut self, ui: &mut Ui, week: NaiveDate, count: usize) -> bool {
        const HOUR: f32 = 64.;
        const GUTTER: f32 = 64.;
        let now = Local::now();
        let col = (ui.available_width() - GUTTER) / count as f32;
        let days = (0..count)
            .map(|i| week + Duration::days(i as i64))
            .collect::<Vec<_>>();
        let all_day = |date| {
            self.events
                .iter()
                .filter(move |e| e.all_day && e.on_day(date))
        };
        let rows = days
            .iter()
            .map(|&date| all_day(date).count())
            .max()
            .unwrap_or(0)
            .clamp(1, 3);
        let mut open = None;
        let (header, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), 60. + rows as f32 * 25.),
            Sense::hover(),
        );
        let left = header.left() + GUTTER;
        ui.painter().text(
            header.left_top() + vec2(0., 68.),
            Align2::LEFT_CENTER,
            t("All day"),
            FontId::proportional(12.),
            colors().muted,
        );
        let mut headings = ui.new_child(UiBuilder::new().max_rect(header));
        for (i, &day) in days.iter().enumerate() {
            let x = left + i as f32 * col;
            let rect = Rect::from_min_size(pos2(x, header.top()), vec2(col, 52.));
            if headings
                .put(
                    rect,
                    Button::new(RichText::new(date_label(day, "%a  %-d")).size(16.).color(
                        if day == now.date_naive() {
                            colors().blue
                        } else {
                            colors().ink
                        },
                    ))
                    .stroke(Stroke::NONE)
                    .fill(if day == self.date {
                        colors().tint
                    } else {
                        colors().paper
                    }),
                )
                .on_hover_text(t("Open day in agenda"))
                .clicked()
            {
                open = Some((day, None));
            }
            for (row, event) in all_day(day).take(rows).enumerate() {
                let rect = Rect::from_min_size(
                    pos2(x + 2., rect.bottom() + 4. + row as f32 * 25.),
                    vec2(col - 4., 23.),
                );
                let remaining = all_day(day).count() - row;
                let caption = if row + 1 == rows && remaining > 1 {
                    format!("+{remaining} {}", t("more"))
                } else {
                    event.title.clone()
                };
                if headings
                    .put(
                        rect,
                        Button::new(caption)
                            .truncate()
                            .fill(colors().tint)
                            .stroke(Stroke::NONE),
                    )
                    .on_hover_text(&event.title)
                    .clicked()
                {
                    open = Some((day, Some(event.id.clone())));
                }
            }
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("week hours")
            .auto_shrink([false, false]);
        let id = ui.make_persistent_id(Id::new("week hours"));
        if scroll_area::State::load(ui.ctx(), id).is_none() {
            scroll = scroll.vertical_scroll_offset(8. * HOUR);
        }
        let mut moved = None;
        let mut create = None;
        scroll.show(ui, |ui| {
            let (grid, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), HOUR * 24.), Sense::hover());
            let area = Rect::from_min_max(pos2(left, grid.top()), grid.max);
            let empty = ui.interact(area, ui.id().with("calendar space"), Sense::click());
            let slot = |point: Pos2| {
                let col = ((point.x - left) / col).floor() as usize;
                let minute = (((point.y - grid.top()) / HOUR * 4.).round() as u32 * 15).min(1425);
                (days[col.min(days.len() - 1)], minute)
            };
            if empty.double_clicked() {
                if let Some(point) = empty.interact_pointer_pos() {
                    create = Some(slot(point));
                }
            }
            let p = ui.painter().clone();
            let line = Stroke::new(1.0_f32, colors().line);
            let minutes = |time: chrono::NaiveTime| time.num_seconds_from_midnight() as f32 / 60.;
            for hour in 0..24 {
                let y = grid.top() + hour as f32 * HOUR;
                p.hline(left..=grid.right(), y, line);
                p.text(
                    pos2(left - 9., y + 2.),
                    Align2::RIGHT_TOP,
                    format!("{hour:02}:00"),
                    FontId::proportional(12.),
                    colors().muted,
                );
            }
            for (i, &day) in days.iter().enumerate() {
                let x = left + i as f32 * col;
                p.vline(x, grid.y_range(), line);
                let mut blocks = Vec::new();
                for event in self.events.iter().filter(|e| !e.all_day && e.on_day(day)) {
                    let top = if event.start.date_naive() == day {
                        minutes(event.start.time())
                    } else {
                        0.
                    };
                    let bottom = if event.end.date_naive() == day {
                        minutes(event.end.time())
                    } else {
                        1440.
                    };
                    blocks.push((top, bottom.max(top + 24.).min(1440.), event));
                }
                // Place overlapping appointments side by side within each time cluster.
                let mut group = 0;
                while group < blocks.len() {
                    let mut end = group + 1;
                    let mut until = blocks[group].1;
                    while end < blocks.len() && blocks[end].0 < until {
                        until = until.max(blocks[end].1);
                        end += 1;
                    }
                    let width = col / (end - group) as f32;
                    for (n, &(top, bottom, event)) in blocks[group..end].iter().enumerate() {
                        let rect = Rect::from_min_size(
                            pos2(x + width * n as f32 + 2., grid.top() + top * HOUR / 60.),
                            vec2(
                                (width - 4.).max(1.),
                                ((bottom - top) * HOUR / 60. - 2.).max(1.),
                            ),
                        );
                        let response = ui.interact(
                            rect,
                            ui.id().with((day, &event.id)),
                            Sense::click_and_drag(),
                        );
                        if response.drag_started() {
                            if let Some(start) = ui.input(|i| i.pointer.press_origin()) {
                                ui.data_mut(|d| d.insert_temp(response.id, start.y - rect.top()));
                            }
                        }
                        if response.dragged() || response.drag_stopped() {
                            if let Some(point) = response
                                .interact_pointer_pos()
                                .filter(|p| area.contains(*p) && ui.clip_rect().contains(*p))
                            {
                                let grab = ui
                                    .data(|d| d.get_temp::<f32>(response.id))
                                    .unwrap_or_default();
                                let (day, min) = slot(point - vec2(0., grab));
                                let preview = Rect::from_min_size(
                                    pos2(
                                        left + (day - week).num_days() as f32 * col,
                                        grid.top() + min as f32 * HOUR / 60.,
                                    ),
                                    vec2(col, rect.height()),
                                );
                                let drag = ui
                                    .ctx()
                                    .layer_painter(LayerId::new(Order::Tooltip, response.id));
                                drag.rect_filled(preview, 4, BRAND.gamma_multiply(0.9));
                                drag.text(
                                    preview.min + vec2(4., 4.),
                                    Align2::LEFT_TOP,
                                    format!("{:02}:{:02}  {}", min / 60, min % 60, event.title),
                                    FontId::proportional(14.),
                                    WHITE,
                                );
                                if response.drag_stopped() {
                                    moved = Some(EventForm::moved(event, day, min));
                                }
                            }
                        }
                        let info = format!(
                            "{}   {}
{}",
                            event.hours(),
                            event.title,
                            event.location
                        );
                        response
                            .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &info));
                        p.rect_filled(
                            rect,
                            4,
                            if response.hovered() || response.has_focus() {
                                colors().selected
                            } else {
                                colors().tint
                            },
                        );
                        p.rect_filled(
                            Rect::from_min_size(rect.min, vec2(3., rect.height())),
                            2,
                            colors().blue,
                        );
                        let text = p.with_clip_rect(rect.shrink(2.));
                        let pos = rect.min + vec2(8., 4.);
                        text.text(
                            pos,
                            Align2::LEFT_TOP,
                            &event.title,
                            FontId::proportional(14.),
                            colors().ink,
                        );
                        text.text(
                            pos + vec2(0., 18.),
                            Align2::LEFT_TOP,
                            event.hours(),
                            FontId::proportional(12.),
                            colors().blue,
                        );
                        text.text(
                            pos + vec2(0., 34.),
                            Align2::LEFT_TOP,
                            &event.location,
                            FontId::proportional(12.),
                            colors().muted,
                        );
                        if response.on_hover_text(info).clicked() {
                            open = Some((day, Some(event.id.clone())));
                        }
                    }
                    group = end;
                }
                if day == now.date_naive() {
                    let y = grid.top() + minutes(now.time()) * HOUR / 60.;
                    p.hline(x..=x + col, y, Stroke::new(1.5_f32, colors().error));
                    p.circle_filled(pos2(x, y), 3., colors().error);
                }
            }
        });
        if self.busy.is_none() {
            if let Some(form) = moved {
                match form {
                    Ok(form) => self.editor = Some(Editor::Event(form)),
                    Err(error) => self.error = Some(error.to_string()),
                }
            } else if let Some((day, minute)) = create {
                let mut form = EventForm::new(day);
                form.start = format!("{:02}:{:02}", minute / 60, minute % 60);
                let end = (minute + 60) % 1440;
                form.end = format!("{:02}:{:02}", end / 60, end % 60);
                if end < minute {
                    form.end_date = (day + Duration::days(1)).to_string();
                }
                self.editor = Some(Editor::Event(form));
            }
        }
        if let Some((date, event)) = open.filter(|_| self.busy.is_none()) {
            self.date = date;
            self.event_id = event;
            return true;
        }
        false
    }

    fn day_events(&mut self, ui: &mut Ui, date: NaiveDate) {
        let mut count = 0;
        let mut next = None;
        for event in self.events.iter().filter(|event| event.on_day(date)) {
            count += 1;
            let selected = self.event_id.as_ref() == Some(&event.id);
            Frame::new()
                .fill(if selected {
                    colors().tint
                } else {
                    colors().canvas
                })
                .inner_margin(14)
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(colors().blue, event.hours());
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
                        if event.teams {
                            ui.label(t("Teams meeting"));
                        }
                        if event.repeat != crate::calendar::Repeat::Never {
                            ui.label(t(event.repeat.label()));
                            ui.label(muted(t("Changes apply to this series.")));
                        }
                        if let Some(organizer) = &event.organizer {
                            ui.label(muted(format!("{}   {}", t("Organizer"), organizer.name())));
                        }
                        if !event.attendees.is_empty() {
                            ui.label(muted(format!(
                                "{}   {}",
                                t("Attendees"),
                                addresses(&event.attendees)
                            )));
                        }
                        if !event.notes.is_empty() {
                            ui.add(Label::new(&event.notes).wrap().selectable(true));
                        }
                        if !self.demo {
                            ui.add_enabled_ui(self.busy.is_none(), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (name, action) in [
                                        ("Open / RSVP", crate::view::EventAction::Open),
                                        ("Edit", crate::view::EventAction::Edit),
                                        ("Remove", crate::view::EventAction::Remove),
                                    ] {
                                        if ui.button(t(name)).clicked() {
                                            next = Some(Request::Show(View::Appointment {
                                                date,
                                                id: event.id.clone(),
                                                action,
                                            }));
                                        }
                                    }
                                });
                            });
                        } else if event.personal {
                            ui.add_enabled_ui(self.busy.is_none(), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button(t("Edit")).clicked() {
                                        self.editor = Some(Editor::Event(EventForm::edit(event)));
                                    }
                                    if ui
                                        .button(RichText::new(t("Remove")).color(colors().error))
                                        .clicked()
                                    {
                                        self.confirm =
                                            Some(Confirmation::DeleteEvent(event.id.clone()));
                                    }
                                });
                            });
                        }
                    }
                });
        }
        if let Some(request) = next {
            self.request(request);
        }
        if count == 0 && self.busy.is_none() && self.error.is_none() {
            ui.label(muted(t("No events on this day")));
        }
    }
}
