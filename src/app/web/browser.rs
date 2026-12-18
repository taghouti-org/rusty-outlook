use super::{prepare_profile, Account};
use anyhow::{Context, Result};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

fn browser_args(data: &Path, account: Account, calendar: bool) -> Result<Vec<OsString>> {
    let profile = data.join(match account {
        Account::Work => "work-chrome",
        Account::Personal => "personal-chrome",
    });
    prepare_profile(&profile)?;
    let mut directory = OsString::from("--user-data-dir=");
    directory.push(profile);
    let url = if calendar {
        account.calendar()
    } else {
        account.url()
    };
    let mut args = vec![
        directory,
        "--class=rusty-outlook".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        format!("--app={url}").into(),
    ];
    if std::env::var("LIBGL_ALWAYS_SOFTWARE").as_deref() == Ok("1") {
        args.push("--disable-gpu".into());
    }
    Ok(args)
}

// Like Rusty Teams, keep the Microsoft session in an app-specific browser profile.
pub(super) fn open(account: Account, calendar: bool) -> Result<()> {
    let args = browser_args(Account::dirs()?.data_local_dir(), account, calendar)?;
    for browser in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
    ] {
        let error = Command::new(browser).args(&args).exec();
        if !matches!(
            error.kind(),
            ErrorKind::NotFound | ErrorKind::PermissionDenied
        ) {
            return Err(error).context("Could not start the Outlook browser.");
        }
    }
    // No usable Chromium-based browser found. Continue with the built-in view.
    Ok(())
}
