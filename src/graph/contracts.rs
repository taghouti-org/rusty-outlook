use super::*;
use crate::mail::Upload;
use std::sync::Arc;
use std::time::Duration;
use tiny_http::{Response as TestResponse, Server};

struct Exchange {
    method: String,
    url: Url,
    body: Value,
    prefer: Option<String>,
    if_match: Option<String>,
}

// Only the test client can change Graph's base URL. No mailbox or credentials are required.
fn exercise(responses: Vec<(u16, Value)>, run: impl FnOnce(Graph<'_>)) -> Vec<Exchange> {
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = Url::parse(&format!("http://{}/v1.0/me", server.server_addr())).unwrap();
    let handle = std::thread::spawn(move || {
        let mut calls = Vec::new();
        for (status, data) in responses {
            let mut request = server
                .recv_timeout(Duration::from_secs(8))
                .unwrap()
                .expect("expected Graph request");
            let mut raw = Vec::new();
            request.as_reader().read_to_end(&mut raw).unwrap();
            let header = |key: &'static str| {
                request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv(key))
                    .map(|h| h.value.as_str().to_owned())
            };
            assert_eq!(header("Authorization").as_deref(), Some("Bearer test-only"));
            calls.push(Exchange {
                method: request.method().to_string(),
                url: Url::parse(&format!("http://localhost{}", request.url())).unwrap(),
                body: if raw.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(&raw).unwrap()
                },
                prefer: header("Prefer"),
                if_match: header("If-Match"),
            });
            let body = if data.is_null() {
                Vec::new()
            } else {
                serde_json::to_vec(&data).unwrap()
            };
            request
                .respond(TestResponse::from_data(body).with_status_code(status))
                .unwrap();
        }
        calls
    });
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    run(Graph {
        http: &client,
        token: "test-only",
        base,
    });
    handle.join().unwrap()
}

#[test]
fn list_open_and_download_a_message() {
    let calls = exercise(
        vec![
            (
                200,
                json!({"value":[{"id":"a/b=","subject":null,"from":{"emailAddress":{"address":"sam@example.org"}},
            "receivedDateTime":"2026-07-29T13:45:00Z","isRead":false,"hasAttachments":true}],
            "@odata.nextLink":"https://graph.microsoft.com/v1.0/me/mailFolders/inbox/messages?$skip=40"}),
            ),
            (
                200,
                json!({"body":{"contentType":"text","content":"Lunch?"},"hasAttachments":true}),
            ),
            (
                200,
                json!({"value":[{"id":"file 1","name":"abc.txt","size":9,"@odata.type":"#microsoft.graph.fileAttachment"}]}),
            ),
            (200, json!("example")),
        ],
        |graph| {
            let Reply::Messages(page, false) =
                graph.list(Folder::Inbox, String::new(), None).unwrap()
            else {
                panic!()
            };
            assert_eq!(page.items[0].title(), "(No subject)");
            assert_eq!(page.items[0].sender(), "sam@example.org");
            assert!(page.next.unwrap().ends_with("$skip=40"));
            let Reply::Opened(detail) = graph.detail(page.items[0].id.clone()).unwrap() else {
                panic!()
            };
            assert_eq!(detail.text, "Lunch?");
            assert!(detail.attachments[0].downloadable());
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("download");
            graph
                .perform(Request::Download {
                    message: detail.id,
                    file: detail.attachments[0].id.clone(),
                    path: path.clone(),
                })
                .unwrap();
            assert_eq!(std::fs::read(path).unwrap(), b"\"example\"");
        },
    );
    assert_eq!(calls[0].url.path(), "/v1.0/me/mailFolders/inbox/messages");
    assert_eq!(calls[1].url.path(), "/v1.0/me/messages/a%2Fb=");
    assert_eq!(
        calls[1].prefer.as_deref(),
        Some("outlook.body-content-type=\"text\"")
    );
    assert_eq!(
        calls[3].url.path(),
        "/v1.0/me/messages/a%2Fb=/attachments/file%201/$value"
    );
}

#[test]
fn preserves_thread_semantics_and_encodes_files() {
    let calls = exercise(vec![(202, Value::Null); 3], |graph| {
        let mut form = Compose {
            to: "a@example.org, b@example.org".into(),
            subject: "Test".into(),
            text: "Hello".into(),
            bcc: "private@example.org".into(),
            files: vec![Upload {
                name: "hello.txt".into(),
                data: Arc::from(&b"hi"[..]),
            }],
            ..Default::default()
        };
        graph.write(&form, true).unwrap();
        form.files.clear();
        form.kind = ComposeKind::Reply("m".into());
        form.cc = "copy@example.org".into();
        graph.write(&form, true).unwrap();
        form.kind = ComposeKind::Forward("m".into());
        graph.write(&form, true).unwrap();
    });
    assert_eq!(calls[0].url.path(), "/v1.0/me/sendMail");
    assert_eq!(
        calls[0].body["message"]["attachments"][0]["contentBytes"],
        "aGk="
    );
    assert_eq!(
        calls[0].body["message"]["toRecipients"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        calls[0].body["message"]["bccRecipients"][0]["emailAddress"]["address"],
        "private@example.org"
    );
    assert_eq!(calls[1].url.path(), "/v1.0/me/messages/m/reply");
    assert!(calls[1].body["message"].get("toRecipients").is_none());
    assert_eq!(
        calls[1].body["message"]["ccRecipients"][0]["emailAddress"]["address"],
        "copy@example.org"
    );
    assert_eq!(calls[1].body["comment"], "Hello");
    assert_eq!(calls[2].url.path(), "/v1.0/me/messages/m/forward");
    assert!(calls[2].body["message"].get("body").is_none());
    assert_eq!(
        calls[2].body["message"]["toRecipients"][1]["emailAddress"]["address"],
        "b@example.org"
    );
}

#[test]
fn a_stale_draft_is_never_sent_and_a_fresh_one_keeps_its_id() {
    let calls = exercise(
        vec![
            (412, json!({"error":{"code":"ErrorIrresolvableConflict"}})),
            (200, json!({})),
            (202, Value::Null),
        ],
        |graph| {
            let draft = |version: &str| {
                let message = serde_json::from_value(json!({
                    "id": "draft", "isDraft": true, "@odata.etag": version,
                    "subject": "Hello", "toRecipients": [{"emailAddress":{"address":"sam@example.org"}}]
                })).unwrap();
                Compose::edit(&message, &Detail::default())
            };
            let error = graph.write(&draft(r#"W/"old""#), true).err().unwrap();
            assert!(format!("{error:#}").contains("changed"));
            graph.write(&draft(r#"W/"new""#), true).unwrap();
        },
    );
    assert_eq!(calls[0].method, "PATCH");
    assert_eq!(calls[0].if_match.as_deref(), Some(r#"W/"old""#));
    assert_eq!(calls[1].method, "PATCH");
    assert_eq!(calls[1].if_match.as_deref(), Some(r#"W/"new""#));
    assert_eq!(calls[2].url.path(), "/v1.0/me/messages/draft/send");
    assert_eq!(calls[2].method, "POST");
    assert!(calls[2].if_match.is_none());
}

#[test]
fn missing_item_versions_cannot_bypass_the_edit_check() {
    exercise(vec![], |graph| {
        for etag in [None, Some(String::new()), Some("*".into())] {
            let item = ItemVersion {
                id: "original".into(),
                etag,
            };
            assert!(graph.versioned(Method::PATCH, "messages", &item).is_err());
            assert!(graph.versioned(Method::DELETE, "events", &item).is_err());
        }
    });
}

#[test]
fn archive_and_trash_are_reversible_moves() {
    let calls = exercise(vec![(201, json!({})); 3], |graph| {
        for to in [Folder::Archive, Folder::Trash, Folder::Inbox] {
            graph.change("abc".into(), Change::Move(to)).unwrap();
        }
    });
    for (call, folder) in calls.iter().zip(["archive", "deleteditems", "inbox"]) {
        assert_eq!(call.method, "POST");
        assert_eq!(call.url.path(), "/v1.0/me/messages/abc/move");
        assert_eq!(call.body["destinationId"], folder);
    }
}

#[test]
fn read_and_flag_changes_only_update_the_requested_properties() {
    let calls = exercise(vec![(200, json!({})); 4], |graph| {
        for change in [
            Change::Read(true),
            Change::Read(false),
            Change::Flag(true),
            Change::Flag(false),
        ] {
            graph.change("abc".into(), change).unwrap();
        }
    });
    assert!(calls
        .iter()
        .all(|c| c.method == "PATCH" && c.url.path() == "/v1.0/me/messages/abc"));
    assert_eq!(calls[0].body, json!({"isRead":true}));
    assert_eq!(calls[1].body, json!({"isRead":false}));
    assert_eq!(calls[2].body, json!({"flag":{"flagStatus":"flagged"}}));
    assert_eq!(calls[3].body, json!({"flag":{"flagStatus":"notFlagged"}}));
}

#[test]
fn calendar_list_hides_cancellations_and_only_edits_personal_events() {
    let personal = json!({
        "id":"work","subject":"Focus","isCancelled":false,"isOrganizer":true,
        "@odata.etag": r#"W/"calendar""#,
        "isAllDay":false,"type":"singleInstance","attendees":[],
        "location":{"displayName":"Desk"},"bodyPreview":"Only the start...",
        "start":{"dateTime":"2026-12-17T13:00:00.0000000","timeZone":"UTC"},
        "end":{"dateTime":"2026-12-17T14:00:00.0000000","timeZone":"UTC"}
    });
    let mut meeting = personal.clone();
    meeting["id"] = json!("meeting");
    meeting["attendees"] = json!([{"emailAddress":{"address":"a@example.org"},"type":"required"}]);
    let mut cancelled = personal.clone();
    cancelled["isCancelled"] = json!(true);
    cancelled["id"] = json!("cancelled");
    let date = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
    let calls = exercise(
        vec![
            (200, json!({"value":[meeting,cancelled,personal]})),
            (200, json!({})),
            (204, Value::Null),
        ],
        |graph| {
            let Reply::Week(selected, events) = graph.week(date).unwrap() else {
                panic!()
            };
            assert_eq!(selected, date);
            assert_eq!(events.len(), 2);
            assert!(!events.iter().find(|e| e.id == "meeting").unwrap().personal);
            let item = events.iter().find(|e| e.id == "work").unwrap();
            assert!(item.personal);
            let mut edit = EventForm::edit(item);
            edit.location = "Studio".into();
            graph.save_event(edit).unwrap();
            graph.perform(Request::RemoveEvent(item.version())).unwrap();
        },
    );
    assert_eq!(calls[1].url.path(), "/v1.0/me/events/work");
    assert_eq!(calls[1].method, "PATCH");
    assert_eq!(calls[1].if_match.as_deref(), Some(r#"W/"calendar""#));
    assert_eq!(calls[1].body["location"]["displayName"], "Studio");
    assert!(calls[1].body.get("body").is_none());
    assert!(calls[1].body.get("transactionId").is_none());
    assert_eq!(calls[2].method, "DELETE");
    assert_eq!(calls[2].if_match.as_deref(), Some(r#"W/"calendar""#));
    assert_eq!(calls[2].url.path(), "/v1.0/me/events/work");
}

#[test]
fn calendar_sends_utc_and_keeps_transaction_id_across_retries() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
    let mut form = EventForm::new(date).unwrap();
    form.title = "Planning".into();
    let calls = exercise(
        vec![
            (503, json!({})),
            (201, json!({})),
            (200, json!({"value":[]})),
        ],
        |graph| {
            assert!(graph.save_event(form.clone()).is_err());
            graph.save_event(form).unwrap();
            graph.week(crate::calendar::monday(date)).unwrap();
        },
    );
    assert_eq!(
        calls[0].body["transactionId"],
        calls[1].body["transactionId"]
    );
    assert_eq!(calls[1].body["start"]["timeZone"], "UTC");
    assert_eq!(calls[2].url.path(), "/v1.0/me/calendarView");
    assert!(calls[2]
        .url
        .query_pairs()
        .any(|(k, v)| k == "startDateTime" && v.ends_with('Z')));
}
