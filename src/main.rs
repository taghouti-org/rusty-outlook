#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod calendar;
mod demo;
mod graph;
mod mail;
mod service;
mod session;

use eframe::egui;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Launch {
    Normal,
    Accounts,
    Work,
    Personal,
    #[cfg(target_os = "linux")]
    Calendar,
    #[cfg(target_os = "linux")]
    Embedded,
    Native,
    Demo,
    SmokeTest,
    WebSmokeTest,
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().map(|arg| arg.to_string_lossy().into_owned());
    anyhow::ensure!(
        args.next().is_none(),
        "Use one launch option. Run rusty-outlook --help for usage."
    );
    let launch = match arg.as_deref() {
        None => Launch::Normal,
        Some("-h" | "--help") => {
            println!(
                "Rusty Outlook {}\n\nUsage: rusty-outlook [OPTION]\n",
                env!("CARGO_PKG_VERSION")
            );
            println!("  --accounts    Choose an account type");
            println!("  --work        Open work or school mail");
            println!("  --personal    Open personal mail");
            #[cfg(target_os = "linux")]
            {
                println!("  --calendar    Open the calendar for the saved account type");
                println!("  --embedded    Open Outlook in the built-in window");
            }
            println!("  --native      Connect with Microsoft Graph");
            println!("  --demo        Explore the offline demo mailbox");
            println!("  -h, --help    Show this help");
            println!("  -V, --version Show the installed version");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("Rusty Outlook {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--smoke-test") => Launch::SmokeTest,
        Some("--web-smoke-test") => Launch::WebSmokeTest,
        Some("--demo") => Launch::Demo,
        Some("--work") => Launch::Work,
        Some("--personal") => Launch::Personal,
        #[cfg(target_os = "linux")]
        Some("--calendar") => Launch::Calendar,
        #[cfg(target_os = "linux")]
        Some("--embedded") => Launch::Embedded,
        Some("--native") => Launch::Native,
        Some("--accounts") => Launch::Accounts,
        _ => anyhow::bail!("Unknown launch option. Run rusty-outlook --help for usage."),
    };
    #[cfg(target_os = "linux")]
    return app::web::run(launch);
    #[cfg(not(target_os = "linux"))]
    return run_native(launch, None);
}

fn run_native(launch: Launch, error: Option<String>) -> anyhow::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("rusty-outlook")
            .with_icon(icon)
            .with_inner_size([1210., 790.])
            .with_min_inner_size([680., 560.]),
        run_and_return: true,
        ..Default::default()
    };
    eframe::run_native(
        "Rusty Outlook",
        options,
        Box::new(move |cc| {
            let mut app = app::Outlook::new(&cc.egui_ctx, launch);
            if error.is_some() {
                app.startup_error(error);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}
