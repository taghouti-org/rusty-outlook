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
        if error.kind() != ErrorKind::NotFound {
            return Err(error).context("Could not start the Outlook browser.");
        }
    }
    // No Chromium-based browser installed. Continue with the built-in view.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_and_calendar_share_a_profile_per_account_type() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Outlook Test");
        let mail = browser_args(&data, Account::Work, false).unwrap();
        let calendar = browser_args(&data, Account::Work, true).unwrap();
        let personal = browser_args(&data, Account::Personal, false).unwrap();
        assert_eq!(mail[0], calendar[0]);
        assert_ne!(mail[0], personal[0]);
        for (args, url) in [
            (mail, Account::Work.url()),
            (calendar, Account::Work.calendar()),
            (personal, Account::Personal.url()),
        ] {
            assert!(args.contains(&OsString::from(format!("--app={url}"))));
            let directory = args[0]
                .to_str()
                .unwrap()
                .strip_prefix("--user-data-dir=")
                .unwrap();
            assert!(Path::new(directory).is_dir() && Path::new(directory).starts_with(&data));
        }
    }
}
