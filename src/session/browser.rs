use super::*;
use std::fs::{self, File};
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub(super) fn root() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "Max-Gulda", "Rusty Outlook")
        .context("Could not locate your application data folder.")?;
    Ok(dirs.data_local_dir().join("sign-in"))
}

pub(super) fn saved_path(id: &str) -> Result<PathBuf> {
    ensure!(
        id.len() == 24 && id.bytes().all(|c| c.is_ascii_alphanumeric()),
        "Invalid saved browser profile."
    );
    Ok(root()?.join(id))
}

fn lock(dir: &Path) -> Result<File> {
    ensure!(dir.symlink_metadata()?.is_dir(), "Invalid browser profile.");
    let handle = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("outlook.lock"))?;
    handle.try_lock().context(
        "Another window is using this browser profile. Try again when sign-in finishes.",
    )?;
    Ok(handle)
}

pub(super) fn remove(id: &str) -> Result<()> {
    let dir = saved_path(id)?;
    if dir.try_exists()? {
        let _lock = lock(&dir)?;
        fs::remove_dir_all(dir).context("Could not remove Rusty Outlook’s browser profile.")?;
    }
    Ok(())
}

pub(super) struct Profile {
    pub dir: PathBuf,
    _guard: File,
    pub pending: Option<tempfile::TempDir>,
}

pub(super) fn profile(settings: &mut Settings, restore: bool) -> Result<Profile> {
    let mut pending_profile = None;
    let dir = if restore {
        saved_path(
            settings
                .profile_id
                .as_deref()
                .context("Sign in to continue.")?,
        )?
    } else {
        settings.profile_id = None;
        let mut builder = tempfile::Builder::new();
        builder.prefix("").rand_bytes(24);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let profile = if settings.remember {
            let root = root()?;
            fs::create_dir_all(&root)?;
            builder.tempdir_in(root)?
        } else {
            builder.tempdir()?
        };
        let dir = profile.path().to_owned();
        if settings.remember {
            settings.profile_id = Some(dir.file_name().unwrap().to_string_lossy().into_owned());
        }
        pending_profile = Some(profile);
        dir
    };
    let guard = lock(&dir)
        .context("Could not use the sign-in profile. Sign in again or forget the saved sign-in.")?;
    Ok(Profile {
        dir,
        _guard: guard,
        pending: pending_profile,
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn browsers() -> Vec<PathBuf> {
    [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
        "brave",
        "vivaldi",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

#[cfg(target_os = "macos")]
fn browsers() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(base) = directories::BaseDirs::new() {
        roots.push(base.home_dir().join("Applications"));
    }
    let mut browsers = Vec::new();
    for (app, binary) in [
        ("Google Chrome", "Google Chrome"),
        ("Chromium", "Chromium"),
        ("Microsoft Edge", "Microsoft Edge"),
        ("Brave Browser", "Brave Browser"),
        ("Vivaldi", "Vivaldi"),
    ] {
        for root in &roots {
            browsers.push(root.join(format!("{app}.app/Contents/MacOS/{binary}")));
        }
    }
    browsers
}

#[cfg(windows)]
fn browsers() -> Vec<PathBuf> {
    let mut browsers = Vec::new();
    for app in [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ] {
        for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(key) {
                browsers.push(PathBuf::from(root).join(app));
            }
        }
    }
    browsers
}

#[cfg(unix)]
fn connect_pipes(
    command: &mut Command,
    input: std::io::PipeReader,
    output: std::io::PipeWriter,
) -> Result<()> {
    use std::os::unix::process::CommandExt;
    command.stdin(input).stdout(output);
    // SAFETY: only async-signal-safe dup2 runs between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::dup2(0, 3) < 0 || libc::dup2(1, 4) < 0 || libc::dup2(2, 1) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(windows)]
fn connect_pipes(
    command: &mut Command,
    input: std::io::PipeReader,
    output: std::io::PipeWriter,
) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    let read = input.as_raw_handle();
    let write = output.as_raw_handle();
    for handle in [read, write] {
        // SAFETY: both pipe ends remain owned by the command through spawn.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    command
        .arg(format!(
            "--remote-debugging-io-pipes={},{}",
            read as usize, write as usize
        ))
        .stdin(input)
        .stdout(output);
    Ok(())
}

pub(super) fn launch(
    dir: &Path,
    hidden: bool,
) -> Result<(Child, std::io::PipeWriter, std::io::PipeReader)> {
    let marker = dir.join("outlook.browser");
    let saved = if marker.try_exists()? {
        Some(fs::read_to_string(&marker)?)
    } else {
        None
    };
    for path in browsers() {
        let name = path.file_stem().unwrap().to_string_lossy();
        if saved.as_ref().is_some_and(|s| s != &name) {
            continue;
        }
        let (input, send) = std::io::pipe()?;
        let (receive, output) = std::io::pipe()?;
        let mut command = Command::new(&path);
        connect_pipes(&mut command, input, output)?;
        let mut profile = std::ffi::OsString::from("--user-data-dir=");
        profile.push(dir);
        command.stderr(Stdio::null()).arg(profile).args([
            "--remote-debugging-pipe",
            "--window-size=1280,950",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-background-mode",
            "--disable-sync",
            if hidden {
                "--headless=new"
            } else {
                "--new-window"
            },
            "about:blank",
        ]);
        let mut child = match command.spawn() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            other => other.context("Could not start the sign-in browser.")?,
        };
        if saved.is_none() {
            if let Err(error) = fs::write(&marker, name.as_bytes()) {
                drop(send);
                close(&mut child);
                return Err(error.into());
            }
        }
        return Ok((child, send, receive));
    }
    bail!("Outlook needs Chrome, Chromium, Edge, Brave or Vivaldi. Install a supported browser and try again.")
}

pub(super) fn close(child: &mut Child) {
    // Once the pipe closes, give Chromium time to flush the profile before reusing it.
    for _ in 0..40 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_paths_and_locks_protect_other_directories() -> Result<()> {
        assert!(saved_path("../outside").is_err());
        assert!(saved_path(&format!("../{}", "x".repeat(21))).is_err());
        let profile = tempfile::tempdir()?;
        let guard = lock(profile.path())?;
        assert!(lock(profile.path()).is_err());
        drop(guard);
        lock(profile.path())?;
        #[cfg(unix)]
        {
            let link = profile.path().join("link");
            std::os::unix::fs::symlink(profile.path(), &link)?;
            assert!(lock(&link).is_err());
        }
        Ok(())
    }
}
