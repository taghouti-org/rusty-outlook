//! The system tray icon and its menu. Clicks arrive as "show" or a menu entry's name.

#[cfg(not(any(windows, target_os = "macos")))]
pub use linux::Icon;
#[cfg(any(windows, target_os = "macos"))]
pub use native::Icon;

const MENU: [(&str, &str); 4] = [
    ("show", "Open Rusty Outlook"),
    ("mail", "Mail"),
    ("calendar", "Calendar"),
    ("quit", "Quit"),
];

#[cfg(not(any(windows, target_os = "macos")))]
mod linux {
    use super::MENU;
    use crate::text::t;
    use anyhow::{Context, Result};
    use ksni::blocking::{Handle, TrayMethods};
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    const GLYPH_NAME: &str = "rusty-outlook-tray-symbolic";
    /// One colour, which the panel replaces with its own text colour, as in Rusty Teams.
    const GLYPH: &[u8] = include_bytes!("../../assets/tray-symbolic.svg");

    struct Item {
        send: Box<dyn Fn(&'static str) + Send>,
        labels: [String; MENU.len()],
        tooltip: String,
        /// False when the panel can't load the glyph. It then shows the coloured pixmap.
        symbolic: bool,
        pixmap: Vec<ksni::Icon>,
    }

    impl ksni::Tray for Item {
        fn id(&self) -> String {
            "rusty-outlook".into()
        }

        fn title(&self) -> String {
            "Rusty Outlook".into()
        }

        fn category(&self) -> ksni::Category {
            ksni::Category::Communications
        }

        fn icon_name(&self) -> String {
            if self.symbolic { GLYPH_NAME } else { "" }.into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.pixmap.clone()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: self.tooltip.clone(),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            (self.send)("show");
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            MENU.iter()
                .zip(&self.labels)
                .map(|((id, _), label)| {
                    ksni::menu::StandardItem {
                        label: label.replace('_', "__"),
                        activate: Box::new(|item: &mut Self| (item.send)(id)),
                        ..Default::default()
                    }
                    .into()
                })
                .collect()
        }
    }

    pub struct Icon(Handle<Item>);

    impl Icon {
        pub fn new(send: impl Fn(&'static str) + Send + 'static) -> Result<Self> {
            let image = image::load_from_memory(crate::ICON_PNG)?
                .thumbnail(32, 32)
                .to_rgba8();
            let (width, height) = image.dimensions();
            let mut data = image.into_raw();
            for pixel in data.chunks_exact_mut(4) {
                // RGBA to ARGB
                pixel.rotate_right(1);
            }
            let item = Item {
                send: Box::new(send),
                labels: MENU.map(|(_, name)| t(name).to_owned()),
                tooltip: "Rusty Outlook".into(),
                symbolic: !cfg!(test) && install_glyph(),
                pixmap: vec![ksni::Icon {
                    width: width as i32,
                    height: height as i32,
                    data,
                }],
            };
            Ok(Self(
                item.disable_dbus_name(in_flatpak())
                    // Without a tray host the window must close normally. Tests have no host.
                    .assume_sni_available(cfg!(test))
                    .spawn()?,
            ))
        }

        pub fn set_tooltip(&self, text: String) {
            self.0.update(move |item| item.tooltip = text);
        }
    }

    impl Drop for Icon {
        fn drop(&mut self) {
            self.0.shutdown().wait();
        }
    }

    fn in_flatpak() -> bool {
        std::env::var_os("FLATPAK_ID").is_some()
    }

    fn install_glyph() -> bool {
        // The panel can't read a sandbox's data folder.
        if in_flatpak() {
            return false;
        }
        let Some(dirs) = directories::BaseDirs::new() else {
            return false;
        };
        let theme = dirs.data_dir().join("icons/hicolor");
        match write_glyph(&theme) {
            Ok(changed) => {
                if changed {
                    // GTK trusts an existing cache file and would miss the new name.
                    let _ = std::process::Command::new("gtk-update-icon-cache")
                        .args(["-q", "-f", "-t"])
                        .arg(&theme)
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                true
            }
            Err(error) => {
                eprintln!("The tray icon stays coloured: {error:#}");
                false
            }
        }
    }

    fn glyph_file(theme: &Path) -> PathBuf {
        theme.join(format!("symbolic/apps/{GLYPH_NAME}.svg"))
    }

    /// Returns whether the file was new or different.
    fn write_glyph(theme: &Path) -> Result<bool> {
        let path = glyph_file(theme);
        match std::fs::read(&path) {
            Ok(current) if current == GLYPH => return Ok(false),
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => (),
        }
        let folder = path.parent().context("Missing icon folder.")?;
        std::fs::create_dir_all(folder)?;
        // The panel may read the file at any moment, so replace it in one step.
        let partial = path.with_extension(format!("svg.partial-{}", std::process::id()));
        std::fs::write(&partial, GLYPH)?;
        std::fs::rename(partial, path)?;
        Ok(true)
    }

    #[test]
    fn the_glyph_is_written_once_and_repaired() -> Result<()> {
        let theme = tempfile::tempdir()?;
        assert!(write_glyph(theme.path())?);
        assert!(!write_glyph(theme.path())?);
        std::fs::write(glyph_file(theme.path()), "old")?;
        assert!(write_glyph(theme.path())?);
        assert_eq!(std::fs::read(glyph_file(theme.path()))?, GLYPH);
        let folder = glyph_file(theme.path());
        assert_eq!(std::fs::read_dir(folder.parent().unwrap())?.count(), 1);
        Ok(())
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod native {
    use super::MENU;
    use crate::text::t;
    use anyhow::Result;
    use std::sync::Arc;
    use tray_icon::{
        menu::{Menu, MenuEvent, MenuItem},
        MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct Icon(TrayIcon);

    impl Icon {
        pub fn new(send: impl Fn(&'static str) + Send + Sync + 'static) -> Result<Self> {
            let menu = Menu::new();
            for (id, name) in MENU {
                menu.append(&MenuItem::with_id(id, t(name), true, None))?;
            }
            let image = image::load_from_memory(crate::ICON_PNG)?
                .thumbnail(32, 32)
                .to_rgba8();
            let (width, height) = image.dimensions();
            let icon = TrayIconBuilder::new()
                .with_tooltip("Rusty Outlook")
                .with_menu_on_left_click(false)
                .with_menu(Box::new(menu))
                .with_icon(tray_icon::Icon::from_rgba(image.into_raw(), width, height)?)
                .build()?;
            let send = Arc::new(send);
            let click = send.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                if let Some((id, _)) = MENU.iter().find(|(id, _)| event.id.0 == *id) {
                    send(id);
                }
            })));
            TrayIconEvent::set_event_handler(Some(move |event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    click("show");
                }
            }));
            Ok(Self(icon))
        }

        pub fn set_tooltip(&self, text: String) {
            let _ = self.0.set_tooltip(Some(text));
        }
    }
}
