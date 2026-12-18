#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod calendar;
mod demo;
mod graph;
mod mail;
mod service;
mod session;

use eframe::egui;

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
    let launch = match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|s| s.to_str())
    {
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
        _ => Launch::Normal,
    };
    #[cfg(target_os = "linux")]
    return app::web::run(launch);
    #[cfg(not(target_os = "linux"))]
    return run_native(launch, None);
}

fn run_native(launch: Launch, error: Option<String>) -> anyhow::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))?;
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
