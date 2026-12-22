//! Opens the app in the tray at login, through the desktop's own autostart folder.

use anyhow::{ensure, Context, Result};
use directories::BaseDirs;
use std::path::{Path, PathBuf};

pub const FLAG: &str = "--background";

/// Nothing where the app can't manage this itself.
pub fn entry() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") || std::env::var_os("FLATPAK_ID").is_some() {
        return None;
    }
    Some(
        BaseDirs::new()?
            .config_dir()
            .join("autostart/rusty-outlook.desktop"),
    )
}

fn contents(executable: &Path) -> Result<String> {
    let path = executable.to_str().context("Unsupported program path.")?;
    // These would need escaping in a desktop entry. Installed copies never have them.
    ensure!(
        !path.contains(['"', '`', '$', '\\', '%', '=']) && !path.contains(char::is_control),
        "Unsupported program path."
    );
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Rusty Outlook\nIcon=rusty-outlook\nExec=\"{path}\" {FLAG}\nX-GNOME-Autostart-enabled=true\n"
    ))
}

pub fn set(entry: &Path, enabled: bool) -> Result<()> {
    if enabled {
        let contents = contents(&std::env::current_exe()?)?;
        std::fs::create_dir_all(entry.parent().context("Missing autostart folder.")?)?;
        std::fs::write(entry, contents)?;
    } else if entry.exists() {
        std::fs::remove_file(entry)?;
    }
    Ok(())
}

#[test]
fn login_start_can_be_switched_on_and_off() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("autostart/rusty-outlook.desktop");
    set(&entry, false).unwrap();
    set(&entry, true).unwrap();
    assert!(std::fs::read_to_string(&entry).unwrap().contains(FLAG));
    set(&entry, false).unwrap();
    assert!(!entry.exists());
    let text = contents(Path::new("/usr/bin/rusty-outlook")).unwrap();
    assert!(text.contains("\nExec=\"/usr/bin/rusty-outlook\" --background\n"));
    assert!(contents(Path::new("/tmp/$(x)/app")).is_err());
}
