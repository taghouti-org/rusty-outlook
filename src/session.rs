use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use directories::ProjectDirs;
use reqwest::{blocking::Client, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[cfg(test)]
mod contracts;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub client_id: String,
    pub tenant: String,
    pub device_code: bool,
    pub manage_mail: bool,
    pub calendar: bool,
    pub remember: bool,
}

impl Settings {
    fn path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("com", "Max-Gulda", "Rusty Outlook")
            .context("Could not locate your configuration folder.")?;
        Ok(dirs.config_dir().join("settings.json"))
    }

    pub fn stored() -> Self {
        Self::path()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn load() -> Self {
        let mut settings = Self::stored();
        if settings.client_id.is_empty() {
            settings.client_id = option_env!("RUSTY_OUTLOOK_DEFAULT_CLIENT_ID")
                .unwrap_or_default()
                .trim()
                .to_owned();
        }
        if let Ok(id) = std::env::var("RUSTY_OUTLOOK_CLIENT_ID") {
            if id.trim() != settings.client_id {
                settings = Self {
                    client_id: id.trim().to_owned(),
                    ..Self::default()
                };
            }
        }
        settings
    }

    fn save(&self) -> Result<()> {
        let path = Self::path()?;
        let directory = path.parent().context("Missing settings directory.")?;
        std::fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.persist(path)?;
        Ok(())
    }

    pub fn normalize(&mut self) -> Result<()> {
        self.client_id = self.client_id.trim().to_ascii_lowercase();
        self.tenant = self.tenant.trim().to_ascii_lowercase();
        ensure!(
            self.client_id.len() == 36
                && self.client_id.bytes().enumerate().all(|(i, c)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                }),
            "Enter the 36-character Application (client) ID from your Entra app registration."
        );
        ensure!(
            self.tenant
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
                && !self.tenant.starts_with('.')
                && !self.tenant.ends_with('.')
                && !self.tenant.contains(".."),
            "Use a tenant ID or domain, or leave it blank."
        );
        Ok(())
    }

    fn authority(&self) -> String {
        let tenant = if self.tenant.is_empty() {
            "common"
        } else {
            &self.tenant
        };
        format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0")
    }

    fn scopes(&self) -> String {
        let mut scopes = vec!["offline_access", "User.Read"];
        if self.manage_mail {
            scopes.extend(["Mail.ReadWrite", "Mail.Send"]);
        } else {
            scopes.push("Mail.Read");
        }
        if self.calendar {
            scopes.push("Calendars.ReadWrite");
        }
        scopes.join(" ")
    }

    fn credential(&self) -> Result<keyring::Entry> {
        let key = format!("{}:{}", self.tenant, self.client_id);
        Ok(keyring::Entry::new("Rusty Outlook", &key)?)
    }

    fn delete_credential(&self) -> Result<()> {
        match self.credential()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn forget(&mut self) -> Result<()> {
        if !self.remember {
            return Ok(());
        }
        self.delete_credential().context(
            "Could not remove the saved sign-in. Unlock your system keyring and try again.",
        )?;
        self.remember = false;
        self.save()
    }
}

pub struct Prompt {
    pub url: String,
    pub code: Option<String>,
}

#[derive(Deserialize)]
struct Challenge {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
}

fn login_failure(code: &str) -> anyhow::Error {
    let hint = match code {
        "authorization_declined" | "access_denied" => "Sign-in was declined.",
        "expired_token" | "invalid_grant" | "interaction_required" => "Please sign in again.",
        "invalid_client" | "unauthorized_client" => {
            "Check the client ID, tenant and desktop authentication settings."
        }
        "invalid_scope" | "consent_required" => {
            "Check the delegated Graph permissions and consent."
        }
        _ => "Check the application registration and your organization’s sign-in policy.",
    };
    anyhow::anyhow!("Microsoft sign-in failed ({code}). {hint}")
}

pub struct Session {
    pub http: Client,
    pub settings: Settings,
    tokens: Tokens,
    saved_token_hash: Option<[u8; 32]>,
    issued: Instant,
    pub warning: Option<String>,
}

fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

// Another window may have signed out or switched mailboxes since we connected.
fn update_saved_login(
    entry: &keyring::Entry,
    expected: [u8; 32],
    replacement: Option<&str>,
) -> Result<bool> {
    match entry.get_password() {
        Ok(current) if token_hash(&current) == expected => (),
        Ok(_) | Err(keyring::Error::NoEntry) => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    match replacement {
        Some(token) if token_hash(token) != expected => entry.set_password(token)?,
        Some(_) => (),
        None => entry.delete_credential()?,
    }
    Ok(true)
}

impl Session {
    pub fn connect(
        mut settings: Settings,
        restore: bool,
        prompt: impl Fn(Prompt),
        cancelled: impl Fn() -> bool,
    ) -> Result<Self> {
        settings.normalize()?;
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let identity = Identity::new(&http, &settings);
        let mut saved_token_hash = None;
        let tokens = if restore {
            ensure!(settings.remember, "Sign in to continue.");
            let refresh = settings
                .credential()?
                .get_password()
                .context("Could not restore the saved sign-in. Please sign in again.")?;
            saved_token_hash = Some(token_hash(&refresh));
            identity.renew(refresh)?
        } else if settings.device_code {
            identity.device_login(prompt, cancelled)?
        } else {
            identity.browser_login(
                |p| {
                    let url = p.url.clone();
                    prompt(p);
                    let _ = webbrowser::open(&url);
                },
                cancelled,
            )?
        };
        Ok(Self {
            http,
            settings,
            tokens,
            saved_token_hash,
            issued: Instant::now(),
            warning: None,
        })
    }

    // Only persist after the UI accepts the connection. Cancelling sign-in drops the session.
    pub fn save(&mut self) {
        if self.saved_token_hash.is_some() {
            self.renew_saved_login();
            return;
        }
        let previous = Settings::stored();
        let same_entry = previous.client_id == self.settings.client_id
            && previous.tenant == self.settings.tenant;
        if previous.remember
            && (!self.settings.remember || !same_entry)
            && previous.delete_credential().is_err()
        {
            self.warning = Some("The previous saved sign-in could not be removed. Unlock the system keyring and use Forget saved sign-in.".into());
            self.settings.remember = false;
            return;
        }
        if self.settings.remember {
            let saved = self.tokens.refresh_token.as_deref().is_some_and(|token| {
                self.settings
                    .credential()
                    .and_then(|entry| Ok(entry.set_password(token)?))
                    .is_ok()
            });
            if saved {
                self.saved_token_hash = self.tokens.refresh_token.as_deref().map(token_hash);
            } else {
                self.settings.remember = false;
                if previous.remember && same_entry {
                    self.warning = Some("The previous sign-in is still saved. Unlock the keyring and use Forget saved sign-in to remove it.".into());
                    return;
                }
                self.warning = Some(
                    "The system keyring is unavailable. This session is in memory only.".into(),
                );
            }
        }
        if self.settings.save().is_err() {
            self.warning = Some("Could not save your settings on this computer.".into());
        }
    }

    fn renew_saved_login(&mut self) {
        let (Some(expected), Some(token)) = (self.saved_token_hash, &self.tokens.refresh_token)
        else {
            return;
        };
        match self
            .settings
            .credential()
            .and_then(|entry| update_saved_login(&entry, expected, Some(token)))
        {
            Ok(true) => self.saved_token_hash = Some(token_hash(token)),
            Ok(false) => {
                self.saved_token_hash = None;
                self.settings.remember = false;
                self.warning = Some(
                    "The saved sign-in changed. This window will keep its session in memory only."
                        .into(),
                );
            }
            Err(_) => {
                self.warning =
                    Some("Could not renew the saved sign-in. Unlock your system keyring.".into())
            }
        }
    }

    pub fn sign_out(&mut self) -> Result<()> {
        if let Some(expected) = self.saved_token_hash {
            let removed = self.settings
                .credential()
                .and_then(|entry| update_saved_login(&entry, expected, None))
                .context(
                    "Could not remove the saved sign-in. Unlock the keyring and use Forget saved sign-in.",
                )?;
            if removed {
                self.saved_token_hash = None;
                self.settings.remember = false;
                self.settings.save()?;
            }
        }
        Ok(())
    }

    pub fn token(&mut self) -> Result<&str> {
        if self.issued.elapsed().as_secs() + 60 >= self.tokens.expires_in {
            let refresh = self
                .tokens
                .refresh_token
                .clone()
                .context("Your session expired. Sign in again.")?;
            self.tokens = Identity::new(&self.http, &self.settings).renew(refresh)?;
            self.issued = Instant::now();
            self.renew_saved_login();
        }
        Ok(&self.tokens.access_token)
    }
}

pub fn random_id() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

struct Identity<'a> {
    http: &'a Client,
    settings: &'a Settings,
    authority: String,
}

impl<'a> Identity<'a> {
    fn new(http: &'a Client, settings: &'a Settings) -> Self {
        Self {
            http,
            settings,
            authority: settings.authority(),
        }
    }

    fn exchange(&self, values: &[(&str, &str)]) -> Result<Tokens> {
        let response = self
            .http
            .post(format!("{}/token", self.authority))
            .form(values)
            .send()?;
        if !response.status().is_success() {
            return Err(login_failure(&response.json::<OAuthError>()?.error));
        }
        Ok(response.json()?)
    }

    fn renew(&self, refresh: String) -> Result<Tokens> {
        let settings = self.settings;
        let mut tokens = self.exchange(&[
            ("grant_type", "refresh_token"),
            ("client_id", &settings.client_id),
            ("refresh_token", &refresh),
            ("scope", &settings.scopes()),
        ])?;
        if tokens.refresh_token.is_none() {
            tokens.refresh_token = Some(refresh);
        }
        Ok(tokens)
    }

    fn device_login(
        &self,
        prompt: impl Fn(Prompt),
        cancelled: impl Fn() -> bool,
    ) -> Result<Tokens> {
        let settings = self.settings;
        let authority = &self.authority;
        let response = self
            .http
            .post(format!("{authority}/devicecode"))
            .form(&[
                ("client_id", &settings.client_id),
                ("scope", &settings.scopes()),
            ])
            .send()?;
        if !response.status().is_success() {
            return Err(login_failure(&response.json::<OAuthError>()?.error));
        }
        let challenge: Challenge = response.json()?;
        prompt(Prompt {
            url: challenge.verification_uri,
            code: Some(challenge.user_code),
        });
        let began = Instant::now();
        let lifetime = Duration::from_secs(challenge.expires_in);
        let mut interval = Duration::from_secs(challenge.interval.unwrap_or(5).max(1));
        while began.elapsed() < lifetime && !cancelled() {
            std::thread::sleep(interval.min(lifetime.saturating_sub(began.elapsed())));
            if cancelled() || began.elapsed() >= lifetime {
                break;
            }
            let response = self
                .http
                .post(format!("{authority}/token"))
                .form(&[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("client_id", settings.client_id.as_str()),
                    ("device_code", challenge.device_code.as_str()),
                ])
                .send()?;
            if response.status().is_success() {
                return Ok(response.json()?);
            }
            let error = response.json::<OAuthError>()?.error;
            match error.as_str() {
                "authorization_pending" => (),
                "slow_down" => interval += Duration::from_secs(5),
                _ => return Err(login_failure(&error)),
            }
        }
        bail!("The sign-in code expired. Start a new sign-in.")
    }

    fn browser_login(
        &self,
        prompt: impl Fn(Prompt),
        cancelled: impl Fn() -> bool,
    ) -> Result<Tokens> {
        let settings = self.settings;
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .context("Could not start browser sign-in. Try device code sign-in.")?;
        let redirect = format!("http://localhost:{}", listener.local_addr()?.port());
        let verifier = random_id()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = random_id()?;
        let mut url = Url::parse(&format!("{}/authorize", self.authority))?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", settings.client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", &redirect),
            ("scope", &settings.scopes()),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ]);
        prompt(Prompt {
            url: url.to_string(),
            code: None,
        });
        let code = await_callback(listener, &state, cancelled)?;
        self.exchange(&[
            ("grant_type", "authorization_code"),
            ("client_id", &settings.client_id),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
        ])
    }
}

fn callback(request_line: &str, state: &str) -> Option<Result<String>> {
    let target = request_line.strip_prefix("GET /?")?.split_once(' ')?.0;
    let url = Url::parse(&format!("http://localhost/?{target}")).ok()?;
    let field = |key| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    if field("state")? != state {
        return None;
    }
    if let Some(error) = field("error") {
        return Some(Err(login_failure(&error)));
    }
    field("code").filter(|code| !code.is_empty()).map(Ok)
}

fn await_callback(
    listener: TcpListener,
    state: &str,
    cancelled: impl Fn() -> bool,
) -> Result<String> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) && !cancelled() {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        if BufReader::new(&stream)
            .take(16_384)
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let result = callback(&line, state);
        let (status, body) = if result.is_some() {
            (
                "200 OK",
                "Return to Rusty Outlook to finish signing in. You can close this tab.",
            )
        } else {
            (
                "400 Bad Request",
                "This request does not match the current sign-in.",
            )
        };
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        if let Some(result) = result {
            return result;
        }
    }
    bail!("Browser sign-in ended. Try again or use a device code.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_window_cannot_replace_or_recreate_a_saved_login() {
        let entry =
            keyring::Entry::new_with_credential(Box::new(keyring::mock::MockCredential::default()));
        entry.set_password("first").unwrap();
        let first = token_hash("first");
        let second = token_hash("second");
        assert!(update_saved_login(&entry, first, Some("second")).unwrap());
        assert!(!update_saved_login(&entry, first, Some("stale")).unwrap());
        assert!(!update_saved_login(&entry, first, None).unwrap());
        assert_eq!(entry.get_password().unwrap(), "second");
        assert!(update_saved_login(&entry, second, None).unwrap());
        assert!(!update_saved_login(&entry, second, Some("stale")).unwrap());
        assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));
    }

    #[test]
    fn loopback_accepts_only_the_expected_response() {
        assert!(callback("GET /?code=bad&state=x HTTP/1.1", "y").is_none());
        assert!(callback("GET /favicon.ico HTTP/1.1", "y").is_none());
        assert_eq!(
            callback("GET /?code=ab%2Bc&state=y HTTP/1.1", "y")
                .unwrap()
                .unwrap(),
            "ab+c"
        );
        assert!(callback("GET /?error=access_denied&state=y HTTP/1.1", "y")
            .unwrap()
            .is_err());
    }

    #[test]
    fn permissions_are_opt_in() {
        let mut settings = Settings::default();
        assert_eq!(settings.scopes(), "offline_access User.Read Mail.Read");
        settings.manage_mail = true;
        assert!(settings.scopes().contains("Mail.ReadWrite Mail.Send"));
        assert!(!settings.scopes().contains("Calendars"));
    }
}
