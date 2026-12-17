use super::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc;
use tiny_http::{Response, Server};

type Fields = HashMap<String, String>;

fn setup() -> (Server, Client, Settings) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let settings = Settings {
        client_id: "00000000-0000-4000-8000-000000000001".into(),
        ..Default::default()
    };
    (server, client, settings)
}

fn fields(url: &Url) -> Fields {
    url.query_pairs().into_owned().collect()
}

fn respond(server: &Server, path: &str, status: u16, body: Value) -> Fields {
    let mut request = server
        .recv_timeout(Duration::from_secs(7))
        .unwrap()
        .expect("expected identity request");
    assert_eq!(request.url(), path);
    assert_eq!(request.method().as_str(), "POST");
    let mut raw = String::new();
    request.as_reader().read_to_string(&mut raw).unwrap();
    let params = fields(&Url::parse(&format!("http://localhost/?{raw}")).unwrap());
    assert!(!params.contains_key("client_secret"));
    request
        .respond(Response::from_string(body.to_string()).with_status_code(status))
        .unwrap();
    params
}

fn token() -> Value {
    json!({"access_token":"fake-access", "refresh_token":"fake-refresh","expires_in":3600})
}

#[test]
fn browser_sign_in_validates_state_and_proves_possession_of_the_verifier() {
    let (server, http, settings) = setup();
    let identity = Identity {
        http: &http,
        settings: &settings,
        authority: format!("http://{}", server.server_addr()),
    };
    let (tx, rx) = mpsc::channel::<Prompt>();
    let browser = std::thread::spawn(move || {
        let prompt = rx.recv_timeout(Duration::from_secs(6)).unwrap();
        assert!(prompt.code.is_none());
        let url = Url::parse(&prompt.url).unwrap();
        assert_eq!(url.path(), "/authorize");
        let params = fields(&url);
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["scope"], "offline_access User.Read Mail.Read");
        assert!(!params.contains_key("code_verifier"));
        let mut target = Url::parse(&params["redirect_uri"]).unwrap();
        assert_eq!(target.host_str(), Some("localhost"));
        target.set_host(Some("127.0.0.1")).unwrap();
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let wrong = http
            .get(target.clone())
            .query(&[("code", "unused"), ("state", "incorrect")])
            .send()
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 400);
        let right = http
            .get(target)
            .query(&[("code", "test+code"), ("state", params["state"].as_str())])
            .send()
            .unwrap();
        assert_eq!(right.status().as_u16(), 200);
        assert!(!right.text().unwrap().contains("test+code"));
        let post = respond(&server, "/token", 200, token());
        assert_eq!(post["code"], "test+code");
        assert_eq!(post["grant_type"], "authorization_code");
        assert_eq!(post["redirect_uri"], params["redirect_uri"]);
        assert_eq!(post["client_id"], params["client_id"]);
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(post["code_verifier"].as_bytes())),
            params["code_challenge"]
        );
    });
    let started = Instant::now();
    let result = identity.browser_login(
        |p| tx.send(p).unwrap(),
        || started.elapsed() > Duration::from_secs(8),
    );
    browser.join().unwrap();
    assert_eq!(result.unwrap().access_token, "fake-access");
}

#[test]
fn device_code_waits_for_approval_and_never_displays_the_exchange_code() {
    let (server, http, settings) = setup();
    let identity = Identity {
        http: &http,
        settings: &settings,
        authority: format!("http://{}", server.server_addr()),
    };
    let endpoint = std::thread::spawn(move || {
        let initial = respond(
            &server,
            "/devicecode",
            200,
            json!({
                "device_code":"test-device-only",
                "user_code":"USER-CODE",
                "verification_uri":"https://example.org/verify",
                "interval":1,"expires_in":30
            }),
        );
        assert_eq!(initial["scope"], "offline_access User.Read Mail.Read");
        let pending = respond(
            &server,
            "/token",
            400,
            json!({"error":"authorization_pending"}),
        );
        assert_eq!(
            pending["grant_type"],
            "urn:ietf:params:oauth:grant-type:device_code"
        );
        assert_eq!(pending["device_code"], "test-device-only");
        assert_eq!(respond(&server, "/token", 200, token()), pending);
    });
    let tokens = identity
        .device_login(
            |prompt| {
                assert_eq!(prompt.code.as_deref(), Some("USER-CODE"));
                assert_eq!(prompt.url, "https://example.org/verify");
            },
            || false,
        )
        .unwrap();
    endpoint.join().unwrap();
    assert_eq!(tokens.refresh_token.as_deref(), Some("fake-refresh"));
}

#[test]
fn refresh_keeps_the_old_token_only_if_no_replacement_was_issued() {
    let (server, http, mut settings) = setup();
    settings.calendar = true;
    settings.manage_mail = true;
    let identity = Identity {
        http: &http,
        settings: &settings,
        authority: format!("http://{}", server.server_addr()),
    };
    let endpoint = std::thread::spawn(move || {
        let post = respond(
            &server,
            "/token",
            200,
            json!({"access_token":"fresh","expires_in":3600}),
        );
        assert_eq!(post["grant_type"], "refresh_token");
        assert_eq!(post["refresh_token"], "original");
        assert_eq!(
            post["scope"],
            "offline_access User.Read Mail.ReadWrite Mail.Send Calendars.ReadWrite"
        );
        assert_eq!(respond(&server, "/token", 200, token()), post);
    });
    let retained = identity.renew("original".into()).unwrap();
    assert_eq!(retained.refresh_token.as_deref(), Some("original"));
    let rotated = identity.renew(retained.refresh_token.unwrap()).unwrap();
    assert_eq!(rotated.refresh_token.as_deref(), Some("fake-refresh"));
    endpoint.join().unwrap();
}

#[test]
fn validates_the_app_id_and_only_uses_the_microsoft_authority() {
    let mut settings = Settings {
        client_id: " 0a000000-A000-4000-8000-000000000001 ".into(),
        tenant: "Example.org ".into(),
        ..Default::default()
    };
    settings.normalize().unwrap();
    assert_eq!(
        settings.authority(),
        "https://login.microsoftonline.com/example.org/oauth2/v2.0"
    );
    settings.tenant = "example.org/path".into();
    assert!(settings.normalize().is_err());
    settings.tenant.clear();
    settings.client_id = "not-a-client-id".into();
    assert!(settings.normalize().is_err());
}
