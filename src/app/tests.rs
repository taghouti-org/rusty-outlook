use super::*;
use chrono::Duration as Days;

fn finish(app: &mut Outlook) {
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
    let Some(Editor::Letter(form)) = app.editor else {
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
    app.list(Folder::Drafts, String::new());
    finish(&mut app);
    assert_eq!(
        crate::mail::addresses(&app.messages.items[0].to_recipients),
        "new@example.org"
    );
}

#[test]
fn permissions_guard_both_the_editor_and_the_service() {
    let mut app = Outlook::signed_out(Settings::default());
    app.screen = Screen::Mail;
    app.new_item();
    assert!(app.editor.is_none());
    assert!(Request::Open("m".into()).allowed(&app.settings));
    assert!(!Request::Write(Box::default(), true).allowed(&app.settings));
    assert!(!Request::Change("m".into(), Change::Move(Folder::Trash)).allowed(&app.settings));
    assert!(!Request::Week(app.date).allowed(&app.settings));
    app.settings.calendar = true;
    assert!(Request::Week(app.date).allowed(&app.settings));
    assert!(!Request::Write(Box::default(), false).allowed(&app.settings));
    app.settings.manage_mail = true;
    app.new_item();
    assert!(matches!(app.editor, Some(Editor::Letter(_))));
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
    app.mail_view = MailView::Unread;
    let id = app.detail.as_ref().unwrap().id.clone();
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
    assert!(app.can_write());
    let id = app.detail.as_ref().unwrap().id.clone();
    assert!(!app.messages.items[0].is_read);
    app.request(Request::Change(id.clone(), Change::Read(true)));
    finish(&mut app);
    assert!(app.messages.items[0].is_read);
    app.request(Request::Change(id.clone(), Change::Move(Folder::Archive)));
    finish(&mut app);
    assert!(app.detail.is_none());
    app.list(Folder::Archive, String::new());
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
    finish(&mut app);
    assert_eq!(app.event_id.as_ref(), Some(&id));
    app.request(Request::RemoveEvent(app.events[0].version()));
    finish(&mut app);
    assert!(app.event_id.is_none() && app.events.is_empty());
}
