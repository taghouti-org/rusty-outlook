//! Looks for newer releases on GitHub. The Debian package downloads and verifies them, then
//! installs after a click. Other Linux copies open the release page, as in Rusty Teams.

use crate::text::t;
use anyhow::{ensure, Context as _, Result};
use directories::ProjectDirs;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const RELEASES: &str = "https://github.com/taghouti-org/rusty-outlook/releases";
const LATEST: &str = "https://api.github.com/repos/taghouti-org/rusty-outlook/releases/latest";
const BINARY: &str = "/usr/bin/rusty-outlook";
const PERIOD: Duration = Duration::from_secs(6 * 3600);
const LARGEST: u64 = 200_000_000;

/// Set when the app should start again after it has closed.
static RESTART: AtomicBool = AtomicBool::new(false);

pub fn restart_after_exit(restart: bool) {
    RESTART.store(restart, Ordering::Relaxed);
}

/// Replaces this process with the installed version. The profile lock closes with it.
pub fn restart_if_asked() {
    #[cfg(target_os = "linux")]
    if RESTART.load(Ordering::Relaxed) {
        use std::os::unix::process::CommandExt;
        let error = Command::new(BINARY).exec();
        eprintln!("Could not restart: {error}");
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Install {
    Deb,
    Copy,
    /// Development builds, Flatpak and systems without published packages.
    Unmanaged,
}

fn install() -> Install {
    if !cfg!(target_os = "linux") || std::env::var_os("FLATPAK_ID").is_some() {
        return Install::Unmanaged;
    }
    match std::env::current_exe() {
        Ok(path)
            if path == Path::new(BINARY)
                && Path::new("/var/lib/dpkg/info/rusty-outlook.list").exists() =>
        {
            Install::Deb
        }
        Ok(path) if !path.components().any(|part| part.as_os_str() == "target") => Install::Copy,
        _ => Install::Unmanaged,
    }
}

type Version = [u32; 3];

fn version(text: &str) -> Option<Version> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let version = [(); 3].map(|()| parts.next().and_then(|part| part.parse().ok()));
    match (version, parts.next()) {
        ([Some(a), Some(b), Some(c)], None) => Some([a, b, c]),
        _ => None,
    }
}

fn name([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Package {
    url: String,
    size: u64,
    sha256: String,
}

fn package(release: &Release) -> Result<Package> {
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    let wanted = format!("rusty-outlook_{arch}.deb");
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == wanted)
        .context("The release has no package for this computer.")?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("The release has no checksum.")?;
    ensure!(asset.size <= LARGEST, "The release is too large.");
    Ok(Package {
        // Built here, so a release can't point the download anywhere else.
        url: format!("{RELEASES}/download/{}/{wanted}", release.tag_name),
        size: asset.size,
        sha256: sha256.to_ascii_lowercase(),
    })
}

fn curl(url: &str, seconds: u32) -> Command {
    let mut command = Command::new("curl");
    command
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
        ])
        .args(["--retry", "2", "-A", "rusty-outlook"])
        .args(["--max-filesize", &LARGEST.to_string()])
        .args(["--max-time", &seconds.to_string(), url])
        .stdin(Stdio::null());
    command
}

fn verify(path: &Path, package: &Package) -> Result<()> {
    ensure!(
        path.metadata()?.len() == package.size,
        "The download is incomplete."
    );
    let output = Command::new("sha256sum").arg("--").arg(path).output()?;
    let sum = String::from_utf8_lossy(&output.stdout);
    ensure!(
        output.status.success() && sum.split_whitespace().next() == Some(&package.sha256),
        "The download does not match its checksum."
    );
    Ok(())
}

fn download(dir: &Path, version: Version, package: &Package) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("rusty-outlook-{}.deb", name(version)));
    if verify(&path, package).is_ok() {
        return Ok(path);
    }
    // Only this module writes here. Drop packages from earlier updates.
    for entry in std::fs::read_dir(dir)?.flatten() {
        let file = entry.file_name();
        let file = file.to_string_lossy();
        if file.starts_with("rusty-outlook-") && file.contains(".deb") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let partial = path.with_extension("deb.part");
    let status = curl(&package.url, 900).arg("-o").arg(&partial).status()?;
    ensure!(status.success(), "Could not download the update.");
    verify(&partial, package)?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

#[derive(Debug)]
enum State {
    Waiting,
    Checking,
    Current,
    Downloading(Version),
    Ready(Version, PathBuf, Package),
    Installing(Version),
    Installed(Version),
    Page(Version),
    Failed(String),
}

fn check(installed: Version, deb: bool, dir: &Path, progress: impl Fn(State)) -> Result<State> {
    let output = curl(LATEST, 30)
        .args(["-H", "Accept: application/vnd.github+json"])
        .output()
        .context("Install curl to check for updates.")?;
    ensure!(output.status.success(), "Could not reach GitHub.");
    let release: Release = serde_json::from_slice(&output.stdout)?;
    let latest = version(&release.tag_name).context("Unknown release version.")?;
    if latest <= installed {
        return Ok(State::Current);
    }
    if !deb {
        return Ok(State::Page(latest));
    }
    let package = package(&release)?;
    progress(State::Downloading(latest));
    let path = download(dir, latest, &package)?;
    Ok(State::Ready(latest, path, package))
}

/// The system asks for an administrator password in its own window.
fn install_package(path: &Path, package: &Package) -> Result<()> {
    verify(path, package)?;
    let status = Command::new("pkexec")
        .args(["/usr/bin/apt-get", "install", "-y", "--"])
        .arg(path)
        .stdin(Stdio::null())
        .status()
        .context("Install pkexec to update from the app.")?;
    match status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => anyhow::bail!("The update was not authorized."),
        _ => anyhow::bail!("The update could not be installed."),
    }
}

pub enum Action {
    Restart,
    Open(String),
}

pub struct Updater {
    install: Install,
    state: State,
    results: Option<mpsc::Receiver<State>>,
    next: Option<Instant>,
    /// Why the last install attempt stopped.
    problem: Option<String>,
    problems: Option<mpsc::Receiver<String>>,
    dismissed: Option<Version>,
    announced: Option<Version>,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            install: install(),
            state: State::Waiting,
            results: None,
            next: None,
            problem: None,
            problems: None,
            dismissed: None,
            announced: None,
        }
    }
}

impl Updater {
    pub fn supported(&self) -> bool {
        self.install != Install::Unmanaged
    }

    fn spawn(
        &mut self,
        ctx: &eframe::egui::Context,
        work: impl FnOnce(&dyn Fn(State)) + Send + 'static,
    ) {
        let (sender, results) = mpsc::channel();
        self.results = Some(results);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            work(&|state| {
                let _ = sender.send(state);
                ctx.request_repaint();
            })
        });
    }

    pub fn check_now(&mut self, ctx: &eframe::egui::Context) {
        let idle = matches!(
            self.state,
            State::Waiting | State::Current | State::Failed(_) | State::Page(_) | State::Ready(..)
        );
        if !self.supported() || !idle {
            return;
        }
        self.next = Some(Instant::now() + PERIOD);
        self.state = State::Checking;
        self.dismissed = None;
        let deb = self.install == Install::Deb;
        self.spawn(ctx, move |send| {
            let installed = version(env!("CARGO_PKG_VERSION")).unwrap_or_default();
            let result = ProjectDirs::from("com", "Max-Gulda", "Rusty Outlook")
                .context("Could not locate your cache folder.")
                .and_then(|dirs| check(installed, deb, &dirs.cache_dir().join("updates"), send));
            send(result.unwrap_or_else(|error| State::Failed(error.to_string())));
        });
    }

    /// Takes finished work and starts the regular check. Returns true once an install is done.
    pub fn poll(&mut self, ctx: &eframe::egui::Context, automatic: bool) -> bool {
        let mut installed = false;
        while let Some(state) = self.results.as_ref().and_then(|r| r.try_recv().ok()) {
            installed |= matches!(state, State::Installed(_));
            self.state = state;
        }
        if let Some(problem) = self.problems.as_ref().and_then(|p| p.try_recv().ok()) {
            self.problem = Some(problem);
        }
        if automatic && self.supported() {
            let now = Instant::now();
            if self.next.is_none_or(|next| next <= now) {
                self.next = Some(now + PERIOD);
                // A package that is already waiting must not disappear from under the button.
                if !matches!(self.state, State::Ready(..)) {
                    self.check_now(ctx);
                }
            }
            if let Some(next) = self.next {
                ctx.request_repaint_after(next.saturating_duration_since(now));
            }
        }
        installed
    }

    fn start_install(&mut self, ctx: &eframe::egui::Context) {
        let State::Ready(version, ..) = self.state else {
            return;
        };
        let State::Ready(_, path, package) =
            std::mem::replace(&mut self.state, State::Installing(version))
        else {
            return;
        };
        self.problem = None;
        let (failed, problem) = mpsc::channel();
        self.spawn(ctx, move |send| match install_package(&path, &package) {
            Ok(()) => send(State::Installed(version)),
            Err(error) => {
                let _ = failed.send(error.to_string());
                send(State::Ready(version, path, package));
            }
        });
        self.problems = Some(problem);
    }

    /// A message for the desktop, once for each version that is waiting.
    pub fn announce(&mut self) -> Option<String> {
        let (State::Ready(version, ..) | State::Page(version)) = self.state else {
            return None;
        };
        if self.dismissed == Some(version) || self.announced == Some(version) {
            return None;
        }
        self.announced = Some(version);
        Some(self.status())
    }

    pub fn status(&self) -> String {
        match &self.state {
            State::Waiting => String::new(),
            State::Checking => t("Checking for updates…").into(),
            State::Current => t("You have the latest version.").into(),
            State::Downloading(v) => format!("{} {}", t("Downloading version"), name(*v)),
            State::Ready(v, ..) => format!("{} {}", t("Ready to install: version"), name(*v)),
            State::Installing(_) => t("Installing the update…").into(),
            State::Installed(_) => t("Restart to finish the update.").into(),
            State::Page(v) => format!("{} {}", t("Available: version"), name(*v)),
            State::Failed(error) => t(error).into(),
        }
    }

    pub fn banner(&mut self, ctx: &eframe::egui::Context) -> Option<Action> {
        use eframe::egui::{Align, Button, Layout, TopBottomPanel};
        let (State::Ready(version, ..)
        | State::Installing(version)
        | State::Installed(version)
        | State::Page(version)) = self.state
        else {
            return None;
        };
        if self.dismissed == Some(version) {
            return None;
        }
        let mut action = None;
        let mut begin = false;
        TopBottomPanel::bottom("update").show(ctx, |ui| {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.label(self.status());
                if let Some(problem) = &self.problem {
                    ui.colored_label(ui.visuals().error_fg_color, t(problem));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match self.state {
                        State::Installing(_) => {
                            ui.spinner();
                            return;
                        }
                        State::Installed(_) => {
                            if ui.add(Button::new(t("Restart now"))).clicked() {
                                action = Some(Action::Restart);
                            }
                        }
                        State::Page(_) => {
                            if ui.button(t("Open download page")).clicked() {
                                action = Some(Action::Open(format!("{RELEASES}/latest")));
                            }
                        }
                        _ => {
                            begin = ui.button(t("Install and restart")).clicked();
                            if ui.button(t("What’s new")).clicked() {
                                let tag = name(version);
                                action = Some(Action::Open(format!("{RELEASES}/tag/v{tag}")));
                            }
                        }
                    }
                    if ui.button(t("Not now")).clicked() {
                        self.dismissed = Some(version);
                    }
                });
            });
            ui.add_space(4.);
        });
        if begin {
            self.start_install(ctx);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, asset: &str, digest: Option<&str>) -> Release {
        serde_json::from_value(serde_json::json!({
            "tag_name": tag,
            "assets": [{"name": asset, "size": 5, "digest": digest,
                "browser_download_url": "https://example.org/elsewhere.deb"}]
        }))
        .unwrap()
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("v0.10.0") > version("0.9.9"));
        for odd in ["", "v1", "1.2", "1.2.3.4", "1.2.3-beta", "nightly"] {
            assert_eq!(version(odd), None, "{odd}");
        }
        assert!(version(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn a_waiting_version_is_announced_once() {
        let mut updater = Updater {
            state: State::Current,
            ..Default::default()
        };
        assert!(updater.announce().is_none());
        updater.state = State::Page([9, 0, 1]);
        assert!(updater.announce().unwrap().contains("9.0.1"));
        assert!(updater.announce().is_none());
        updater.state = State::Page([9, 0, 2]);
        updater.dismissed = Some([9, 0, 2]);
        assert!(updater.announce().is_none());
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn only_a_checksummed_package_from_this_project_is_used() {
        let hash = "a".repeat(64);
        let digest = format!("sha256:{hash}");
        let deb = "rusty-outlook_amd64.deb";
        assert_eq!(
            package(&release("v1.2.3", deb, Some(&digest))).unwrap(),
            Package {
                url: format!("{RELEASES}/download/v1.2.3/{deb}"),
                size: 5,
                sha256: hash,
            }
        );
        for bad in [None, Some("md5:1234"), Some("sha256:short")] {
            assert!(package(&release("v1.2.3", deb, bad)).is_err());
        }
        assert!(package(&release("v1.2.3", "other.deb", Some(&digest))).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_changed_download_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.deb");
        std::fs::write(&path, "hello").unwrap();
        let mut package = Package {
            url: String::new(),
            size: 5,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".into(),
        };
        verify(&path, &package).unwrap();
        std::fs::write(&path, "hellO").unwrap();
        assert!(verify(&path, &package).is_err());
        assert!(install_package(&path, &package).is_err());
        package.size = 6;
        assert!(verify(&path, &package).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "downloads the latest release from GitHub"]
    fn the_published_release_can_be_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let state = check([0, 0, 1], true, dir.path(), |_| ()).unwrap();
        let State::Ready(version, path, package) = state else {
            panic!("{state:?}")
        };
        verify(&path, &package).unwrap();
        let field = Command::new("dpkg-deb")
            .args(["-f"])
            .arg(&path)
            .arg("Version")
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&field.stdout).trim(), name(version));
        let newest = check([u32::MAX, 0, 0], true, dir.path(), |_| ()).unwrap();
        assert!(matches!(newest, State::Current));
        let copy = check([0, 0, 1], false, dir.path(), |_| ()).unwrap();
        assert!(matches!(copy, State::Page(_)));
    }
}
