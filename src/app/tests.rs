use super::*;
use chrono::Duration as Days;

pub(super) fn finish(app: &mut Outlook) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while app.busy.is_some() {
        assert!(Instant::now() < deadline, "mailbox worker timed out");
        std::thread::sleep(Duration::from_millis(5));
        app.poll();
    }
    assert!(app.error.is_none(), "unexpected error: {:?}", app.error);
}

fn editor_frame(app: &mut Outlook, ctx: &egui::Context, opening: bool, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.edit(ctx, opening));
}

fn command(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }
}

fn visible(output: &egui::FullOutput, text: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(text)))
}

#[test]
fn outlook_sign_in_does_not_need_a_registration() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::SmokeTest);
    let output = ctx.run(Default::default(), |ctx| app.welcome(ctx));
    let text = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Work or school") && text.contains("Sign in with Microsoft"));
    assert!(!text.contains("client") && !text.contains("Tenant"));
}

#[test]
fn signing_out_after_a_lost_connection_still_offers_an_account_choice() {
    let mut app = Outlook::signed_out(Settings::default());
    app.screen = Screen::Mail;
    app.request(Request::Disconnect);
    assert!(app.screen == Screen::Welcome);
    assert!(app.settings.choose_account);
}

#[test]
fn undo_in_a_new_message_cannot_restore_an_old_recipient() {
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Settings::default());
    app.editor = Some(Editor::Letter(Compose {
        to: "previous@example.org".into(),
        ..Default::default()
    }));
    editor_frame(&mut app, &ctx, true, vec![]);
    editor_frame(&mut app, &ctx, false, vec![]);
    app.editor = Some(Editor::Letter(Compose::default()));
    editor_frame(&mut app, &ctx, true, vec![]);
    editor_frame(&mut app, &ctx, false, vec![command(egui::Key::Z)]);
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!("expected an open message");
    };
    assert!(form.to.is_empty(), "undo restored {}", form.to);
}

#[test]
fn save_includes_edits_from_the_same_frame() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.editor = Some(Editor::Letter(Compose {
        subject: "Draft".into(),
        ..Default::default()
    }));
    editor_frame(&mut app, &ctx, true, vec![]);
    editor_frame(
        &mut app,
        &ctx,
        false,
        vec![
            egui::Event::Text("new@example.org".into()),
            command(egui::Key::S),
        ],
    );
    finish(&mut app);
    app.list(Folder::Drafts);
    finish(&mut app);
    assert_eq!(
        crate::mail::addresses(&app.messages.items[0].to_recipients),
        "new@example.org"
    );
}

fn click(
    ctx: &egui::Context,
    label: &str,
    mut draw: impl FnMut(&egui::Context),
) -> egui::FullOutput {
    let _ = ctx.run(Default::default(), &mut draw);
    let mut output = ctx.run(Default::default(), &mut draw);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains(label) => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing button {label}"));
    for pressed in [true, false] {
        let input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        output = ctx.run(input, &mut draw);
    }
    output
}

#[test]
fn copied_recipients_expand_on_demand_and_never_hide_saved_addresses() {
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Settings::default());
    app.editor = Some(Editor::Letter(Compose::default()));
    editor_frame(&mut app, &ctx, true, vec![]);
    let key = |name| egui::Id::new(("recipient", name));
    assert!(ctx.memory(|m| m.has_focus(key("To"))));
    click(&ctx, "Bcc", |ctx| app.edit(ctx, false));
    editor_frame(
        &mut app,
        &ctx,
        false,
        vec![egui::Event::Text("copy@example.org".into())],
    );
    let Some(Editor::Letter(form)) = &mut app.editor else {
        panic!()
    };
    assert_eq!(form.bcc, "copy@example.org");
    form.cc = "review@example.org".into();
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(visible(&output, "copy@example.org"));
    assert!(visible(&output, "review@example.org"));
    app.editor = Some(Editor::Letter(Compose::default()));
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(!visible(&output, "@example.org"));
    assert!(ctx.memory(|m| m.has_focus(key("To"))));
}

#[test]
fn keyboard_and_mouse_complete_only_the_active_recipient() {
    use crate::mail::Recipient;
    use egui::{Event, Key, Modifiers};
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Default::default());
    app.screen = Screen::Mail;
    app.personal.contacts = vec![
        Recipient::new(Some("Jo Green".into()), "green@example.org".into()),
        Recipient::new(Some("Jo White".into()), "white@example.org".into()),
    ];
    app.editor = Some(Editor::Letter(Compose::default()));
    editor_frame(&mut app, &ctx, true, vec![]);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    editor_frame(
        &mut app,
        &ctx,
        false,
        vec![Event::Text("first@example.org; jo".into())],
    );
    editor_frame(&mut app, &ctx, false, vec![key(Key::ArrowDown)]);
    editor_frame(&mut app, &ctx, false, vec![key(Key::Enter)]);
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    assert_eq!(form.to, "first@example.org; white@example.org, ");
    click(&ctx, "Cc", |ctx| app.edit(ctx, false));
    editor_frame(&mut app, &ctx, false, vec![Event::Text("jo".into())]);
    let output = click(&ctx, "green@example.org", |ctx| app.edit(ctx, false));
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    assert_eq!(form.cc, "green@example.org, ");
    assert!(!visible(&output, "Jo White"));
    app.personal.contacts.push(Recipient::new(
        Some("Anne".into()),
        "anne@example.org".into(),
    ));
    app.editor = Some(Editor::Letter(Compose::default()));
    editor_frame(&mut app, &ctx, true, vec![]);
    click(&ctx, "Bcc", |ctx| app.edit(ctx, false));
    editor_frame(&mut app, &ctx, false, vec![Event::Text("Ann".into())]);
    editor_frame(&mut app, &ctx, false, vec![key(Key::Tab)]);
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    assert_eq!(form.bcc, "anne@example.org, ");
    assert!(form.cc.is_empty() && form.to.is_empty());
    editor_frame(&mut app, &ctx, false, vec![Event::Text("jo".into())]);
    let input = egui::RawInput {
        events: vec![key(Key::Escape)],
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        app.shortcuts(ctx);
        app.edit(ctx, false);
    });
    assert!(app.confirm.is_none());
    assert!(!visible(&output, "Jo Green"));
}

#[test]
fn signature_refresh_keeps_the_preview_and_never_changes_the_draft() {
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Default::default());
    app.editor = Some(Editor::Letter(Compose {
        text: "In progress".into(),
        ..Default::default()
    }));
    let preview = |text: &str| {
        Some(Detail {
            text: text.into(),
            ..Default::default()
        })
    };
    app.receive_signature(preview("Cached name"));
    app.signature.loading = true;
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(visible(&output, "Cached name") && !visible(&output, "Loading signature"));
    app.receive_signature(None);
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, false));
    assert!(visible(&output, "Cached name"));
    assert!(!app.signature.loading);
    app.receive_signature(preview("Updated name"));
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, false));
    assert!(visible(&output, "Updated name") && !visible(&output, "Cached name"));
    app.receive_signature(preview(""));
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(!visible(&output, "Updated name") && !app.signature.loading);
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    assert_eq!(form.text, "In progress");
    assert!(!form.omit_signature);
}

#[test]
fn outlook_signature_is_a_preview_and_local_override_survives_recovery() {
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Settings::default());
    app.settings.remember = false;
    app.receive_signature(Some(Detail {
        text: "Web signature".into(),
        ..Default::default()
    }));
    app.editor = Some(Editor::Letter(Compose::default()));
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(visible(&output, "Web signature"));
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    assert!(form.text.is_empty() && !form.omit_signature);
    app.personal.auto_signature = true;
    app.personal.signature = "Local signature".into();
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(!visible(&output, "Web signature"));
    let Some(Editor::Letter(form)) = &app.editor else {
        panic!()
    };
    let draft: Compose = serde_json::from_slice(&serde_json::to_vec(form).unwrap()).unwrap();
    assert!(draft.omit_signature);
    assert_eq!(draft.text, "\n\nLocal signature");
    let old: Compose = serde_json::from_str(r#"{"text":"Existing draft"}"#).unwrap();
    assert!(!old.omit_signature);
    assert_eq!(old.text, "Existing draft");
}

#[test]
fn settings_enable_copy_and_revoke_mcp_without_displaying_the_token() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.show_preferences = true;
    let toggle = "Allow local AI clients to read this account";
    let _ = ctx.run(Default::default(), |ctx| app.preferences(ctx));
    assert!(!visible(
        &ctx.run(Default::default(), |ctx| app.preferences(ctx)),
        toggle
    ));
    app.demo = false;
    assert!(app.mcp.is_none());
    click(&ctx, toggle, |ctx| app.preferences(ctx));
    let server = app.mcp.as_ref().unwrap();
    let token = server.token().to_string();
    assert!(!server.open_unread());
    let command = format!("codex mcp add rusty-outlook --url http://127.0.0.1:{}/mcp --bearer-token-env-var RUSTY_OUTLOOK_MCP_TOKEN", server.port);
    for (label, expected) in [("Copy token", &token), ("Copy Codex command", &command)] {
        let result = click(&ctx, label, |ctx| app.preferences(ctx));
        assert!(!visible(&result, &token));
        assert!(result
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(text) if text == expected)));
    }
    click(&ctx, "Allow opening unread mail", |ctx| {
        app.preferences(ctx)
    });
    assert!(app.mcp.as_ref().unwrap().open_unread());
    click(&ctx, toggle, |ctx| app.preferences(ctx));
    assert!(app.mcp.is_none() && app.mcp_error.is_none());
}

#[test]
fn live_calendar_uses_the_native_screen_and_new_event_form() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    // Keep the offline worker so a request to open the browser would fail this test.
    app.demo = false;
    let week = crate::calendar::monday(app.date);
    let Reply::Week(_, cached) = crate::demo::Demo::new()
        .perform(Request::Week(week))
        .unwrap()
    else {
        panic!()
    };
    app.calendar.preview(week, Ok(cached));
    click(&ctx, icon::CALENDAR_BLANK, |ctx| app.sidebar(ctx));
    assert!(app.busy.is_some() && !app.events.is_empty());
    finish(&mut app);
    assert!(app.screen == Screen::Calendar && !app.events.is_empty());
    app.new_item();
    assert!(matches!(app.editor, Some(Editor::Event(_))) && !app.outlook_window);
}

#[test]
fn inbox_refresh_fetches_the_latest_page() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.detail = None;
    let newest = app.messages.items.remove(0);
    app.paged = true;

    click(&ctx, "Refresh", |ctx| app.inbox(ctx));
    assert!(visible(
        &ctx.run(Default::default(), |ctx| app.inbox(ctx)),
        "Refreshing…"
    ));
    finish(&mut app);
    assert!(visible(
        &ctx.run(Default::default(), |ctx| app.inbox(ctx)),
        "Updated"
    ));
    assert_eq!(app.messages.items[0].id, newest.id);
    assert!(!app.paged);
    app.worker = None;
    app.refresh();
    assert!(!app.refreshing && app.error.is_some());
}

#[test]
fn search_includes_other_folders_and_keeps_body_hits_on_refresh() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let id = app.messages.items[0].id.clone();
    app.request(Request::Change(id.clone(), Change::Move(Folder::Archive)));
    finish(&mut app);
    app.filter = "second look".into();
    app.search();
    finish(&mut app);
    app.refresh();
    finish(&mut app);
    assert_eq!(app.messages.items[0].id, id);
    assert!(visible(
        &ctx.run(Default::default(), |ctx| app.inbox(ctx)),
        "Friday handover"
    ));
    app.clear_search();
    finish(&mut app);
    assert!(app.messages.items.iter().all(|m| m.id != id));
}

#[test]
fn filtering_out_a_message_also_clears_the_reply_target() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    assert!(app.detail.is_some());
    app.filter = "Lunch".into();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.inbox(ctx));
    let input = egui::RawInput {
        events: vec![command(egui::Key::R)],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.shortcuts(ctx));
    assert!(app.editor.is_none());
    assert!(app.detail.is_none());
}

#[test]
fn marking_a_message_read_in_unread_view_closes_it() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let id = app.detail.as_ref().unwrap().id.clone();
    app.request(Request::Change(id.clone(), Change::Read(false)));
    finish(&mut app);
    app.mail_view = MailView::Unread;
    app.request(Request::Change(id, Change::Read(true)));
    finish(&mut app);
    assert!(app.detail.is_none());
}

#[test]
fn mailbox_worker_opens_updates_and_clears_the_account() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    assert!(app.screen == Screen::Mail);
    assert!(app.demo);
    let id = app.detail.as_ref().unwrap().id.clone();
    assert!(app.messages.items[0].is_read);
    app.request(Request::Change(id.clone(), Change::Move(Folder::Archive)));
    finish(&mut app);
    assert!(app.detail.is_none());
    app.list(Folder::Archive);
    finish(&mut app);
    assert_eq!(app.messages.items[0].id, id);
    app.request(Request::Open(id));
    finish(&mut app);
    assert!(!app.detail.as_ref().unwrap().text.is_empty());
    app.filter = "test".into();
    app.request(Request::Disconnect);
    finish(&mut app);
    assert!(app.screen == Screen::Welcome);
    assert!(app.detail.is_none() && app.messages.items.is_empty());
    assert!(app.account.is_empty() && app.filter.is_empty());
    assert!(app.worker.is_none() && !app.demo);
    assert!(!app.settings.choose_account);
}

#[test]
fn calendar_launch_opens_the_native_week_after_login() {
    let ctx = egui::Context::default();
    let mut app = Outlook::signed_out(Settings::default());
    app.start_calendar = true;
    app.connect(&ctx, Start::Demo);
    app.demo = false;
    finish(&mut app);
    assert!(app.screen == Screen::Calendar);
    assert!(!app.events.is_empty());
}

#[test]
fn calendar_keeps_the_selected_day_and_never_uses_a_stale_week() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let date = app.date + Days::weeks(2);
    app.request(Request::Week(date));
    assert_ne!(app.date, date);
    finish(&mut app);
    assert_eq!(app.date, date);
    assert!(app.events.is_empty());
    app.new_item();
    let Some(Editor::Event(mut form)) = app.editor.take() else {
        panic!("expected event editor")
    };
    form.title = "Local appointment".into();
    app.request(Request::SaveEvent(form));
    finish(&mut app);
    let id = app.events[0].id.clone();
    app.event_id = Some(id.clone());
    app.refresh();
    assert!(app.refreshing);
    finish(&mut app);
    assert!(visible(
        &ctx.run(Default::default(), |ctx| app.agenda(ctx)),
        icon::CHECK
    ));
    assert_eq!(app.event_id.as_ref(), Some(&id));
    app.request(Request::RemoveEvent(app.events[0].id.clone()));
    finish(&mut app);
    assert!(app.event_id.is_none() && app.events.is_empty());
}

#[test]
fn narrow_calendar_shows_week_controls_and_a_full_agenda() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.request(Request::Week(app.date));
    finish(&mut app);
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(680., 790.),
            )),
            ..Default::default()
        },
        |ctx| {
            app.sidebar(ctx);
            app.agenda(ctx);
        },
    );
    for text in ["Week", "Agenda", "Monday,", "Tuesday,"] {
        assert!(visible(&output, text), "missing {text}");
    }
}

#[test]
fn live_reader_can_mark_unread_and_compose_without_opening_a_browser() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.demo = false;
    let id = app.messages.items[1].id.clone();
    assert!(!app.messages.items[1].is_read);
    app.mail_view = MailView::Unread;
    app.request(Request::Open(id.clone()));
    finish(&mut app);
    assert!(app.messages.items[1].is_read);
    assert_eq!(app.detail.as_ref().unwrap().id, id);
    app.prefs.ribbon = false;
    let output = ctx.run(Default::default(), |ctx| app.inbox(ctx));
    for label in ["Reply all", "Forward", "Mark unread", "Move"] {
        assert!(visible(&output, label), "missing {label}");
    }
    app.request(Request::Change(id, Change::Read(false)));
    finish(&mut app);
    app.refresh();
    finish(&mut app);
    assert!(!app.messages.items[1].is_read);
    assert_eq!(app.detail.as_ref().unwrap().id, app.messages.items[1].id);
    app.new_item();
    let output = ctx.run(Default::default(), |ctx| app.edit(ctx, true));
    assert!(visible(&output, "Review and send"));
    assert!(!app.outlook_window);
}

#[test]
fn bulk_steps_stop_at_first_failure_and_keep_the_rest_intact() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let first = app.messages.items[0].id.clone();
    let second = app.messages.items[1].id.clone();
    app.run_changes(
        vec![first.clone(), second.clone()],
        vec![
            Change::Read(true),
            Change::Category("Blue category".into(), true),
        ],
    );
    finish(&mut app);
    assert!(app.messages.items[..2]
        .iter()
        .all(|m| m.is_read && m.categories == ["Blue category"]));
    assert_eq!(app.messages.folders[0].unread, Some(1));
    app.run_changes(
        vec![first, "missing".into(), second],
        vec![Change::Pin(true)],
    );
    for _ in 0..100 {
        app.poll();
        if app.busy.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.error.is_some());
    assert!(app.messages.items[0].pinned);
    assert!(!app.messages.items[1].pinned);
    assert_eq!(app.commands.batch, 0);
}

#[test]
fn focused_tabs_and_custom_folder_moves_are_persistent_in_the_session() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let focused = app
        .messages
        .items
        .iter()
        .map(|m| m.id.clone())
        .collect::<Vec<_>>();
    app.request(Request::List {
        folder: Folder::Inbox,
        tab: Some(crate::mail::InboxTab::Other),
        query: String::new(),
        next: None,
    });
    finish(&mut app);
    assert!(app.detail.is_none());
    assert!(!app.messages.items.is_empty());
    assert!(app.messages.items.iter().all(|m| !focused.contains(&m.id)));
    let id = app.messages.items[0].id.clone();
    let folder = Folder::Custom("Test".into());
    app.request(Request::CreateFolder("Test".into()));
    finish(&mut app);
    app.request(Request::Change(id.clone(), Change::Move(folder.clone())));
    finish(&mut app);
    app.list(folder);
    finish(&mut app);
    assert_eq!(app.messages.items[0].id, id);
}

#[test]
fn undo_before_submission_leaves_the_message_editable() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.new_item();
    app.start_send();
    assert!(matches!(app.confirm, Some(Confirmation::Delay(_))));
    assert!(app.busy.is_none());
    let _ = ctx.run(Default::default(), |ctx| app.confirmation(ctx));
    let _ = ctx.run(
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        },
        |ctx| app.confirmation(ctx),
    );
    finish(&mut app);
    assert!(app.confirm.is_none() && app.editor.is_some());
    app.list(Folder::Sent);
    finish(&mut app);
    assert!(app.messages.items.is_empty());
}

#[test]
fn monthly_preview_keeps_the_selected_date_and_recurring_event() {
    use crate::calendar::{month_weeks, Repeat};
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let mut form = EventForm::new(date);
    form.title = "Weekly class".into();
    form.repeat = Repeat::Weekly;
    app.request(Request::SaveEvent(form));
    finish(&mut app);
    app.calendar.mode = Some(agenda::Mode::Month);
    let deadline = Instant::now() + Duration::from_secs(5);
    while month_weeks(date).any(|week| !app.calendar.weeks.contains_key(&week)) {
        assert!(Instant::now() < deadline);
        app.poll();
        let _ = ctx.run(Default::default(), |ctx| app.agenda(ctx));
        std::thread::sleep(Duration::from_millis(5));
    }
    let occurrences = app
        .calendar
        .weeks
        .values()
        .flatten()
        .filter(|e| e.title == "Weekly class")
        .count();
    assert_eq!(occurrences, 5);
    assert_eq!(app.date, date);
    let output = ctx.run(Default::default(), |ctx| app.agenda(ctx));
    assert!(visible(&output, "Weekly class"));
    app.calendar.mode = Some(agenda::Mode::Day);
    let output = ctx.run(Default::default(), |ctx| app.agenda(ctx));
    assert!(visible(&output, "Weekly class"));
}

#[test]
fn swedish_dark_mode_localizes_controls_without_translating_mail() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.prefs.dark = true;
    app.prefs.swedish = true;
    app.prefs.apply(&ctx);
    assert!(ctx.style().visuals.dark_mode);
    assert_eq!(Folder::Custom("Calendar".into()).display(), "Calendar");
    assert_eq!(
        crate::text::send_review(
            "To   Ada\nSubject   Inbox\nRead receipt requested\n\nFiles   Calendar".into()
        ),
        "Till   Ada\nÄmne   Inbox\nLäskvitto begärt\n\nFiles   Calendar"
    );
    assert_eq!(
        crate::text::date(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), "%A, %e %B"),
        "måndag 21 december"
    );
    app.messages.items[0].subject = Some("Inbox".into());
    let output = ctx.run(Default::default(), |ctx| {
        app.sidebar(ctx);
        app.inbox(ctx);
    });
    for label in [
        "Inkorg",
        "Prioriterad",
        "Övrig",
        "Uppdatera",
        "Nytt mejl",
        "Inbox",
    ] {
        assert!(visible(&output, label), "missing {label}");
    }
    app.request(Request::Week(app.date));
    finish(&mut app);
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(680., 560.),
            )),
            ..Default::default()
        },
        |ctx| {
            app.sidebar(ctx);
            app.agenda(ctx);
        },
    );
    for label in ["Kalender", "måndag", "Vecka", "Ny händelse", "I dag"] {
        assert!(visible(&output, label), "missing {label}");
    }
    app.prefs = Default::default();
    app.prefs.apply(&ctx);
    assert_eq!(t("Inbox"), "Inbox");
}

#[test]
fn dragging_from_the_middle_moves_the_event_by_the_distance_dragged() {
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    app.request(Request::Week(app.date));
    finish(&mut app);
    app.calendar.mode = Some(agenda::Mode::Week);
    let mut render = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 900.),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.agenda(ctx),
        )
    };
    render(vec![]);
    let output = render(vec![]);
    let center = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Project check-in" => {
                Some(s.clip_rect.center())
            }
            _ => None,
        })
        .expect("visible event");
    let press = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Default::default(),
    };
    render(vec![egui::Event::PointerMoved(center), press(center, true)]);
    let target = center + egui::vec2(0., 64.);
    render(vec![egui::Event::PointerMoved(target)]);
    render(vec![press(target, false)]);
    let Some(Editor::Event(form)) = app.editor.as_ref() else {
        panic!("expected a review before saving")
    };
    assert_eq!(form.start, "11:00");
    assert_eq!(form.end, "12:00");
    assert_eq!(form.date, app.date.to_string());
}

#[test]
fn a_drawn_message_replaces_the_text_and_can_switch_back() {
    use crate::view::{Document, Link, Tile};
    let ctx = egui::Context::default();
    let mut app = Outlook::new(&ctx, Launch::Demo);
    finish(&mut app);
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1300., 900.),
        )),
        ..Default::default()
    };
    let id = {
        let detail = app.detail.as_mut().unwrap();
        detail.content.clear();
        detail.text = "plain body".into();
        detail.recipients = vec!["To: Ada Example".into()];
        detail.id.clone()
    };
    let output = ctx.run(input(), |ctx| app.inbox(ctx));
    assert!(visible(&output, "plain body"));
    let document = || Document {
        width: 400,
        tiles: vec![Tile {
            size: [400, 300],
            pixels: Some(egui::ColorImage::new([400, 300], egui::Color32::RED)),
            texture: None,
        }],
        links: vec![Link {
            area: [0., 0., 50., 10.],
            url: "https://example.org/".into(),
        }],
        truncated: false,
    };
    app.apply(Reply::Drawn("another message".into(), Some(document())));
    assert!(app.detail.as_ref().unwrap().drawn.is_none());
    app.apply(Reply::Drawn(id.clone(), Some(document())));
    // A later failure keeps the picture that is already there.
    app.apply(Reply::Drawn(id, None));
    let output = ctx.run(input(), |ctx| app.inbox(ctx));
    assert!(!visible(&output, "plain body"));
    let detail = app.detail.as_mut().unwrap();
    assert!(detail.drawn.as_ref().unwrap().tiles[0].texture.is_some());
    detail.plain = true;
    let output = ctx.run(input(), |ctx| app.inbox(ctx));
    assert!(visible(&output, "plain body"));
}
