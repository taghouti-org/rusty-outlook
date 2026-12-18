#[cfg(not(target_os = "linux"))]
mod child;
#[cfg(not(target_os = "linux"))]
pub(super) use child::Page;

#[cfg(target_os = "linux")]
mod browser;
#[cfg(target_os = "linux")]
mod gtk_host;
#[cfg(target_os = "linux")]
pub(crate) use gtk_host::{finish_closing, run};

use super::Outlook;
use crate::Launch;
use anyhow::{Context as _, Result};
use directories::ProjectDirs;
use eframe::egui;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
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
            #[cfg(target_os = "linux")]
            Launch::Calendar | Launch::Embedded => Some(Self::saved().unwrap_or(Self::Work)),
            Launch::Normal => Self::saved(),
            _ => None,
        }
    }

    pub fn calendar(self) -> &'static str {
        match self {
            Self::Work => "https://outlook.office.com/calendar/",
            Self::Personal => "https://outlook.live.com/calendar/0/?nlp=1",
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
        Self::save_choice(dirs.config_dir(), account)
    }

    fn save_choice(folder: &Path, account: Option<Self>) -> Result<()> {
        std::fs::create_dir_all(folder)?;
        let file = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&file, &account)?;
        file.persist(folder.join("startup.json"))?;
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

// Never silently save a web attachment at a path chosen by the website.
fn download_destination(suggestion: &str) -> Option<PathBuf> {
    let mut chooser = rfd::FileDialog::new()
        .set_title("Save Outlook download")
        .set_file_name(crate::mail::download_name(suggestion));
    if let Some(dirs) = directories::UserDirs::new() {
        if let Some(folder) = dirs.download_dir().filter(|dir| dir.is_dir()) {
            chooser = chooser.set_directory(folder);
        }
    }
    let destination = chooser.save_file()?;
    if !destination.is_absolute() || destination.symlink_metadata().is_ok() {
        rfd::MessageDialog::new()
            .set_title("Download canceled")
            .set_description("To keep your existing files, choose an unused filename.")
            .set_level(rfd::MessageLevel::Warning)
            .show();
        return None;
    }
    Some(destination)
}

fn select_download(path: &mut PathBuf) -> bool {
    let suggestion = path.to_string_lossy().into_owned();
    // Keep the modal Windows dialog out of WebView2's event loop.
    #[cfg(windows)]
    let selected = std::thread::Builder::new()
        .spawn(move || download_destination(&suggestion))
        .ok()
        .and_then(|t| t.join().ok())
        .flatten();
    #[cfg(not(windows))]
    let selected = download_destination(&suggestion);
    if let Some(chosen) = selected {
        *path = chosen;
        return true;
    }
    false
}

enum Navigation {
    Loading(Option<String>, bool),
    Verified,
}

struct Profile {
    context: WebContext,
    temporary: Option<tempfile::TempDir>,
}

fn prepare_profile(path: &Path) -> Result<()> {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        folder.mode(0o700);
    }
    folder.create(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        anyhow::ensure!(
            path.symlink_metadata()?.is_dir(),
            "The Outlook profile must be a directory."
        );
        // Existing profiles may have been created with a more permissive umask.
        std::fs::File::open(path)?.set_permissions(std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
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
        prepare_profile(&directory)?;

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
                // This redirect checks Linux browser support before sign-in. /mail/ skips it.
                Ok("work") if cfg!(target_os = "linux") => Some("https://outlook.office.com/owa/"),
                Ok("work") => Some(Account::Work.url()),
                Ok("personal") => Some(Account::Personal.url()),
                Ok("work-calendar") => Some(Account::Work.calendar()),
                Ok("personal-calendar") => Some(Account::Personal.calendar()),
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
            .with_download_started_handler(move |_, path| !checking && select_download(path))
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
                .with_new_window_req_handler(new_window)
                .with_url(online.unwrap_or_else(|| account.url()))
        }
    }
}

fn new_window(url: String, _features: wry::NewWindowFeatures) -> wry::NewWindowResponse {
    if !allow_navigation(&url) {
        return wry::NewWindowResponse::Deny;
    }
    #[cfg(target_os = "linux")]
    return gtk_host::popup(&_features.opener.webview)
        .map(|webview| wry::NewWindowResponse::Create { webview })
        .unwrap_or(wry::NewWindowResponse::Deny);
    #[cfg(not(target_os = "linux"))]
    return wry::NewWindowResponse::Allow;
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
    fn start_screen_stores_only_the_account_type_and_can_clear_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("startup.json");
        for (choice, expected) in [
            (Some(Account::Work), r#""Work""#),
            (Some(Account::Personal), r#""Personal""#),
            (None, "null"),
        ] {
            Account::save_choice(dir.path(), choice).unwrap();
            let contents = std::fs::read_to_string(&file).unwrap();
            assert_eq!(contents, expected);
            assert!(serde_json::from_str::<Option<Account>>(&contents).unwrap() == choice);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_web_profile_is_private_to_the_user() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("profile");
        prepare_profile(&folder).unwrap();
        assert_eq!(
            folder.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        prepare_profile(&folder).unwrap();
        assert_eq!(
            folder.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        let redirected = dir.path().join("symlink");
        symlink(&folder, &redirected).unwrap();
        assert!(prepare_profile(&redirected).is_err());
    }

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
