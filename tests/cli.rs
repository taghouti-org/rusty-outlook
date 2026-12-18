use std::process::Command;

#[test]
fn informational_options_exit_before_starting_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rusty-outlook"))
            .args(args)
            .env("XDG_CONFIG_HOME", data.path())
            .env("XDG_DATA_HOME", data.path())
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap()
    };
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
