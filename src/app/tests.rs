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
    app.request(Request::RemoveEvent(id));
    finish(&mut app);
    assert!(app.event_id.is_none() && app.events.is_empty());
}
