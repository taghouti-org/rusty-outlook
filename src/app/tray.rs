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

/// The app icon at tray size as RGBA, with a red dot in the corner for unread mail.
fn pixels(unread: bool) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let mut image = image::load_from_memory(crate::ICON_PNG)?
        .thumbnail(32, 32)
        .to_rgba8();
    let (width, height) = image.dimensions();
    if unread {
        let radius = width as f32 * 0.22;
        let center = [width, height].map(|v| v as f32 - radius - 0.5);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            if (x as f32 + 0.5 - center[0]).hypot(y as f32 + 0.5 - center[1]) <= radius {
                *pixel = image::Rgba([0xef, 0x44, 0x44, 0xff]);
            }
        }
    }
    Ok((image.into_raw(), width, height))
}

#[test]
fn unread_mail_puts_a_red_dot_on_the_coloured_icon() {
    let dot = [0xef, 0x44, 0x44, 0xff];
    let has_dot = |unread| pixels(unread).unwrap().0.chunks(4).any(|p| p == dot);
    assert!(has_dot(true) && !has_dot(false));
}

#[cfg(not(any(windows, target_os = "macos")))]
mod linux {
    use super::MENU;
    use crate::text::t;
    use anyhow::{Context, Result};
    use ksni::blocking::{Handle, TrayMethods};
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    /// Plain and unread. The panel paints them in its own text colour, except for the red dot,
    /// as in Rusty Teams.
    const GLYPHS: [(&str, &[u8]); 2] = [
        (
            "rusty-outlook-tray-symbolic",
            include_bytes!("../../assets/tray-symbolic.svg"),
        ),
        (
            "rusty-outlook-tray-unread-symbolic",
            include_bytes!("../../assets/tray-unread-symbolic.svg"),
        ),
    ];

    struct Item {
        send: Box<dyn Fn(&'static str) + Send>,
        labels: [String; MENU.len()],
        tooltip: String,
        /// False when the panel can't load the glyph. It then shows the coloured pixmap.
        symbolic: bool,
        pixmaps: [ksni::Icon; 2],
        unread: bool,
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
            if self.symbolic {
                GLYPHS[usize::from(self.unread)].0
            } else {
                ""
            }
            .into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![self.pixmaps[usize::from(self.unread)].clone()]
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
            let item = Item {
                send: Box::new(send),
                labels: MENU.map(|(_, name)| t(name).to_owned()),
                tooltip: "Rusty Outlook".into(),
                symbolic: !cfg!(test) && install_glyph(),
                pixmaps: [pixmap(false)?, pixmap(true)?],
                unread: false,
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

        pub fn set_unread(&self, unread: bool) {
            self.0.update(move |item| item.unread = unread);
        }
    }

    impl Drop for Icon {
        fn drop(&mut self) {
            self.0.shutdown().wait();
        }
    }

    fn pixmap(unread: bool) -> Result<ksni::Icon> {
        let (mut data, width, height) = super::pixels(unread)?;
        for pixel in data.as_chunks_mut::<4>().0 {
            // RGBA to ARGB
            pixel.rotate_right(1);
        }
        Ok(ksni::Icon {
            width: width as i32,
            height: height as i32,
            data,
        })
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
        match write_glyphs(&theme) {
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

    fn glyph_file(theme: &Path, name: &str) -> PathBuf {
        theme.join(format!("symbolic/apps/{name}.svg"))
    }

    /// Returns whether a file was new or different.
    fn write_glyphs(theme: &Path) -> Result<bool> {
        let mut changed = false;
        for (name, glyph) in GLYPHS {
            changed |= write_glyph(&glyph_file(theme, name), glyph)?;
        }
        Ok(changed)
    }

    fn write_glyph(path: &Path, glyph: &[u8]) -> Result<bool> {
        match std::fs::read(path) {
            Ok(current) if current == glyph => return Ok(false),
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => (),
        }
        let folder = path.parent().context("Missing icon folder.")?;
        std::fs::create_dir_all(folder)?;
        // The panel may read the file at any moment, so replace it in one step.
        let partial = path.with_extension(format!("svg.partial-{}", std::process::id()));
        std::fs::write(&partial, glyph)?;
        std::fs::rename(partial, path)?;
        Ok(true)
    }

    #[test]
    fn the_glyphs_are_written_once_and_repaired() -> Result<()> {
        let theme = tempfile::tempdir()?;
        assert!(write_glyphs(theme.path())?);
        assert!(!write_glyphs(theme.path())?);
        let (name, glyph) = GLYPHS[1];
        let file = glyph_file(theme.path(), name);
        std::fs::write(&file, "old")?;
        assert!(write_glyphs(theme.path())?);
        assert_eq!(std::fs::read(&file)?, glyph);
        assert_eq!(std::fs::read_dir(file.parent().unwrap())?.count(), 2);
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

    fn icon(unread: bool) -> Result<tray_icon::Icon> {
        let (data, width, height) = super::pixels(unread)?;
        Ok(tray_icon::Icon::from_rgba(data, width, height)?)
    }

    impl Icon {
        pub fn new(send: impl Fn(&'static str) + Send + Sync + 'static) -> Result<Self> {
            let menu = Menu::new();
            for (id, name) in MENU {
                menu.append(&MenuItem::with_id(id, t(name), true, None))?;
            }
            let tray = TrayIconBuilder::new()
                .with_tooltip("Rusty Outlook")
                .with_menu_on_left_click(false)
                .with_menu(Box::new(menu))
                .with_icon(icon(false)?)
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
            Ok(Self(tray))
        }

        pub fn set_tooltip(&self, text: String) {
            let _ = self.0.set_tooltip(Some(text));
        }

        pub fn set_unread(&self, unread: bool) {
            if let Ok(icon) = icon(unread) {
                let _ = self.0.set_icon(Some(icon));
            }
        }
    }
}
