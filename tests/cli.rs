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

#[test]
fn web_launch_options_are_rejected() {
    let data = tempfile::tempdir().unwrap();
    let help = desktop(data.path()).arg("--help").output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for option in ["--work", "--personal", "--embedded", "--web-smoke-test"] {
        assert!(!help.contains(option));
        let output = desktop(data.path()).arg(option).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Unknown launch option"));
    }
}

#[test]
fn informational_options_exit_before_starting_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| desktop(data.path()).args(args).output().unwrap();
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--accounts"));
    assert!(String::from_utf8_lossy(&help.stdout).contains("--offline"));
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
