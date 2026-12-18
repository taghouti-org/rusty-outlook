use std::process::Command;

fn desktop(data: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rusty-outlook"));
    command
        .env("XDG_CONFIG_HOME", data)
        .env("XDG_DATA_HOME", data)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    command
}

#[cfg(target_os = "linux")]
#[test]
fn linux_uses_the_next_available_browser_with_a_private_profile() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("Outlook Test");
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("google-chrome"), "").unwrap();
    let browser = bin.join("chromium");
    fs::write(&browser, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
    fs::set_permissions(&browser, fs::Permissions::from_mode(0o700)).unwrap();

    let launch = |option: &str, url: &str| {
        let output = desktop(&data)
            .arg(option)
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let args = String::from_utf8(output.stdout).unwrap();
        assert!(args.lines().any(|arg| arg == format!("--app={url}")));
        assert!(args.lines().any(|arg| arg == "--class=rusty-outlook"));
        let dir = args
            .lines()
            .find_map(|arg| arg.strip_prefix("--user-data-dir="))
            .unwrap();
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.starts_with(&data) && dir.is_dir());
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        dir
    };
    let work = launch("--work", "https://outlook.office.com/mail/");
    assert_eq!(
        work,
        launch("--calendar", "https://outlook.office.com/calendar/")
    );
    let personal = launch("--personal", "https://outlook.live.com/mail/0/?nlp=1");
    assert_ne!(work, personal);
    fs::write(
        personal.parent().unwrap().join("startup.json"),
        r#""Personal""#,
    )
    .unwrap();
    assert_eq!(
        personal,
        launch("--calendar", "https://outlook.live.com/calendar/0/?nlp=1")
    );
}

#[test]
fn informational_options_exit_before_starting_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| desktop(data.path()).args(args).output().unwrap();
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--accounts"));
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        concat!("Rusty Outlook ", env!("CARGO_PKG_VERSION"))
    );
    for args in [&["--typo"][..], &["--version", "--help"]] {
        let error = run(args);
        assert!(!error.status.success());
        assert!(String::from_utf8_lossy(&error.stderr).contains("--help"));
    }
}
