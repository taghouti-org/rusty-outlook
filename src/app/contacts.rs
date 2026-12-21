use super::{icon, style::*, Compose, Editor, Outlook, Request};
use crate::mail::{valid_address, Recipient};
use crate::view::View;
use eframe::egui::*;

#[derive(Default)]
pub(super) struct AddressBook {
    filter: String,
    name: String,
    email: String,
    warning: bool,
}

fn matches(contact: &Recipient, query: &str) -> bool {
    contact.name().to_lowercase().contains(query) || contact.email().to_lowercase().contains(query)
}

fn token(field: &str, caret: usize) -> std::ops::Range<usize> {
    let start = field[..caret].rfind([',', ';']).map_or(0, |i| i + 1);
    let end = field[caret..]
        .find([',', ';'])
        .map_or(field.len(), |i| caret + i);
    start..end
}

fn complete(field: &mut String, range: std::ops::Range<usize>, email: &str) -> usize {
    let start = range.start;
    let prefix = if start == 0 { "" } else { " " };
    let suffix = if range.end == field.len() { ", " } else { "" };
    let replacement = format!("{prefix}{email}{suffix}");
    field.replace_range(range, &replacement);
    field[..start + replacement.len()].chars().count()
}

#[derive(Default)]
pub(super) struct Suggestions {
    pub local: Vec<Recipient>,
    search: Option<Search>,
}

struct Search {
    field: Id,
    query: String,
    due: Option<f64>,
    pending: Option<tokio::sync::oneshot::Receiver<Vec<Recipient>>>,
    rows: Vec<Recipient>,
    selected: usize,
    accept: bool,
}

impl Suggestions {
    pub fn dismiss(&mut self) -> bool {
        self.search.take().is_some()
    }

    // Consume picker keys before the single-line editor moves its caret or loses focus.
    pub fn update(&mut self, ctx: &Context, worker: Option<&crate::service::Worker>) {
        let Some(search) = &mut self.search else {
            return;
        };
        if !ctx.memory(|m| m.has_focus(search.field)) {
            self.dismiss();
            return;
        }
        let count = search.rows.len().min(5);
        if count > 0 {
            ctx.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    search.selected = (search.selected + 1) % count;
                }
                if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    search.selected = (search.selected + count - 1) % count;
                }
                search.accept = input.consume_key(Modifiers::NONE, Key::Enter)
                    || input.consume_key(Modifiers::NONE, Key::Tab);
            });
        }
        if let Some(due) = search.due {
            let delay = due - ctx.input(|i| i.time);
            if delay > 0. {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(delay));
            } else {
                search.due = None;
                if let Some(worker) = worker {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    if worker
                        .send(Request::Suggest(search.query.clone(), tx))
                        .is_ok()
                    {
                        search.pending = Some(rx);
                    }
                }
            }
        }
        if let Some(rx) = &mut search.pending {
            match rx.try_recv() {
                Ok(people) => {
                    search.pending = None;
                    for person in people {
                        if !search
                            .rows
                            .iter()
                            .any(|r| r.email().eq_ignore_ascii_case(person.email()))
                        {
                            search.rows.push(person);
                        }
                    }
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => search.pending = None,
                Err(_) => (),
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, field: &mut String, response: &Response, used: &str) {
        if !ui.is_enabled() || (!response.has_focus() && !response.lost_focus()) {
            return;
        }
        let mut state = TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
        let caret = state.cursor.char_range().map_or(field.len(), |r| {
            field.byte_index_from_char_index(r.primary.index)
        });
        let range = token(field, caret);
        let query = field[range.clone()].trim().to_lowercase();
        let current = self.search.as_ref().is_some_and(|s| s.field == response.id);
        if query.is_empty() || query.chars().count() > 128 {
            if current {
                self.dismiss();
            }
            return;
        }
        if response.has_focus()
            && (response.changed() || response.clicked() || response.gained_focus() || current)
            && !self
                .search
                .as_ref()
                .is_some_and(|s| s.field == response.id && s.query == query)
        {
            let mut rows: Vec<_> = self
                .local
                .iter()
                .filter(|c| matches(c, &query))
                .cloned()
                .collect();
            rows.sort_by_key(|p| {
                !(p.email().to_lowercase().starts_with(&query)
                    || p.name().to_lowercase().starts_with(&query))
            });
            let due = (query.chars().count() >= 2).then(|| ui.input(|i| i.time) + 0.22);
            if due.is_some() {
                ui.ctx().request_repaint();
            }
            self.search = Some(Search {
                field: response.id,
                query,
                due,
                pending: None,
                rows,
                selected: 0,
                accept: false,
            });
        }
        let Some(search) = self.search.as_mut().filter(|s| s.field == response.id) else {
            return;
        };
        search.rows.retain(|p| {
            !used
                .split([',', ';'])
                .any(|e| e.trim().eq_ignore_ascii_case(p.email()))
        });
        if search.rows.is_empty() && search.pending.is_none() {
            return;
        }
        search.selected = search.selected.min(search.rows.len().saturating_sub(1));
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    tab: !search.rows.is_empty(),
                    escape: true,
                    vertical_arrows: true,
                    horizontal_arrows: true,
                },
            )
        });
        let mut choice = search.accept.then_some(search.selected);
        let width = response.rect.width().clamp(280., 420.);
        let menu = Area::new(response.id.with("suggestions"))
            .order(Order::Foreground)
            .fixed_pos(pos2(response.rect.left(), ui.next_widget_position().y))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style())
                    .inner_margin(4)
                    .fill(colors().paper)
                    .show(ui, |ui| {
                        ui.set_width(width - 8.);
                        ui.spacing_mut().item_spacing.y = 0.;
                        if search.rows.is_empty() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(muted(t("Searching Outlook…")));
                            });
                        }
                        for (i, p) in search.rows.iter().take(5).enumerate() {
                            if suggestion_row(ui, p, i == search.selected).clicked() {
                                choice = Some(i);
                            }
                        }
                    });
            });
        if let Some(p) = choice.and_then(|i| search.rows.get(i)) {
            let cursor = complete(field, range, p.email());
            state
                .cursor
                .set_char_range(Some(text::CCursorRange::one(text::CCursor::new(cursor))));
            state.store(ui.ctx(), response.id);
            response.request_focus();
            self.dismiss();
        } else if menu.response.contains_pointer() && ui.input(|i| i.pointer.any_down()) {
            response.request_focus();
        } else if response.lost_focus() {
            self.dismiss();
        }
    }
}

fn suggestion_row(ui: &mut Ui, person: &Recipient, selected: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 49.), Sense::click());
    let p = ui.painter();
    if selected || r.hovered() {
        p.rect_filled(
            rect,
            4,
            if r.hovered() {
                colors().tint
            } else {
                colors().selected
            },
        );
    }
    avatar(p, rect.left_center() + vec2(25., 0.), person.name(), 16.);
    let named = !person.name().eq_ignore_ascii_case(person.email());
    let line = |text: &str, top: f32, size: f32, color: Color32| {
        let mut job =
            text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size), color);
        job.wrap = text::TextWrapping::truncate_at_width(rect.width() - 60.);
        p.galley(rect.min + vec2(50., top), p.layout_job(job), color);
    };
    if named {
        line(person.name(), 6., 14.5, colors().ink);
        line(person.email(), 25., 13., colors().muted);
    } else {
        line(person.email(), 15., 14., colors().ink);
    }
    r.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            true,
            selected,
            format!("{} {}", person.name(), person.email()),
        )
    });
    r.on_hover_text(person.email())
        .on_hover_cursor(CursorIcon::PointingHand)
}

impl Outlook {
    pub(super) fn correspondents(&self) -> Vec<Recipient> {
        let mut seen = std::collections::HashSet::new();
        let recent = self.messages.items.iter().flat_map(|m| {
            m.from
                .iter()
                .chain(&m.to_recipients)
                .chain(&m.cc_recipients)
        });
        self.personal
            .contacts
            .iter()
            .chain(recent)
            .filter(|c| {
                let address = c.email().to_lowercase();
                !address.eq_ignore_ascii_case(&self.account)
                    && valid_address(&address)
                    && seen.insert(address)
            })
            .cloned()
            .collect()
    }

    pub(super) fn address_book(&mut self, ctx: &Context) {
        if self.contacts.is_none() {
            return;
        }
        let people = self.correspondents();
        let book = self.contacts.as_mut().unwrap();
        let mut changed = false;
        let mut close = false;
        let mut next = None;
        let modal = Modal::new(Id::new("address book")).show(ctx, |ui| {
            ui.set_width(465.);
            ui.horizontal(|ui| {
                ui.label(title(t("People")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = tool(ui, icon::X, t("Close")).clicked();
                    if !self.demo && ui.button(t("Microsoft directory")).clicked() {
                        next = Some(Request::Show(View::People));
                    }
                });
            });
            input(ui, &mut book.filter, t("Find a contact"));
            let query = book.filter.trim().to_lowercase();
            ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 320.).clamp(110., 380.))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for contact in people.iter().filter(|p| matches(p, &query)) {
                        let saved = self
                            .personal
                            .contacts
                            .iter()
                            .position(|p| p.email().eq_ignore_ascii_case(contact.email()));
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.), Sense::hover());
                            avatar(ui.painter(), r.center(), contact.name(), 17.);
                            ui.vertical(|ui| {
                                ui.set_width(310.);
                                ui.add(Label::new(label(contact.name())).truncate());
                                ui.add(Label::new(muted(contact.email())).truncate())
                                    .on_hover_text(contact.email());
                            });
                            if tool(ui, icon::ENVELOPE, t("New mail")).clicked() {
                                self.editor = Some(Editor::Letter(Compose {
                                    to: contact.email().into(),
                                    ..Default::default()
                                }));
                                close = true;
                            }
                            if let Some(index) = saved {
                                if tool(ui, icon::STAR, t("Remove from saved contacts")).clicked() {
                                    self.personal.contacts.remove(index);
                                    changed = true;
                                }
                            } else if tool(ui, icon::PLUS, t("Save contact")).clicked() {
                                self.personal.contacts.push(contact.clone());
                                changed = true;
                            }
                        });
                    }
                });
            ui.separator();
            ui.label(label(t("Save a contact on this device")));
            input(ui, &mut book.name, t("Name"));
            input(ui, &mut book.email, t("Email address"));
            if book.warning {
                ui.colored_label(colors().error, t("Enter a valid email address."));
            }
            if ui.add(primary(t("Save contact"))).clicked() {
                let email = book.email.trim();
                book.warning = !valid_address(email);
                if !book.warning {
                    self.personal
                        .contacts
                        .retain(|p| !p.email().eq_ignore_ascii_case(email));
                    self.personal.contacts.insert(
                        0,
                        Recipient::new(Some(book.name.trim().to_owned()), email.to_owned()),
                    );
                    *book = AddressBook::default();
                    changed = true;
                }
            }
        });
        if changed {
            self.save_personal();
        }
        if close || next.is_some() || modal.should_close() {
            self.contacts = None;
        }
        if let Some(request) = next {
            self.request(request);
        }
    }
}

#[test]
fn directory_results_follow_the_current_fragment_and_skip_duplicates() {
    let ctx = Context::default();
    let mut app = Outlook::signed_out(Default::default());
    app.personal.contacts = vec![Recipient::new(None, "pat@example.org".into())];
    app.editor = Some(Editor::Letter(Compose {
        cc: "pat-copy@example.org".into(),
        ..Default::default()
    }));
    let _ = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    let type_text = |app: &mut Outlook, text: &str| {
        let input = RawInput {
            events: vec![Event::Text(text.into())],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.edit(ctx, false));
    };
    type_text(&mut app, "pa");
    let (old, pending) = tokio::sync::oneshot::channel();
    app.suggestions.search.as_mut().unwrap().pending = Some(pending);
    type_text(&mut app, "t");
    assert!(old.is_closed());
    let (reply, pending) = tokio::sync::oneshot::channel();
    app.suggestions.search.as_mut().unwrap().pending = Some(pending);
    reply
        .send(vec![
            Recipient::new(None, "PAT@example.org".into()),
            Recipient::new(None, "pat-copy@example.org".into()),
            Recipient::new(None, "pat-new@example.org".into()),
        ])
        .unwrap();
    let _ = ctx.run(Default::default(), |ctx| app.edit(ctx, false));
    let rows = &app.suggestions.search.as_ref().unwrap().rows;
    assert_eq!(
        crate::mail::addresses(rows),
        "pat@example.org, pat-new@example.org"
    );
}

#[test]
fn completion_preserves_prior_recipients_and_never_uses_bcc() {
    let mut field = "a@example.org; jo".to_owned();
    let active = token(&field, field.len());
    complete(&mut field, active, "jo@example.org");
    assert_eq!(field, "a@example.org; jo@example.org, ");
    let mut field = "a@example.org, åk; c@example.org".to_owned();
    let active = token(&field, field.find(';').unwrap());
    let cursor = complete(&mut field, active, "ake@example.org");
    assert_eq!(field, "a@example.org, ake@example.org; c@example.org");
    assert_eq!(field.chars().nth(cursor), Some(';'));
    let mut app = Outlook::signed_out(Default::default());
    let contact = Recipient::new(None, "jo@example.org".into());
    app.personal.contacts.push(contact.clone());
    app.messages.items.push(crate::mail::Message {
        from: Some(contact),
        bcc_recipients: vec![Recipient::new(None, "secret@example.org".into())],
        ..Default::default()
    });
    let items = app.correspondents();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].email(), "jo@example.org");
}
