use anyhow::{bail, Result};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::time::{Duration, Instant};

const AUTH: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";

#[derive(Deserialize)]
struct Challenge {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: Option<u64>,
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
}

pub fn sign_in(
    http: &Client, client_id: &str,
    prompt: impl FnOnce(String, String), cancelled: impl Fn() -> bool,
) -> Result<String> {
    let response = http.post(format!("{AUTH}/devicecode"))
        .form(&[("client_id", client_id), ("scope", "https://graph.microsoft.com/Mail.Read")])
        .send()?;
    if !response.status().is_success() {
        bail!("Microsoft could not start sign-in (HTTP {}). Check the client ID and public client settings.", response.status());
    }
    let challenge: Challenge = response.json()?;
    prompt(challenge.verification_uri, challenge.user_code);
    let began = Instant::now();
    let lifetime = Duration::from_secs(challenge.expires_in);
    let mut interval = Duration::from_secs(challenge.interval.unwrap_or(5).max(1));
    while began.elapsed() < lifetime && !cancelled() {
        std::thread::sleep(interval.min(lifetime.saturating_sub(began.elapsed())));
        if cancelled() || began.elapsed() >= lifetime { break; }
        let response = http.post(format!("{AUTH}/token")).form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id), ("device_code", challenge.device_code.as_str()),
        ]).send()?;
        if response.status().is_success() {
            return Ok(response.json::<Token>()?.access_token);
        }
        let error = response.json::<OAuthError>()?.error;
        match error.as_str() {
            "authorization_pending" => (),
            "slow_down" => interval += Duration::from_secs(5),
            "authorization_declined" | "access_denied" => bail!("Sign-in was declined."),
            "expired_token" => break,
            _ => bail!("Microsoft sign-in failed ({error})."),
        }
    }
    bail!("Sign-in ended. Start a new sign-in to try again.")
}
