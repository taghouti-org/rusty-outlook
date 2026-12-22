use super::*;
use crate::view::{Input, Pointer, Update, View};
use std::cell::Cell;
use std::sync::OnceLock;
use tiny_http::{Header, Response, Server};

pub(super) static SERVER: OnceLock<String> = OnceLock::new();

#[test]
#[ignore = "requires a Chromium browser and a display (or Xvfb)"]
fn outlook_browser_handoff() -> Result<()> {
    let server = Server::http("127.0.0.1:0").unwrap();
    SERVER
        .set(format!("http://{}", server.server_addr()))
        .unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let week = monday(Local::now().date_naive());
    let calendar = format!(
        r#"
        <button id="O365_MeFlexPane_ButtonID" title="Demo"></button>
        <main role="main">
          <div aria-busy="true"><span role="progressbar" hidden></span></div>
        </main>
        <main data-app-section="CalendarView">
          <button aria-label="Next week" onclick="nextWeek()">Next</button>
          <button aria-label="Previous week" onclick="previousWeek()">Previous</button>
          <div role="progressbar" style="display:none"></div>
          <section role="grid">
            <div onclick="document.getElementById('actions').hidden=false" aria-label="Standup, 9:15 AM to 10:00 AM, Monday, {}, Room 2, Busy">Standup</div>
            <div aria-label="Bokning, 23:00 till 00:30, {}, Stockholm">Bokning</div>
            <div aria-label="Holiday, All day, {}">Holiday</div>
            <div aria-label="Trip, heldag, {} till {}, Västerås">Trip</div>
            <div aria-label="Budget, {}, från 15.20–16.00, Room 3">Budget</div>
          </section>
        </main>
        <aside id="actions" hidden>
          <button onclick="document.title='unwanted response'">Accept</button>
          <button onclick="document.title='unwanted response'">Decline</button>
          <button onclick="document.title='unwanted removal'">Delete</button>
          <button onclick="document.querySelector('form').hidden=false">Edit</button>
        </aside>
        <form hidden>
          <input aria-label="Title" value="Standup">
          <input aria-label="Start date" type="date"><input aria-label="Start time" type="time">
          <input aria-label="End date" type="date"><input aria-label="End time" type="time">
          <button type="button" onclick="document.title='unwanted save'">Save</button>
        </form>
        <script>
          const grid = document.querySelector("section");
          const initial = grid.innerHTML;
          let steps = 0;
          function nextWeek() {{
            grid.replaceChildren();
            if (++steps > 1) grid.innerHTML = '<div aria-label="Event, 12:00 to 13:00, unknown date">Event</div>';
          }}
          function previousWeek() {{
            grid.setAttribute("aria-busy", "true");
            setTimeout(() => {{
              grid.innerHTML = initial;
              grid.removeAttribute("aria-busy");
            }}, 1100);
          }}
        </script>"#,
        week.format("%B %-d, %Y"),
        week,
        week,
        week + chrono::Duration::days(1),
        week + chrono::Duration::days(2),
        week + chrono::Duration::days(3)
    );
    let login = format!("http://localhost:{port}/mail/login");
    let mut visits = 0;
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calendar_loads = loads.clone();
    std::thread::spawn(move || {
        // A busy build machine can take most of a minute to start the browser.
        while let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(120)) {
            if request.url() == "/mail/inbox" {
                visits += 1;
                if visits == 1 {
                    let _ = request.respond(
                        Response::empty(302)
                            .with_header(Header::from_bytes("Location", login.as_str()).unwrap()),
                    );
                    continue;
                }
            }
            let body = match request.url() {
                url if url.starts_with("/calendar/deeplink/compose?") => {
                    r#"
                   <section role="dialog">
                     <input placeholder="Lägg till en rubrik">
                     <input aria-label="Plats"><textarea aria-label="Anteckningar"></textarea>
                     <input aria-label="Bjud in deltagare">
                     <input aria-label="Teams-möte" type="checkbox">
                     <button onclick="document.querySelector('[role=menu]').hidden=false">Upprepas inte</button>
                     <div role="menu" hidden><button onclick="this.ariaPressed='true'">Varje vecka</button></div>
                     <button onclick="this.ariaPressed='true'">Schemaläggningsassistenten</button>
                     <button onclick="document.title='unwanted save'">Spara</button>
                   </section>"#
                }
                "/calendar/view/week" => {
                    calendar_loads.fetch_add(1, Ordering::SeqCst);
                    calendar.as_str()
                }
                // A lookalike sign-in page must never be treated as a mailbox.
                "/people/" => {
                    r#"<input autofocus style="width:300px;height:40px"><div>People</div>"#
                }
                "/mail/options/mail/rules" => "<h1>Rules</h1>",
                "/mail/snoozed" => include_str!("compose_fixture.html"),
                "/mail/options/accounts-category/signatures-subcategory" => {
                    r#"
                    <div role="tree" aria-hidden="true"><div role="treeitem" aria-level="1" data-folder-name="ada@example.org"></div></div>
                    <section role="dialog">
                      <span id="new">Standard för nya meddelanden</span><button role="combobox" aria-labelledby="new">Work</button>
                      <table role="grid">
                        <tr><td>Other</td><td><button aria-label="Redigera signatur" onclick="document.body.replaceChildren()">Edit</button></td></tr>
                        <tr><td>Work</td><td><button aria-label="Redigera signatur" onclick="document.querySelector('article').hidden=false">Edit</button></td></tr>
                      </table>
                    </section>
                    <article role="dialog" hidden>
                        <input value="Work">
                        <div role="textbox" contenteditable="true" aria-label="Signatur"><strong>Ada Example</strong><br><a href="https://example.org">Example Studio</a></div>
                    </article>"#
                }
                "/mail/login" => "<div data-app-section='MessageList'></div>",
                "/mail/sentitems" | "/mail/junkemail" | "/mail/drafts" => {
                    include_str!("fixture.html")
                }
                "/mail/inbox" if visits == 2 => {
                    "<script>localStorage.demo = 'ok'; location.reload()</script>"
                }
                "/mail/inbox" | "/mail/archive" => {
                    r#"
                    <title>Demo</title>
                    <button id="O365_MeFlexPane_ButtonID" title="Demo"></button>
                    <div role="search"><input id="topSearchInput" aria-controls="searchSuggestionsCallout"
                      oninput="if(this.value==='pat' && !this.dataset.ready){this.value='';this.dataset.ready='true'}"
                      onkeydown="if(event.key==='Enter' && this.value==='old'){
                        const row=document.querySelector('[data-convid]');
                        row.dataset.convid='old';row.ariaLabel='Read';row.innerHTML='Pat Example<br>Old mail<br>10:00';
                    }"></div>
                    <div id="searchSuggestionsCallout" role="listbox">
                      <button role="option" aria-label='People suggestion – Pat Other from:"other@example.org"'>Pat Other</button>
                      <button role="option" aria-label='Förslag på personer – Pat Example från:"pat@example.org"'>Pat Example</button>
                      <button role="option" aria-label='E-post – Pat Example från:"unrelated@example.org"'>Pat Example</button>
                      <button role="option" aria-label='People suggestion – Pat from:"invalid@@example.org"'>Invalid</button>
                    </div>
                    <div data-app-section="MessageList">
                      <div role="option" aria-label="Unread" data-convid="sample"
                           onclick="this.ariaSelected='true';document.getElementById('UniqueMessageBody').innerText='Sample text'">
                        Ada Example<br>Meeting<br>09:00<br>Summary
                        <button aria-label="Mark as read" onclick="this.parentElement.ariaLabel='Read';this.ariaLabel='Mark as unread'"></button>
                      </div>
                    </div>
                    <div data-app-section="MailReadCompose"><div id="UniqueMessageBody"></div></div>
                    <script>if (localStorage.demo !== "ok") document.body.replaceChildren()</script>"#
                }
                _ => "",
            };
            let _ = request.respond(Response::from_string(body).with_header(
                Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap(),
            ));
        }
    });

    let prompts = Cell::new(0);
    let mut session = OutlookSession::connect(
        Settings::default(),
        false,
        || {
            prompts.set(prompts.get() + 1);
        },
        Arc::new(AtomicBool::new(false)),
    )?;
    assert_eq!(prompts.get(), 1);
    assert_eq!(session.account, "Demo");
    let dir = session.profile.as_ref().unwrap().dir.clone();
    let url = session.url("mail", "inbox");
    let name = session.sign_in(&url, || panic!("unexpected second sign-in"))?;
    assert_eq!(name, "Demo");
    for folder in [Folder::Inbox, Folder::Archive] {
        let Reply::Messages(page, false) =
            session.list(folder.clone(), String::new(), None, None)?
        else {
            panic!()
        };
        assert_eq!(page.items.len(), 1);
        let msg = &page.items[0];
        session.page()?.evaluate(
            r#"document.querySelector('[data-convid]').insertAdjacentHTML('beforeend', '<span title="Mark as unread"></span>')"#,
        )?;
        let preview = session
            .page()?
            .run("inspect", &msg.id, json!({"openUnread":false}))?;
        assert_eq!(preview["state"], "unread");
        assert_eq!(
            session
                .page()?
                .evaluate("document.getElementById('UniqueMessageBody').innerText")?,
            ""
        );
        assert_eq!(msg.sender(), "Ada Example");
        assert_eq!(msg.title(), "Meeting");
        assert_eq!(msg.timestamp(false), "09:00");
        assert!(!msg.is_read);
        let Reply::Opened(detail) = session.perform(Request::Open(msg.id.clone()))? else {
            panic!()
        };
        assert_eq!(detail.text, "Sample text");
        assert_eq!(
            detail.read,
            Some(true),
            "first open should mark the conversation read"
        );
        let Reply::Messages(refreshed, _) =
            session.list(folder.clone(), String::new(), None, None)?
        else {
            panic!()
        };
        assert!(refreshed.items[0].is_read);
        assert!(session.changes()?.is_none());
        session.page()?.evaluate(
            r#"{
            const row = document.querySelector('[data-convid]');
            const added = document.createElement('div');
            added.setAttribute('data-convid','arrived');
            added.setAttribute('aria-label','Unread');
            added.innerHTML = 'Lin Example<br>Just arrived<br>10:00<br>New';
            row.before(added);
            true
        }"#,
        )?;
        let (live, arrived) = session.changes()?.expect("new conversation");
        assert_eq!(live.items[0].id, "arrived");
        assert_eq!(arrived, folder == Folder::Inbox);
        assert!(session.changes()?.is_none());
        assert_eq!(
            session
                .page()?
                .evaluate("document.getElementById('UniqueMessageBody').innerText")?,
            "Sample text"
        );
    }
    let started = Instant::now();
    let Reply::Week(day, events) = session.perform(Request::Week(week))? else {
        panic!()
    };
    eprintln!("Initial calendar read: {:?}", started.elapsed());
    assert_eq!(day, week);
    assert_eq!(events.len(), 5);
    assert!(events[0].all_day && !events[0].personal);
    assert_eq!(events[1].hours(), "09:15 – 10:00");
    assert_eq!(events[1].location, "Room 2");
    assert!(events[2].on_day(week.succ_opt().unwrap()));
    assert!(events[3].all_day && events[3].on_day(week + chrono::Duration::days(2)));
    assert_eq!(events[4].hours(), "15:20 – 16:00");
    assert_eq!(events[4].title, "Budget");
    assert_eq!(events[4].location, "Room 3");
    assert!(!session.viewing);
    session.list(Folder::Archive, String::new(), None, None)?;
    let Reply::Week(_, cached) = session.perform(Request::PrefetchWeek {
        date: week,
        passive: true,
    })?
    else {
        panic!()
    };
    assert_eq!(cached.len(), 5);
    assert_eq!(session.page()?.read("status", "")?["state"], "mail");
    assert!(session
        .perform(Request::PrefetchWeek {
            date: week + chrono::Duration::weeks(2),
            passive: true
        })
        .is_err());
    let started = Instant::now();
    let Reply::Week(_, events) = session.perform(Request::Week(week))? else {
        panic!()
    };
    assert_eq!(events.len(), 5);
    eprintln!("Return to calendar: {:?}", started.elapsed());
    let started = Instant::now();
    let Reply::Week(_, events) =
        session.perform(Request::Week(week + chrono::Duration::weeks(1)))?
    else {
        panic!()
    };
    assert!(events.is_empty());
    eprintln!("Next empty week: {:?}", started.elapsed());
    let Reply::Week(_, events) = session.perform(Request::Week(week))? else {
        panic!()
    };
    assert_eq!(
        events.len(),
        5,
        "the grid was briefly empty while events loaded"
    );
    assert_eq!(
        loads.load(Ordering::SeqCst),
        1,
        "switching views reloaded Calendar"
    );
    assert!(session
        .perform(Request::Week(week + chrono::Duration::weeks(1)))
        .is_err());
    let Reply::Week(_, events) = session.perform(Request::Week(week))? else {
        panic!()
    };
    assert_eq!(events.len(), 5);
    assert_eq!(
        loads.load(Ordering::SeqCst),
        2,
        "Refresh must replace a failed tab"
    );
    session.list(Folder::Archive, String::new(), None, None)?;
    mailbox_actions(&mut session)?;
    embedded_views(&mut session)?;
    compose_options(&mut session)?;
    outlook_draft(&mut session)?;
    calendar_actions(&mut session, week)?;
    session.list(Folder::Inbox, String::new(), None, None)?;
    icon_fonts_and_french_folders(&mut session)?;
    session.page()?.navigate(&url)?;
    session.list(Folder::Inbox, String::new(), None, None)?;
    let before = session.page()?.read("list", "")?;
    crate::mcp::tests::read_synthetic_mailbox(&mut session)?;
    let (reply, _rx) = tokio::sync::oneshot::channel();
    let actual = std::mem::replace(&mut session.account, "Different account".into());
    for query in [
        crate::mcp::Query::Folders,
        crate::mcp::Query::Calendar(week),
    ] {
        let result = session.lookup(query, &AtomicBool::new(false), &reply);
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("verify the connected Outlook account"));
    }
    session.account = actual;
    assert_eq!(
        session.page()?.read("list", "")?,
        before,
        "MCP must not change the active list"
    );
    session.perform(Request::ViewOutlook)?;
    assert!(session
        .list(Folder::Inbox, String::new(), None, None)
        .is_err());
    session.page()?.minimize()?;
    session.page = None;
    session.list(Folder::Inbox, String::new(), None, None)?;
    session.perform(Request::Disconnect)?;
    assert!(!dir.exists());
    let cancelled = Arc::new(AtomicBool::new(false));
    let result = OutlookSession::connect(
        Settings {
            choose_account: true,
            ..Default::default()
        },
        false,
        || cancelled.store(true, Ordering::Relaxed),
        cancelled.clone(),
    );
    assert_eq!(result.err().unwrap().to_string(), "Sign-in cancelled.");
    Ok(())
}

// Outlook draws icons and avatar initials as text inside the rows.
fn icon_fonts_and_french_folders(session: &mut OutlookSession) -> Result<()> {
    session.page()?.evaluate(
        r#"{
        const row = document.querySelector('[data-convid]');
        const add = (id, html) => {
            const copy = row.cloneNode();
            copy.dataset.convid = id;
            copy.innerHTML = html.split('|').map(s => `<div>${s}</div>`).join('');
            row.before(copy);
        };
        add('thread', '\uE76C|\uE73E|<span title="ada@example.org">ada@example.org; Pat Example</span>|\uE8A3|Load tests|<span title="Tue 2026-12-22 12:20">12:20</span>|Hello');
        add('initials', '\uE76C|M|Mia Example; Lin Example|\uE97A|Second site|Mon 17:53|Hi');
        add('meeting', 'Bo Example|\uE787|Project meeting|09:56|No preview is available.');
        row.remove();
        document.body.insertAdjacentHTML('beforeend', `<div role="tree">
            <div role="treeitem" data-folder-name="boîte de réception"><i>\uE8B7</i><div>Boîte de réception</div></div>
            <div role="treeitem" data-folder-name="éléments supprimés" aria-label="Éléments supprimés 70 077 unread"><div>Éléments supprimés</div><div>70077</div></div>
            <div role="treeitem" data-folder-name="critical-alerts"><i>\uE8B7</i><div>CRITICAL-ALERTS</div></div>
            <div role="treeitem" data-folder-name="brouillons"><div>Brouillons</div><div>[10]</div></div>
        </div>`);
        true
    }"#,
    )?;
    let page = session.mail_page(&Folder::Inbox, "", None)?;
    let rows: Vec<_> = page
        .items
        .iter()
        .map(|m| {
            (
                m.sender(),
                m.title(),
                m.body_preview.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("ada@example.org; Pat Example", "Load tests", "Hello"),
            ("Mia Example; Lin Example", "Second site", "Hi"),
            ("Bo Example", "Project meeting", "No preview is available."),
        ]
    );
    let received = page.items[0].received_date_time.unwrap();
    assert_eq!(
        received.with_timezone(&Local).naive_local().to_string(),
        "2026-12-22 12:20:00"
    );
    assert_eq!(page.items[1].timestamp(false), "Mon 17:53");
    let folders: Vec<_> = page
        .folders
        .iter()
        .map(|f| (f.folder.clone(), f.unread))
        .collect();
    assert_eq!(
        folders,
        [
            (Folder::Inbox, None),
            (Folder::Trash, Some(70077)),
            (Folder::Custom("CRITICAL-ALERTS".into()), None),
            (Folder::Drafts, Some(10)),
        ]
    );
    Ok(())
}

fn mailbox_actions(session: &mut OutlookSession) -> Result<()> {
    let list = |folder, query: &str| Request::List {
        folder,
        tab: None,
        query: query.into(),
        next: None,
    };
    let Reply::Messages(messages, _) = session.perform(list(Folder::Sent, ""))? else {
        panic!()
    };
    assert_eq!(messages.folders[0].folder, Folder::Inbox);
    assert_eq!(messages.folders[0].unread, Some(4));
    assert!(session
        .perform(list(Folder::Custom("Design".into()), ""))
        .is_err());
    session.perform(Request::CreateFolder("Plans".into()))?;
    session.perform(list(Folder::Custom("Plans".into()), ""))?;
    session.perform(list(Folder::Sent, ""))?;
    let Reply::Sorted(_, sorted) = session.perform(Request::Sort(crate::mail::Sort::Size))? else {
        panic!()
    };
    assert_eq!(sorted.items[0].size, Some(1234));
    for tab in ["other", "focused"] {
        assert_eq!(
            session.page()?.run("tab", "", json!(tab))?["state"],
            "selected"
        );
        assert_eq!(session.page()?.read("list", "")?["tab"], tab);
    }
    let id = String::from("one");
    for change in [
        Change::Read(true),
        Change::Read(false),
        Change::Flag(true),
        Change::Flag(false),
        Change::Pin(true),
        Change::Pin(false),
        Change::Category("Blå kategori".into(), true),
        Change::Category("Blå kategori".into(), false),
    ] {
        session
            .perform(Request::Change(id.clone(), change.clone()))
            .with_context(|| format!("{change:?}"))?;
        let Reply::Messages(page, _) = session.perform(list(Folder::Sent, ""))? else {
            panic!()
        };
        assert_eq!(page.items[0].is_read, matches!(change, Change::Read(true)));
        assert_eq!(page.items[0].pinned, matches!(change, Change::Pin(true)));
        assert_eq!(
            page.items[0]
                .categories
                .iter()
                .any(|name| name == "Blå kategori"),
            matches!(change, Change::Category(_, true))
        );
        assert_eq!(
            page.items[0].flagged(),
            matches!(change, Change::Flag(true))
        );
    }
    let Reply::Opened(detail) = session.perform(Request::Open(id.clone()))? else {
        panic!()
    };
    assert_eq!(
        detail.read,
        Some(true),
        "reopening a manually unread selection"
    );
    assert!(detail
        .content
        .iter()
        .any(|part| part.bold && part.text == "Invoice"));
    assert!(detail.content.iter().any(|part| part.italic));
    let image = detail
        .content
        .iter()
        .find_map(|part| part.image.as_ref())
        .unwrap();
    assert_eq!(image.size, [12, 8]);
    assert_eq!(image.pixels[0].to_array(), [15, 108, 189, 255]);
    assert_eq!(
        detail
            .content
            .iter()
            .filter(|part| !part.link.is_empty())
            .count(),
        1
    );
    assert!(!detail.invitation);
    assert!(
        detail.text.contains("Previous reply"),
        "the whole exchange opens at once"
    );
    let Reply::Opened(detail) = session.perform(Request::Expand(id.clone()))? else {
        panic!()
    };
    assert!(!detail.expandable);
    assert_eq!(detail.content.iter().filter(|p| p.section).count(), 2);
    assert!(detail
        .content
        .iter()
        .any(|p| p.section && p.text.starts_with("Pat Example")));
    assert!(detail.text.contains("Previous reply"));
    assert_eq!(detail.attachments.len(), 1);
    assert_eq!(detail.attachments[0].name, "file.txt");
    drawn_exchange(session, &id)?;
    session.perform(Request::Show(View::Original(id.clone())))?;
    let image = frame(session)?;
    assert!(image.pixels.width() > 100 && image.pixels.height() < 680);
    assert!(session
        .perform(Request::Change(id.clone(), Change::Flag(true)))
        .is_err());
    session.perform(Request::Back)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("saved.txt");
    session.perform(Request::Download {
        message: id.clone(),
        file: "0".into(),
        path: path.clone(),
    })?;
    assert_eq!(std::fs::read_to_string(&path)?, "contents");
    let mut previous = "Mailbox test".to_string();
    for (kind, command) in [
        (ComposeKind::New, "new"),
        (ComposeKind::Reply(id.clone()), "reply"),
        (ComposeKind::ReplyAll(id.clone()), "replyAll"),
        (ComposeKind::Forward(id.clone()), "forward"),
    ] {
        let reply = command.starts_with("reply");
        let mut form = Compose {
            kind,
            subject: "Hello".into(),
            text: "Check".into(),
            to: if reply {
                String::new()
            } else {
                "pat@example.org".into()
            },
            bcc: if reply {
                String::new()
            } else {
                "private@example.org".into()
            },
            ..Default::default()
        };
        form.attach(&path)?;
        let Reply::Review(review) = session
            .perform(Request::Write(Box::new(form), true))
            .context(command)?
        else {
            panic!()
        };
        assert!(review.contains("saved.txt"));
        assert_eq!(review.contains("ada@example.org"), reply);
        assert_eq!(review.contains("pat@example.org"), command != "reply");
        assert_eq!(review.contains("private@example.org"), !reply);
        assert_eq!(session.page()?.read("status", "")?["account"], previous);
        session.perform(Request::ConfirmSend)?;
        previous = format!(
            "{command} Check{}",
            if command == "new" { "" } else { " Original" }
        );
        assert_eq!(session.page()?.read("status", "")?["account"], previous);
        assert!(session.perform(Request::ConfirmSend).is_err());
    }
    let form = Compose {
        to: "pat@example.org".into(),
        subject: "Recheck".into(),
        text: "Recipient test".into(),
        ..Default::default()
    };
    for changed in [false, true] {
        let Reply::Review(_) = session.perform(Request::Write(Box::new(form.clone()), true))?
        else {
            panic!()
        };
        if changed {
            std::thread::sleep(Duration::from_millis(750));
            assert!(session.perform(Request::ConfirmSend).is_err());
        }
        session.perform(list(Folder::Sent, ""))?;
        assert!(session.perform(Request::ConfirmSend).is_err());
    }
    let Reply::Messages(page, _) = session.perform(list(Folder::Sent, "old"))? else {
        panic!()
    };
    assert_eq!(page.items[0].id, "other-folder");
    assert!(session
        .perform(Request::Change(id.clone(), Change::Move(Folder::Trash)))
        .is_err());
    for (folder, change, expected) in [
        (
            Folder::Sent,
            Change::Snooze(crate::service::Snooze::Tomorrow),
            "tomorrow",
        ),
        (
            Folder::Drafts,
            Change::Report { phishing: true },
            "nätfiske",
        ),
        (
            Folder::Junk,
            Change::Report { phishing: false },
            "skräppost",
        ),
    ] {
        session.perform(list(folder, ""))?;
        session.perform(Request::Change(id.clone(), change))?;
        assert_eq!(session.page()?.read("status", "")?["account"], expected);
    }
    for (folder, to, expected) in [
        (Folder::Sent, Folder::Inbox, "Inkorg"),
        (Folder::Junk, Folder::Trash, "Borttagna objekt"),
        (Folder::Drafts, Folder::Archive, "archive"),
    ] {
        session.perform(list(folder, ""))?;
        session.perform(Request::Change(id.clone(), Change::Move(to)))?;
        assert_eq!(session.page()?.read("status", "")?["account"], expected);
    }
    Ok(())
}

fn drawn_exchange(session: &mut OutlookSession, id: &str) -> Result<()> {
    session.page()?.evaluate(r#"{
        const pane = document.querySelector('[data-app-section="MailReadCompose"]');
        pane.fixture = [...pane.childNodes];
        pane.replaceChildren();
        pane.insertAdjacentHTML('beforeend', `
          <div class="head"><div><span>To:</span> <span>Ada Example; Lin Example</span></div><div>Cc: Pat Example; +2 others</div>
            <button aria-label="More actions" aria-haspopup="menu" onclick="document.body.replaceChildren()">…</button></div>
          <div id="UniqueMessageBody_7" style="font-family:sans-serif;font-size:15px">
            <table style="width:100%;background:rgb(235,228,110);border:2px solid #333"><tr><td><b style="color:red">CAUTION:</b> External sender.</td></tr></table>
            <p>Hello Ada, is this counted? <a href="https://example.org/doc" onclick="document.title='bad'">Document</a></p>
            <script>document.title='bad'<\/script><p style="display:none">hidden preheader</p>
            <div role="button" aria-label="Show message history" onclick="this.nextElementSibling.hidden=false;this.remove()">…</div>
            <blockquote hidden style="border-left:3px solid #0f6cbd;padding-left:12px"><b>From:</b> Ada Example<p>Second mail of the exchange</p>
              <button onclick="this.nextElementSibling.hidden=false;this.remove()">...</button>
              <div hidden>First mail of the exchange</div></blockquote>
          </div>`);
        true
    }"#)?;
    let Reply::Opened(detail) = session.perform(Request::Open(id.into()))? else {
        panic!()
    };
    assert!(detail.html);
    assert!(detail.text.contains("Second mail") && detail.text.contains("First mail"));
    assert_eq!(
        detail.recipients,
        ["To: Ada Example; Lin Example", "Cc: Pat Example; +2 others"]
    );
    let copy = session.html.clone().unwrap().1;
    for gone in ["<script>", "onclick", "hidden preheader", "<button"] {
        assert!(!copy.contains(gone), "{gone} was copied");
    }
    for (width, scale, dark) in [(700, 1., false), (420, 2., false), (700, 1., true)] {
        let draw = Request::Draw {
            id: id.into(),
            width,
            scale,
            dark,
        };
        let Reply::Drawn(_, Some(mut document)) = session.perform(draw)? else {
            panic!("the message was not drawn")
        };
        assert_eq!(document.width, width);
        assert_eq!(document.links.len(), 1);
        assert_eq!(document.links[0].url, "https://example.org/doc");
        let image = document.tiles[0].pixels.take().unwrap();
        assert_eq!(image.width(), (width as f32 * scale) as usize);
        // The page background, and the caution banner's own colour in the light version.
        let paper = if dark { 32 } else { 255 };
        assert!(image.pixels[0]
            .to_array()
            .iter()
            .take(3)
            .all(|v| v.abs_diff(paper) <= 2));
        let banner = image
            .pixels
            .iter()
            .any(|p| p.to_array() == [235, 228, 110, 255]);
        assert_eq!(banner, !dark);
        if let Some(path) = std::env::var_os("RUSTY_OUTLOOK_DRAWN_SCREENSHOT") {
            let bytes: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
            let [width, height] = image.size.map(|v| v as u32);
            image::save_buffer(path, &bytes, width, height, image::ColorType::Rgba8)?;
        }
    }
    quoted_block_and_file_card(session, id)?;
    messages_that_are_hard_to_open(session, id)?;
    let other = Request::Draw {
        id: "other".into(),
        width: 700,
        scale: 1.,
        dark: false,
    };
    assert!(matches!(session.perform(other)?, Reply::Drawn(_, None)));
    assert_eq!(session.page()?.read("status", "")?["state"], "mail");
    session.page()?.evaluate(
        r#"{const pane = document.querySelector('[data-app-section="MailReadCompose"]'); pane.replaceChildren(...pane.fixture); true}"#,
    )?;
    session.perform(Request::Open(id.into()))?;
    Ok(())
}

fn messages_that_are_hard_to_open(session: &mut OutlookSession, id: &str) -> Result<()> {
    let open = |session: &mut OutlookSession, pane: &str, later: &str| -> Result<Detail> {
        session.page()?.evaluate(&format!(
            r#"{{
            const pane = document.querySelector('[data-app-section="MailReadCompose"]');
            const row = document.querySelector('[data-convid={id:?}]');
            const subject = row.innerText.split(/\n+/)[1];
            pane.innerHTML = `{pane}`.replace("SUBJECT", subject);
            setTimeout(() => {{ {later} }}, 700);
            true
        }}"#
        ))?;
        match session.perform(Request::Open(id.into()))? {
            Reply::Opened(detail) => Ok(detail),
            _ => panic!("not opened"),
        }
    };
    // An invitation can have no message body at all.
    let invitation = open(
        session,
        r#"<div role="heading">SUBJECT</div><div>To: Ada Example</div><button>Accept</button><button>Decline</button>"#,
        "",
    )?;
    assert!(invitation.text.is_empty() && invitation.invitation);
    assert_eq!(invitation.recipients, ["To: Ada Example"]);
    // Something else in the pane never finishes loading.
    let busy = open(
        session,
        r#"<div role="heading">SUBJECT</div><div aria-busy="true">Summary</div><div id="UniqueMessageBody_9">Readable all along</div>"#,
        "",
    )?;
    assert_eq!(busy.text, "Readable all along");
    // The body is replaced and is away for a moment while the message is being read.
    let replaced = open(
        session,
        r#"<div role="heading">SUBJECT</div><div id="UniqueMessageBody_10">Short</div><button aria-label="Expand message" aria-expanded="false" id="more">More</button>"#,
        r#"pane.querySelector("\#more").onclick = e => { e.target.remove(); const body = pane.querySelector("\#UniqueMessageBody_10");
            body.remove(); setTimeout(() => { body.textContent = "Short and the rest"; pane.append(body); }, 2500); }"#,
    )?;
    assert_eq!(replaced.text, "Short and the rest");
    // When it really can't be read, the report says where it stopped.
    let failed = open(session, "<div>Something else</div>", "");
    assert!(failed.is_err());
    assert!(session.layout_report()?.starts_with("STOPPED body"));
    Ok(())
}

// Outlook on the web shows the quoted exchange below the reply buttons, outside the message
// body, and attachments as unmarked cards. Both appear a moment after the body.
fn quoted_block_and_file_card(session: &mut OutlookSession, id: &str) -> Result<()> {
    session.page()?.evaluate(r#"{
        const pane = document.querySelector('[data-app-section="MailReadCompose"]');
        pane.innerHTML = `
          <div><div>Bo Example</div><div>To: Ada Example</div></div>
          <div id="card"></div>
          <div id="UniqueMessageBody_8"><p>Hello, see notes.txt 12 KB and the plan.</p></div>
          <div><button onclick="document.title='bad'">OK for me.</button><button onclick="document.title='bad'">I confirm.</button></div>
          <div><button>Reply</button><button>Reply all</button><button>Forward</button></div>
          <div id="quote"></div>`;
        setTimeout(() => {
            pane.querySelector('#card').innerHTML = `<div tabindex="0"><i>\uE8A5</i><div><div>Estimated sizing.xlsx</div><div>12 KB</div></div>
                <button aria-expanded="false" id="chevron">\uE70D</button></div>`;
            pane.querySelector('#chevron').onclick = () => document.body.insertAdjacentHTML('beforeend',
                '<div role="menu" class="fileMenu"><button role="menuitem">Preview</button><a role="menuitem" download="Estimated sizing.xlsx" href="data:text/plain,sheet" onclick="this.parentElement.remove()">Download</a></div>');
            pane.querySelector('#quote').innerHTML = `<div><div style="border-left:1px solid #888"><div><b>From:</b> Mo Example &lt;mo@example.org&gt;<br><b>Sent:</b> Tuesday, December 22, 2026 10:42<br><b>To:</b> Bo Example<br><b>Subject:</b> RE: Plan</div>
                <p>Second mail in the exchange</p>
                <div><b>De :</b> Lin Example<br><b>Envoyé :</b> lundi<p>First mail in the exchange</p></div></div></div>`;
        }, 350);
        true
    }"#)?;
    let Reply::Opened(detail) = session.perform(Request::Open(id.into()))? else {
        panic!()
    };
    assert!(detail.text.starts_with("Hello"));
    for (part, count) in [
        ("Second mail", 1),
        ("First mail", 1),
        ("Reply all", 0),
        ("I confirm", 0),
    ] {
        assert_eq!(detail.text.matches(part).count(), count, "{part}");
    }
    let copy = &session.html.as_ref().unwrap().1;
    assert!(copy.contains("First mail") && !copy.contains("I confirm"));
    let files: Vec<_> = detail
        .attachments
        .iter()
        .map(|f| (f.name.as_str(), f.size))
        .collect();
    assert_eq!(files, [("Estimated sizing.xlsx", 12000)]);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("saved.xlsx");
    session.perform(Request::Download {
        message: id.into(),
        file: detail.attachments[0].id.clone(),
        path: path.clone(),
    })?;
    assert_eq!(std::fs::read_to_string(path)?, "sheet");
    let report = session.layout_report()?;
    assert!(report.contains("FILES 1") && report.contains("QUOTES 1"));
    for private in [
        "Estimated",
        "Hello",
        "Mo ",
        "example",
        "Plan",
        "Second mail",
    ] {
        assert!(!report.contains(private), "{private} is in the report");
    }
    Ok(())
}

fn render(s: &mut OutlookSession, events: Vec<Input>) -> Result<Option<crate::view::Frame>> {
    let Reply::Frame(frame) = s.perform(Request::Render(Update {
        size: [1100, 680],
        events,
    }))?
    else {
        panic!()
    };
    Ok(frame)
}

fn frame(s: &mut OutlookSession) -> Result<crate::view::Frame> {
    for _ in 0..50 {
        if let Some(frame) = render(s, vec![])? {
            return Ok(frame);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("Outlook frame never appeared")
}

fn embedded_views(s: &mut OutlookSession) -> Result<()> {
    use eframe::egui::{Key, Modifiers};
    s.perform(Request::Show(View::People))?;
    assert_eq!(frame(s)?.pixels.size, [1100, 680]);
    let click = |kind| Input::Pointer {
        position: [0.1, 0.04],
        kind,
        modifiers: Modifiers::NONE,
    };
    let text = "Sök på person";
    let result = render(
        s,
        vec![
            click(Pointer::Down(1)),
            click(Pointer::Up(1)),
            Input::Text(text.into()),
            Input::Key(
                Key::A,
                Modifiers {
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
            ),
            Input::Copy,
        ],
    )?
    .unwrap();
    assert_eq!(result.copied.as_deref(), Some(text));
    s.page()?
        .evaluate("document.querySelector('input').type='password'")?;
    assert!(render(s, vec![Input::Text("ignored".into())])?.is_none());
    assert_eq!(
        s.page()?
            .evaluate("document.querySelector('input').value.length")?,
        text.chars().count()
    );
    s.perform(Request::Back)?;
    s.perform(Request::Show(View::Rules))?;
    frame(s)?;
    s.page()?.navigate(&format!(
        "{}/mail/login",
        work_origin().replace("127.0.0.1", "localhost")
    ))?;
    std::thread::sleep(Duration::from_millis(300));
    assert!(render(s, vec![Input::Copy])?.is_none());
    s.perform(Request::Back)?;
    s.list(Folder::Sent, String::new(), None, None)?;
    let Reply::Messages(page, _) = s.list(Folder::Drafts, String::new(), None, None)? else {
        panic!()
    };
    assert!(page.items[0].is_draft);
    s.perform(Request::Show(View::Draft("one".into())))?;
    frame(s)?;
    assert!(s.perform(Request::ConfirmSend).is_err());
    s.perform(Request::Back)?;
    s.list(Folder::Inbox, String::new(), None, None)?;
    assert!(!s.composing);
    Ok(())
}

fn compose_options(s: &mut OutlookSession) -> Result<()> {
    use crate::mail::{Upload, BOLD, ITALIC, UNDERLINE};
    s.list(Folder::Sent, String::new(), None, None)?;
    let mut form = Compose {
        subject: "Options".into(),
        to: "pat@example.org".into(),
        text: "Åäö <img src=x> & test".into(),
        styles: vec![BOLD, ITALIC, UNDERLINE],
        receipt: true,
        files: vec![Upload {
            name: "book.pdf".into(),
            data: vec![b'X'; 3_000_000].into(),
        }],
        ..Default::default()
    };
    let Reply::Review(review) = s.perform(Request::Write(Box::new(form.clone()), true))? else {
        panic!()
    };
    assert!(review.contains("Read receipt") && review.contains("book.pdf"));
    assert_eq!(s.page()?.evaluate(r#"(() => {
        const body=document.querySelector('[contenteditable=true][role=textbox]');
        return !!body.querySelector("b,strong") && !!body.querySelector("i,em") && !!body.querySelector("u") &&
            !body.querySelector("img") && body.innerText.includes("<img src=x>") && document.querySelector("[type=checkbox]").checked;
    })()"#)?,true);
    form.files.clear();
    let Reply::Showing(View::Prepared(_)) = s.perform(Request::Schedule(Box::new(form.clone())))?
    else {
        panic!()
    };
    assert_eq!(
        s.page()?
            .evaluate("!!document.querySelector('[data-scheduled=true]')")?,
        true
    );
    assert_eq!(s.page()?.evaluate("document.title")?, "Mailbox test");
    s.perform(Request::Back)?;
    assert!(s.perform(Request::ConfirmSend).is_err());
    form.to.clear();
    let Reply::Showing(View::Prepared(_)) = s.perform(Request::Write(Box::new(form), false))?
    else {
        panic!()
    };
    assert_eq!(s.page()?.evaluate("document.title")?, "Mailbox test");
    s.perform(Request::Back)?;
    assert!(s.perform(Request::ConfirmSend).is_err());
    s.list(Folder::Inbox, String::new(), None, None)?;
    Ok(())
}

fn outlook_draft(s: &mut OutlookSession) -> Result<()> {
    s.list(Folder::Inbox, String::new(), None, None)?;
    let before = s.page()?.read("list", "")?;
    assert_eq!(s.suggest("pat@ex", || false)?.len(), 1);
    assert_eq!(
        s.page()?
            .evaluate("document.getElementById('topSearchInput').value")?,
        ""
    );
    assert_eq!(s.page()?.read("list", "")?, before);
    s.list(Folder::Inbox, "old".into(), None, None)?;
    assert_eq!(s.suggest("pat", || false)?.len(), 2);
    assert_eq!(
        s.page()?
            .evaluate("document.getElementById('topSearchInput').value")?,
        "old"
    );
    assert_eq!(s.page()?.read("list", "")?["items"][0]["id"], "old");
    s.list(Folder::Snoozed, String::new(), None, None)?;
    assert!(s
        .poll_signature(|| panic!("temporary profile wrote a signature"))?
        .is_none());
    assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    let signature = loop {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(detail) = s.poll_signature(|| panic!("temporary profile wrote a signature"))? {
            break detail;
        }
    };
    assert!(signature.text.contains("Ada Example"));
    assert!(signature
        .content
        .iter()
        .any(|part| part.bold && part.text == "Ada Example"));
    assert!(signature
        .content
        .iter()
        .any(|part| part.link == "https://example.org/"));
    let matches = s.suggest("pat", || false)?;
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[1].name(), "Pat Example");
    assert_eq!(matches[1].email(), "pat@example.org");
    assert_eq!(s.suggest("pat@ex", || false)?.len(), 1);
    assert!(s.suggest("x; pat", || false).is_err());
    assert!(s.suggest("pat", || true).is_err());
    s.page()?.evaluate(
        r#"document.getElementById("O365_MeFlexPane_ButtonID").title = "different@example.org""#,
    )?;
    assert!(s.suggest("pat", || false).is_err());
    s.page()?
        .evaluate(r#"document.getElementById("O365_MeFlexPane_ButtonID").title = "Demo""#)?;
    assert_eq!(
        s.page()?
            .evaluate("document.querySelector('section').hidden")?,
        true
    );
    s.page()?
        .evaluate("document.querySelector('main').remove()")?;
    let mut form = Compose {
        to: "pat@example.org".into(),
        cc: "copy@example.org".into(),
        subject: "Test".into(),
        text: "Hej".into(),
        ..Default::default()
    };
    let Reply::Review(review) = s.perform(Request::Write(Box::new(form.clone()), true))? else {
        panic!("expected a verified draft")
    };
    assert!(review.contains("pat@example.org") && review.contains("copy@example.org"));
    assert_eq!(review.matches("Ada Example").count(), 1);
    assert!(review.find("Hej").unwrap() < review.find("Ada Example").unwrap());
    assert_eq!(
        s.page()?
            .evaluate("document.querySelector('#Signature strong').innerText")?,
        "Ada Example"
    );
    assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    s.perform(Request::ConfirmSend)?;
    assert_eq!(s.page()?.evaluate("document.title")?, "submitted");
    s.list(Folder::Inbox, String::new(), None, None)?;
    s.list(Folder::Snoozed, String::new(), None, None)?;
    form.omit_signature = true;
    form.text.push_str("\n\nLocal signature");
    let Reply::Review(review) = s.perform(Request::Write(Box::new(form.clone()), true))? else {
        panic!("expected a verified draft with a local signature")
    };
    assert!(!review.contains("Ada Example") && review.contains("Local signature"));
    s.page()?.evaluate(r#"document.querySelector("section").insertAdjacentHTML("beforeend", '<div data-attachment-id="new">unexpected.txt</div>')"#)?;
    assert!(s.perform(Request::ConfirmSend).is_err());
    assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    for change in [
        r#"document.querySelector('[role=combobox]').insertAdjacentHTML('beforebegin','<span role="listitem">Unresolved</span>')"#,
        r#"document.getElementById("O365_MeFlexPane_ButtonID").title = "Other""#,
        r#"document.querySelector('section').insertAdjacentHTML('afterbegin','<button id="MSG_1_FROM">Från: other@example.org</button>')"#,
    ] {
        let Reply::Review(_) = s.perform(Request::Write(Box::new(form.clone()), true))? else {
            panic!("expected review before a change")
        };
        s.page()?.evaluate(change)?;
        let Err(error) = s.perform(Request::ConfirmSend) else {
            panic!("a changed draft must not be sent")
        };
        assert!(error.to_string().contains("Nothing was sent"));
        assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    }
    s.list(Folder::Snoozed, String::new(), None, None)?;
    s.page()?.evaluate("const option = document.getElementById('people').children[1]; option.after(option.cloneNode(true))")?;
    let Reply::Showing(View::Prepared(_)) =
        s.perform(Request::Write(Box::new(form.clone()), true))?
    else {
        panic!("ambiguous matches require manual review")
    };
    assert_eq!(
        s.page()?
            .evaluate("document.querySelector('#submit').disabled")?,
        true
    );
    assert!(s.perform(Request::ConfirmSend).is_err());
    s.perform(Request::Back)?;
    s.list(Folder::Snoozed, String::new(), None, None)?;
    s.page()?.evaluate("window.unresolved = true")?;
    let Reply::Showing(View::Prepared(_)) = s.perform(Request::Write(Box::new(form), true))? else {
        panic!("unresolved recipient should require manual review")
    };
    assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    assert_eq!(
        s.page()?
            .evaluate("document.querySelector('[role=textbox]').innerText.includes('Hej')")?,
        true
    );
    assert!(s.perform(Request::ConfirmSend).is_err());
    s.perform(Request::Back)?;
    assert!(s.perform(Request::ConfirmSend).is_err());
    assert_eq!(s.page()?.evaluate("document.title")?, "Compose test");
    s.list(Folder::Inbox, String::new(), None, None)?;
    Ok(())
}

fn calendar_actions(s: &mut OutlookSession, date: NaiveDate) -> Result<()> {
    use crate::{
        calendar::{EventForm, Repeat},
        view::EventAction,
    };
    let mut form = EventForm::new(date);
    form.title = "Planering".into();
    form.attendees = "ada@example.org".into();
    form.location = "Rum 1".into();
    form.teams = true;
    form.repeat = Repeat::Weekly;
    form.notes = "Upcoming work".into();
    form.scheduling = true;
    let Reply::Showing(View::ReviewEvent(_)) = s.perform(Request::SaveEvent(form))? else {
        panic!()
    };
    frame(s)?;
    let fields=s.page()?.evaluate(r#"[...document.querySelectorAll('input,textarea')].map(el=>el.type==="checkbox"?el.checked:el.value)"#)?;
    assert_eq!(
        fields,
        json!([
            "Planering",
            "Rum 1",
            "Upcoming work",
            "ada@example.org",
            true
        ])
    );
    assert_eq!(
        s.page()?
            .evaluate("document.querySelectorAll('[aria-pressed=true]').length")?,
        2
    );
    assert_eq!(
        s.page()?
            .evaluate("location.href.includes('ada') || location.href.includes('Planering')")?,
        false
    );
    assert_eq!(s.page()?.evaluate("document.title")?, "");
    s.perform(Request::Back)?;
    s.perform(Request::Show(View::Calendars))?;
    frame(s)?;
    s.perform(Request::Back)?;
    for action in [EventAction::Open, EventAction::Remove, EventAction::Edit] {
        let Reply::Week(_, events) = s.perform(Request::Week(date))? else {
            panic!()
        };
        let appointment = &events[1];
        if action == EventAction::Edit {
            let form = EventForm::moved(appointment, date.succ_opt().unwrap(), 660)?;
            s.perform(Request::SaveEvent(form))?;
            assert_eq!(
                s.page()?.evaluate(
                    r#"[...document.querySelectorAll("form input")].map(el=>el.value)"#
                )?,
                json!([
                    "Standup",
                    date.succ_opt().unwrap().to_string(),
                    "11:00",
                    date.succ_opt().unwrap().to_string(),
                    "11:45"
                ])
            );
        } else {
            s.perform(Request::Show(View::Appointment {
                date,
                id: appointment.id.clone(),
                action,
            }))?;
            assert_eq!(
                s.page()?
                    .evaluate("document.getElementById('actions').hidden")?,
                false
            );
            if action == EventAction::Remove {
                assert_eq!(
                    s.page()?.evaluate("document.activeElement.innerText")?,
                    "Delete"
                );
            }
        }
        frame(s)?;
        assert_eq!(s.page()?.evaluate("document.title")?, "");
        s.perform(Request::Back)?;
    }
    Ok(())
}
