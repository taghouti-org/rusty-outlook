#[cfg(not(target_os = "linux"))]
mod child;
#[cfg(not(target_os = "linux"))]
pub(super) use child::Page;

#[cfg(target_os = "linux")]
mod gtk_host;
#[cfg(target_os = "linux")]
pub(crate) use gtk_host::run;

use super::Outlook;
use crate::Launch;
use anyhow::{Context as _, Result};
use directories::ProjectDirs;
use eframe::egui;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use wry::{WebContext, WebViewBuilder};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Account {
    Work,
    Personal,
}

impl Account {
    pub(super) fn for_launch(launch: Launch) -> Option<Self> {
        match launch {
            Launch::Work | Launch::WebSmokeTest => Some(Self::Work),
            Launch::Personal => Some(Self::Personal),
            Launch::Normal => Self::saved(),
            _ => None,
        }
    }

    pub fn calendar(self) -> &'static str {
        match self {
            Self::Work => "https://outlook.office.com/calendar/",
            Self::Personal => "https://outlook.live.com/calendar/0/",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Work => "https://outlook.office.com/mail/",
            Self::Personal => "https://outlook.live.com/mail/0/?nlp=1",
        }
    }

    fn dirs() -> Result<ProjectDirs> {
        ProjectDirs::from("com", "Max-Gulda", "Rusty Outlook")
            .context("Could not locate your application data folder.")
    }

    pub fn saved() -> Option<Self> {
        let path = Self::dirs().ok()?.config_dir().join("startup.json");
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn remember(account: Option<Self>) -> Result<()> {
        let dirs = Self::dirs()?;
        let path = dirs.config_dir().join("startup.json");
        std::fs::create_dir_all(dirs.config_dir())?;
        let file = tempfile::NamedTempFile::new_in(dirs.config_dir())?;
        serde_json::to_writer(&file, &account)?;
        file.persist(path)?;
        Ok(())
    }

    pub fn open_in_browser(self) -> Result<()> {
        webbrowser::open(self.url()).context("Could not open Outlook in your default browser.")
    }
}

fn https_host(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url.host_str()?.to_owned())
}

fn allow_navigation(raw: &str) -> bool {
    matches!(raw, "about:blank" | "about:srcdoc")
        || https_host(raw.strip_prefix("blob:").unwrap_or(raw)).is_some()
}

enum Navigation {
    Loading(Option<String>, bool),
    Verified,
}

struct Profile {
    context: WebContext,
    temporary: Option<tempfile::TempDir>,
}

impl Profile {
    fn new(smoke: bool) -> Result<Self> {
        let temporary = if smoke {
            Some(tempfile::tempdir()?)
        } else {
            None
        };
        let directory = match &temporary {
            Some(dir) => dir.path().to_path_buf(),
            None => Account::dirs()?.data_local_dir().join("WebProfile"),
        };
        std::fs::create_dir_all(&directory)?;

        Ok(Self {
            context: WebContext::new(Some(directory)),
            temporary,
        })
    }

    fn builder(
        &mut self,
        account: Account,
        emit: impl Fn(Navigation) + 'static,
    ) -> WebViewBuilder<'_> {
        let emit = Rc::new(emit);
        let changes = emit.clone();
        let checking = self.temporary.is_some();
        let online = if checking {
            match std::env::var("RUSTY_OUTLOOK_SMOKE_SITE").as_deref() {
                Ok("work") => Some(Account::Work),
                Ok("personal") => Some(Account::Personal),
                _ => None,
            }
        } else {
            None
        };
        // Keep only the host for the native toolbar. The website owns its sign-in
        // flow and session. No scripts or native message bridge run on Outlook.
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_focused(true)
            .with_incognito(checking)
            .with_devtools(false)
            .with_hotkeys_zoom(true)
            .with_on_page_load_handler(move |event, url| {
                let loading = matches!(event, wry::PageLoadEvent::Started);
                let host = https_host(&url);
                if online.is_some()
                    && !loading
                    && matches!(
                        host.as_deref(),
                        Some("login.microsoftonline.com" | "login.live.com")
                    )
                {
                    changes(Navigation::Verified);
                }
                changes(Navigation::Loading(host, loading));
            });
        if checking && online.is_none() {
            builder.with_document_title_changed_handler(move |title| {
                if title == "Rusty Outlook engine ready" {
                    emit(Navigation::Verified);
                }
            }).with_html(r#"<!doctype html><meta charset="utf-8"><h1>Outlook view</h1>
                <script>window.onload = () => { document.title = 'Rusty Outlook engine ready' }</script>"#)
        } else {
            builder
                .with_navigation_handler(|url| allow_navigation(&url))
                .with_new_window_req_handler(|url, _| {
                    if allow_navigation(&url) {
                        wry::NewWindowResponse::Allow
                    } else {
                        wry::NewWindowResponse::Deny
                    }
                })
                .with_url(online.unwrap_or(account).url())
        }
    }
}

impl Outlook {
    pub(super) fn open_web(&mut self, account: Account, ctx: &egui::Context) {
        self.error = None;
        if Account::remember(self.reopen_web.then_some(account)).is_err() {
            self.tell("Could not remember the startup page.");
        }
        #[cfg(target_os = "linux")]
        {
            gtk_host::request(account);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.web = Some(Page::new(account, false));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_fixed_outlook_origins_are_start_pages() {
        assert_eq!(
            https_host(Account::Work.url()).as_deref(),
            Some("outlook.office.com")
        );
        assert_eq!(
            https_host(Account::Personal.url()).as_deref(),
            Some("outlook.live.com")
        );
    }
    #[test]
    fn navigation_allows_secure_federated_sign_in_and_rejects_local_files() {
        assert!(allow_navigation("https://login.microsoftonline.com/"));
        assert!(allow_navigation("https://sso.example.org/idp"));
        assert!(!allow_navigation("file:///private"));
        assert!(!allow_navigation("javascript:void(0)"));
        assert!(!allow_navigation("http://example.org"));
        assert!(!allow_navigation("https://example.org@other.example.org"));
        assert!(!allow_navigation("blob:file:///log"));
    }
}
