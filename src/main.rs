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
    Demo,
    SmokeTest,
}

fn main() -> anyhow::Result<()> {
    let launch = if std::env::args_os().skip(1).any(|arg| arg == "--smoke-test") {
        Launch::SmokeTest
    } else if std::env::args_os().skip(1).any(|arg| arg == "--demo") {
        Launch::Demo
    } else {
        Launch::Normal
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))?;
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
        Box::new(move |cc| Ok(Box::new(app::Outlook::new(&cc.egui_ctx, launch)))),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}
