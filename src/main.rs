#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod autostart;
mod calendar;
mod demo;
mod instance;
mod mail;
mod mcp;
mod offline;
mod search;
mod service;
mod session;
mod text;
mod update;
mod view;

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Launch {
    Normal,
    /// Starts in the tray, for login.
    Background,
    Offline,
    Accounts,
    Calendar,
    Demo,
    SmokeTest,
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().map(|arg| arg.to_string_lossy().into_owned());
    anyhow::ensure!(
        args.next().is_none(),
        "Use one launch option. Run rusty-outlook --help for usage."
    );
    let launch = match arg.as_deref() {
        None | Some("--native") => Launch::Normal,
        Some("-h" | "--help") => {
            println!(
                "Rusty Outlook {}\n\nUsage: rusty-outlook [OPTION]\n",
                env!("CARGO_PKG_VERSION")
            );
            println!("  --native      Open your mailbox (default)");
            println!("  --accounts    Show sign-in and skip the saved session");
            println!("  --calendar    Open the calendar after sign-in");
            println!("  --offline     Read saved mail and calendar without connecting");
            println!("  --background  Start in the system tray without a window");
            println!("  --demo        Explore the offline demo mailbox");
            println!("  -h, --help    Show this help");
            println!("  -V, --version Show the installed version");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("Rusty Outlook {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(autostart::FLAG) => Launch::Background,
        Some("--smoke-test") => Launch::SmokeTest,
        Some("--demo") => Launch::Demo,
        Some("--calendar") => Launch::Calendar,
        Some("--offline") => Launch::Offline,
        Some("--accounts") => Launch::Accounts,
        _ => anyhow::bail!("Unknown launch option. Run rusty-outlook --help for usage."),
    };
    let mut instance = None;
    if !matches!(launch, Launch::Demo | Launch::SmokeTest) {
        // Starting still works when this fails, only without reusing an open window.
        if let Ok(dir) = session::config_dir() {
            match instance::Instance::claim(&dir) {
                Ok(None) if launch == Launch::Background => return Ok(()),
                Ok(None) if matches!(launch, Launch::Normal | Launch::Calendar) => {
                    match instance::show_running(&dir, launch == Launch::Calendar) {
                        Ok(()) => return Ok(()),
                        Err(error) => eprintln!("Could not reach the open window: {error:#}"),
                    }
                }
                Ok(claimed) => instance = claimed,
                Err(error) => eprintln!("Could not check for an open window: {error:#}"),
            }
        }
    }
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("rusty-outlook")
            .with_icon(icon)
            .with_inner_size([1210., 790.])
            .with_min_inner_size([680., 560.]),
        ..Default::default()
    };
    eframe::run_native(
        "Rusty Outlook",
        options,
        Box::new(move |cc| Ok(Box::new(app::Desktop::new(&cc.egui_ctx, launch, instance)))),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))?;
    update::restart_if_asked();
    Ok(())
}
