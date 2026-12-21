use super::{
    icon, style::*, Change, Compose, Confirmation, Editor, Folder, MailView, Outlook, Request,
};
use crate::mail::{Message, Sort};
use crate::service::Snooze;
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

#[derive(Default)]
pub(super) struct Commands {
    pub selected: HashSet<String>,
    pub anchor: Option<String>,
    pub sort: Sort,
    pub reverse: bool,
    queue: VecDeque<(String, Change)>,
    pub batch: usize,
    pub step: Option<QuickStep>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct QuickStep {
    pub name: String,
    read: bool,
    flag: bool,
    destination: Option<Folder>,
}

impl QuickStep {
    pub fn defaults() -> Vec<Self> {
        vec![
            Self {
                name: "Read and archive".into(),
                read: true,
                destination: Some(Folder::Archive),
                ..Self::default()
            },
            Self {
                name: "Follow up".into(),
                read: true,
                flag: true,
                ..Self::default()
            },
        ]
    }
    fn changes(&self) -> Vec<Change> {
        let mut actions = vec![];
        if self.read {
            actions.push(Change::Read(true));
        }
        if self.flag {
            actions.push(Change::Flag(true));
        }
        if let Some(folder) = &self.destination {
            actions.push(Change::Move(folder.clone()));
        }
        actions
    }
}

impl Commands {
    pub fn reset_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    pub fn cancel(&mut self) {
        self.queue.clear();
        self.batch = 0;
    }

    pub fn check(&mut self, id: &str, checked: bool) {
        if checked {
            self.selected.insert(id.to_owned());
        } else {
            self.selected.remove(id);
        }
        self.anchor = Some(id.to_owned());
    }

    pub fn select_range(&mut self, items: &[String], id: &str) {
        let index = |id: &str| items.iter().position(|m| m == id);
        if let (Some(a), Some(b)) = (self.anchor.as_deref().and_then(index), index(id)) {
            self.selected
                .extend(items[a.min(b)..=a.max(b)].iter().cloned());
        } else {
            self.check(id, true);
        }
    }
}

impl Outlook {
    pub(super) fn ordered(&self) -> Vec<&Message> {
        let mut rows: Vec<_> = self
            .messages
            .items
            .iter()
            .filter(|m| self.shows_message(m))
            .collect();
        match self.commands.sort {
            Sort::Date if rows.iter().all(|m| m.received_date_time.is_some()) => {
                rows.sort_by_key(|m| std::cmp::Reverse(m.received_date_time))
            }
            Sort::Date => (),
            Sort::Sender => rows.sort_by_cached_key(|m| m.sender().to_lowercase()),
            Sort::Size if rows.iter().all(|m| m.size.is_some()) => {
                rows.sort_by_key(|m| std::cmp::Reverse(m.size))
            }
            Sort::Size => (),
        }
        if self.commands.reverse {
            rows.reverse();
        }
        rows.sort_by_key(|m| !m.pinned);
        rows
    }

    pub(super) fn select_all(&mut self) {
        self.commands.selected = self
            .messages
            .items
            .iter()
            .filter(|m| self.shows_message(m))
            .map(|m| m.id.clone())
            .collect();
    }

    fn targets(&self) -> Vec<String> {
        if self.commands.selected.is_empty() {
            return self.detail.iter().map(|d| d.id.clone()).collect();
        }
        self.messages
            .items
            .iter()
            .filter(|m| self.commands.selected.contains(&m.id) && self.shows_message(m))
            .map(|m| m.id.clone())
            .collect()
    }

    pub(super) fn run_changes(&mut self, ids: Vec<String>, changes: Vec<Change>) {
        if self.busy.is_some() || self.outlook_window || ids.is_empty() {
            return;
        }
        self.commands.queue = ids
            .into_iter()
            .flat_map(|id| {
                changes
                    .iter()
                    .cloned()
                    .map(move |change| (id.clone(), change))
            })
            .collect();
        self.commands.batch = self.commands.queue.len();
        self.next_change();
    }

    pub(super) fn next_change(&mut self) {
        if let Some((id, change)) = self.commands.queue.pop_front() {
            self.request(Request::Change(id, change));
        } else if self.commands.batch > 0 {
            self.commands.reset_selection();
            if self.commands.batch > 1 {
                self.tell(t("Selected messages updated."));
            }
            self.commands.batch = 0;
        }
    }

    fn change_selected(&mut self, change: Change) {
        let ids = self.targets();
        if matches!(change, Change::Report { .. })
            || (ids.len() > 1 && matches!(change, Change::Move(Folder::Trash)))
        {
            self.confirm = Some(Confirmation::Apply(ids, change));
        } else {
            self.run_changes(ids, vec![change]);
        }
    }

    pub(super) fn filter_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.spacing_mut().button_padding = vec2(5., 4.);
        let mut checked = !self.commands.selected.is_empty();
        if ui
            .checkbox(&mut checked, "")
            .on_hover_text(t("Select all visible messages"))
            .changed()
        {
            if checked {
                self.select_all();
            } else {
                self.commands.reset_selection();
            }
        }
        if checked {
            ui.label(format!(
                "{} {}",
                self.commands.selected.len(),
                t("selected")
            ));
        } else if self.messages.tab.is_some() {
            self.focus_tabs(ui);
        } else {
            ui.label(label(t("Messages")));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.menu_button(RichText::new(icon::SORT_ASCENDING).size(18.), |ui| {
                ui.label(muted(t("Sort by")));
                for (value, name) in [
                    (Sort::Date, "Date"),
                    (Sort::Sender, "Sender"),
                    (Sort::Size, "Size"),
                ] {
                    if ui
                        .selectable_label(self.commands.sort == value, t(name))
                        .clicked()
                    {
                        if !self.demo
                            && self.messages.query.is_empty()
                            && match value {
                                Sort::Size => self.messages.items.iter().any(|m| m.size.is_none()),
                                Sort::Date => self
                                    .messages
                                    .items
                                    .iter()
                                    .any(|m| m.received_date_time.is_none()),
                                Sort::Sender => false,
                            }
                        {
                            self.request(Request::Sort(value));
                        } else if value == Sort::Size
                            && self.messages.items.iter().any(|m| m.size.is_none())
                        {
                            self.tell(t("Outlook does not show sizes in these results."));
                        } else {
                            self.commands.sort = value;
                            self.commands.reverse = false;
                        }
                        ui.close_menu();
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.commands.reverse, t("Reverse order"));
            })
            .response
            .on_hover_text(t("Sort"));
            let active = self.mail_view != MailView::All;
            ui.menu_button(
                RichText::new(icon::FUNNEL).size(18.).color(if active {
                    colors().blue
                } else {
                    colors().ink
                }),
                |ui| {
                    for (value, name) in [
                        (MailView::All, "All"),
                        (MailView::Unread, "Unread"),
                        (MailView::Flagged, "Flagged"),
                        (MailView::Attachments, "Has attachments"),
                        (MailView::Pinned, "Pinned"),
                    ] {
                        if ui
                            .selectable_value(&mut self.mail_view, value, t(name))
                            .clicked()
                        {
                            self.commands.reset_selection();
                            ui.close_menu();
                        }
                    }
                },
            )
            .response
            .on_hover_text(t("Filter messages"));
        });
    }

    pub(super) fn ribbon(&mut self, ctx: &Context) {
        if (!self.prefs.ribbon && self.commands.selected.is_empty())
            || self.editor.is_some()
            || self.screen != super::Screen::Mail
        {
            return;
        }
        TopBottomPanel::top("mail commands")
            .frame(
                Frame::new()
                    .fill(colors().paper)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.busy.is_none() && !self.outlook_window, |ui| {
                    ScrollArea::horizontal()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().button_padding = vec2(7., 5.);
                                ui.spacing_mut().item_spacing.x = 4.;
                                if ui
                                    .add(primary(format!(
                                        "{}  {}",
                                        icon::PENCIL_SIMPLE,
                                        t("New mail")
                                    )))
                                    .clicked()
                                {
                                    self.new_item();
                                }
                                let targets = self.targets();
                                let first = targets
                                    .first()
                                    .and_then(|id| self.messages.items.iter().find(|m| m.id == *id))
                                    .cloned();
                                let some = first.is_some();
                                let unread = self
                                    .messages
                                    .items
                                    .iter()
                                    .any(|m| !m.is_read && targets.contains(&m.id));
                                let flagged = first.as_ref().is_some_and(|m| m.flagged());
                                let pinned = first.as_ref().is_some_and(|m| m.pinned);
                                ui.separator();
                                ui.add_enabled_ui(some, |ui| {
                                    ui.horizontal(|ui| {
                                        let search = !self.messages.query.is_empty();
                                        if (search || self.messages.folder != Folder::Trash)
                                            && command(ui, icon::TRASH, "Delete")
                                        {
                                            self.change_selected(Change::Move(Folder::Trash));
                                        }
                                        if (search || self.messages.folder != Folder::Archive)
                                            && command(ui, icon::ARCHIVE, "Archive")
                                        {
                                            self.change_selected(Change::Move(Folder::Archive));
                                        }
                                        ui.menu_button(
                                            format!(
                                                "{}  {}  {}",
                                                icon::FOLDER_OPEN,
                                                t("Move"),
                                                icon::CARET_DOWN
                                            ),
                                            |ui| {
                                                for folder in self.messages.folders() {
                                                    if matches!(
                                                        folder,
                                                        Folder::Snoozed
                                                            | Folder::Sent
                                                            | Folder::Drafts
                                                    ) || (self.messages.query.is_empty()
                                                        && folder == self.messages.folder)
                                                    {
                                                        continue;
                                                    }
                                                    if ui.button(folder.display()).clicked() {
                                                        self.change_selected(Change::Move(folder));
                                                        ui.close_menu();
                                                    }
                                                }
                                            },
                                        );
                                        ui.menu_button(
                                            format!("{}  {}", icon::SHIELD_WARNING, t("Report")),
                                            |ui| {
                                                for (name, phishing) in [
                                                    ("Report junk", false),
                                                    ("Report phishing", true),
                                                ] {
                                                    if ui.button(t(name)).clicked() {
                                                        self.change_selected(Change::Report {
                                                            phishing,
                                                        });
                                                        ui.close_menu();
                                                    }
                                                }
                                            },
                                        );
                                    })
                                });
                                ui.separator();
                                ui.add_enabled_ui(
                                    targets.len() == 1
                                        && !first.as_ref().is_some_and(|m| m.is_draft),
                                    |ui| {
                                        ui.horizontal(|ui| {
                                            for (glyph, name) in [
                                                (icon::ARROW_BEND_UP_LEFT, "Reply"),
                                                (icon::ARROW_U_UP_LEFT, "Reply all"),
                                                (icon::ARROW_BEND_UP_RIGHT, "Forward"),
                                            ] {
                                                if tool(ui, glyph, t(name)).clicked() {
                                                    if let Some(m) = &first {
                                                        let form = match name {
                                                            "Reply" => Compose::reply(m),
                                                            "Reply all" => {
                                                                Compose::reply_all(m, &self.account)
                                                            }
                                                            _ => Compose::forward(m),
                                                        };
                                                        self.editor = Some(Editor::Letter(form));
                                                    }
                                                }
                                            }
                                        })
                                    },
                                );
                                ui.separator();
                                ui.add_enabled_ui(some, |ui| {
                                    ui.horizontal(|ui| {
                                        if command(
                                            ui,
                                            if unread {
                                                icon::ENVELOPE_OPEN
                                            } else {
                                                icon::ENVELOPE
                                            },
                                            if unread { "Mark read" } else { "Mark unread" },
                                        ) {
                                            self.change_selected(Change::Read(unread));
                                        }
                                        if tool(
                                            ui,
                                            icon::FLAG,
                                            t(if flagged { "Remove flag" } else { "Flag" }),
                                        )
                                        .clicked()
                                        {
                                            self.change_selected(Change::Flag(!flagged));
                                        }
                                        if tool(
                                            ui,
                                            icon::PUSH_PIN,
                                            t(if pinned { "Unpin" } else { "Pin" }),
                                        )
                                        .clicked()
                                        {
                                            self.change_selected(Change::Pin(!pinned));
                                        }
                                        ui.menu_button(
                                            format!("{}  {}", icon::TAG, t("Categorize")),
                                            |ui| {
                                                let mut names: Vec<_> = [
                                                    "Red", "Orange", "Yellow", "Green", "Blue",
                                                    "Purple",
                                                ]
                                                .iter()
                                                .map(|s| t(&format!("{s} category")).to_owned())
                                                .collect();
                                                for m in &self.messages.items {
                                                    for name in &m.categories {
                                                        if !names.contains(name) {
                                                            names.push(name.clone());
                                                        }
                                                    }
                                                }
                                                for name in names {
                                                    let has = first.as_ref().is_some_and(|m| {
                                                        m.categories.contains(&name)
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.colored_label(
                                                            category_color(&name),
                                                            icon::TAG,
                                                        );
                                                        if ui.selectable_label(has, &name).clicked()
                                                        {
                                                            self.change_selected(Change::Category(
                                                                name, !has,
                                                            ));
                                                            ui.close_menu();
                                                        }
                                                    });
                                                }
                                            },
                                        );
                                        ui.menu_button(
                                            format!("{}  {}", icon::CLOCK, t("Snooze")),
                                            |ui| {
                                                for (caption, when) in [
                                                    ("Later today", Snooze::Later),
                                                    ("Tomorrow", Snooze::Tomorrow),
                                                    ("Next week", Snooze::NextWeek),
                                                ] {
                                                    if ui.button(t(caption)).clicked() {
                                                        self.change_selected(Change::Snooze(when));
                                                        ui.close_menu();
                                                    }
                                                }
                                            },
                                        );
                                    })
                                });
                                ui.separator();
                                if !self.demo && command(ui, icon::FLOW_ARROW, "Rules") {
                                    self.request(Request::Show(crate::view::View::Rules));
                                }
                                ui.menu_button(
                                    format!("{}  {}", icon::LIGHTNING, t("Quick Steps")),
                                    |ui| {
                                        for (index, step) in
                                            self.personal.steps.clone().into_iter().enumerate()
                                        {
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add_enabled(some, Button::new(t(&step.name)))
                                                    .clicked()
                                                {
                                                    self.run_changes(
                                                        targets.clone(),
                                                        step.changes(),
                                                    );
                                                    ui.close_menu();
                                                }
                                                if tool(ui, icon::X, t("Remove")).clicked() {
                                                    self.personal.steps.remove(index);
                                                    self.save_personal();
                                                    ui.close_menu();
                                                }
                                            });
                                        }
                                        if ui.button(t("Create Quick Step")).clicked() {
                                            self.commands.step = Some(QuickStep::default());
                                            ui.close_menu();
                                        }
                                    },
                                );
                            });
                        });
                });
            });
    }

    pub(super) fn quick_step(&mut self, ctx: &Context) {
        let Some(step) = &mut self.commands.step else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("step")).show(ctx, |ui| {
            ui.set_width(320.);
            ui.label(title(t("Create Quick Step")));
            input(ui, &mut step.name, t("Name"));
            ui.checkbox(&mut step.read, t("Mark read"));
            ui.checkbox(&mut step.flag, t("Flag"));
            ComboBox::from_label(t("Move"))
                .selected_text(step.destination.as_ref().map_or(t("None"), |f| f.display()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut step.destination, None, t("None"));
                    for folder in self.messages.folders().into_iter().filter(|f| {
                        matches!(f, Folder::Archive | Folder::Inbox | Folder::Custom(_))
                    }) {
                        ui.selectable_value(
                            &mut step.destination,
                            Some(folder.clone()),
                            folder.display(),
                        );
                    }
                });
            ui.horizontal(|ui| {
                cancel = ui.button(t("Cancel")).clicked();
                save = ui
                    .add_enabled(
                        !step.name.trim().is_empty() && !step.changes().is_empty(),
                        primary(t("Save")),
                    )
                    .clicked();
            });
        });
        if save {
            self.personal.steps.push(self.commands.step.take().unwrap());
            self.save_personal();
        } else if cancel || modal.should_close() {
            self.commands.step = None;
        }
    }
}

fn command(ui: &mut Ui, glyph: &str, name: &str) -> bool {
    ui.add(Button::new(format!("{glyph}  {}", t(name))).frame(false))
        .clicked()
}

pub(super) fn category_color(name: &str) -> Color32 {
    match name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "red" | "röd" => Color32::from_rgb(206, 66, 80),
        "orange" => Color32::from_rgb(205, 106, 42),
        "yellow" | "gul" => Color32::from_rgb(202, 160, 20),
        "green" | "grön" => Color32::from_rgb(18, 138, 84),
        "purple" | "lila" => Color32::from_rgb(134, 94, 186),
        _ => colors().blue,
    }
}
