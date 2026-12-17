use super::{Account, Navigation, Profile};
use crate::app::{icon, style::*, Outlook};
use anyhow::{Context as _, Result};
use eframe::egui::{self, *};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use wry::WebView;

struct Engine {
    view: WebView,
    _profile: Profile,
    bounds: wry::Rect,
    events: Receiver<Navigation>,
}

pub(in crate::app) struct Page {
    account: Account,
    smoke: bool,
    engine: Option<Engine>,
    started: Instant,
    loading: bool,
    host: String,
    problem: Option<String>,
}

impl Page {
    pub fn new(account: Account, smoke: bool) -> Self {
        Self {
            account,
            smoke,
            engine: None,
            started: Instant::now(),
            loading: true,
            host: String::new(),
            problem: None,
        }
    }

    fn start(&mut self, frame: &eframe::Frame, ctx: &Context, bounds: wry::Rect) -> Result<()> {
        let mut profile = Profile::new(self.smoke)?;
        let (send, events) = mpsc::channel();
        let repaint = ctx.clone();
        let builder = profile
            .builder(self.account, move |event| {
                let _ = send.send(event);
                repaint.request_repaint();
            })
            .with_bounds(bounds);
        let view = builder.build_as_child(frame).context(
            "Could not create the built-in Outlook view. Try opening the site in your browser.",
        )?;
        self.engine = Some(Engine {
            view,
            _profile: profile,
            bounds,
            events,
        });
        Ok(())
    }

    fn toolbar(&mut self, ctx: &Context) -> bool {
        let mut back_to_start = false;
        TopBottomPanel::top("outlook-web-toolbar")
            .frame(Frame::new().fill(WHITE).inner_margin(Margin::symmetric(12,7)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::ENVELOPE_SIMPLE).size(24.).color(BLUE));
                    if ctx.screen_rect().width() > 900. {
                        ui.label(label("Rusty Outlook"));
                        ui.separator();
                    }
                    if let Some(engine) = self.engine.as_ref() {
                        let view = &engine.view;
                        if tool(ui, icon::ARROW_LEFT, "Back").clicked() { let _ = view.go_back(); }
                        if tool(ui, icon::ARROW_RIGHT, "Forward").clicked() { let _ = view.go_forward(); }
                        if tool(ui, icon::ARROWS_CLOCKWISE, "Reload").clicked() { let _ = view.reload(); }
                        if tool(ui, icon::TRAY, "Return to Outlook mail").clicked() {
                            let _ = view.load_url(self.account.url());
                        }
                        if tool(ui, icon::CALENDAR_BLANK, "Calendar").clicked() {
                            let _ = view.load_url(self.account.calendar());
                        }
                    }
                    if self.loading { ui.spinner(); }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        back_to_start = ui.button(format!("{}  Accounts", icon::USER))
                            .on_hover_text("Return to the start screen. Use your Outlook profile menu to sign out first.").clicked();
                        if ui.button(format!("{}  Browser", icon::ARROW_SQUARE_OUT))
                            .on_hover_text("Open Outlook in your default browser with its own sign-in session.").clicked() {
                            if let Err(error) = self.account.open_in_browser() {
                                self.problem = Some(error.to_string());
                            }
                        }
                        if let Some(error) = self.problem.as_ref() {
                            ui.colored_label(ERROR,error);
                        } else {
                            ui.add(Label::new(muted(&self.host)).truncate()).on_hover_text(&self.host);
                        }
                    });
                });
            });
        back_to_start
    }

    fn show(&mut self, ctx: &Context, frame: &eframe::Frame) -> Result<bool> {
        if let Some(engine) = &self.engine {
            while let Ok(event) = engine.events.try_recv() {
                match event {
                    Navigation::Loading(host, loading) => {
                        self.loading = loading;
                        self.host = host.unwrap_or_default();
                    }
                    Navigation::Verified => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
        if self.smoke {
            anyhow::ensure!(
                self.started.elapsed() < Duration::from_secs(50),
                "WebView self-test timed out."
            );
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.toolbar(ctx) {
            return Ok(true);
        }
        let rect = ctx.available_rect();
        let scale = ctx.pixels_per_point();
        let bounds = wry::Rect {
            position: wry::dpi::PhysicalPosition::new(
                (rect.left() * scale).round() as i32,
                (rect.top() * scale).round() as i32,
            )
            .into(),
            size: wry::dpi::PhysicalSize::new(
                (rect.width() * scale).round().max(1.) as u32,
                (rect.height() * scale).round().max(1.) as u32,
            )
            .into(),
        };
        if let Some(engine) = self.engine.as_mut() {
            if engine.bounds != bounds {
                engine.view.set_bounds(bounds)?;
                engine.bounds = bounds;
            }
        } else {
            self.start(frame, ctx, bounds)?;
            ctx.request_repaint();
        }
        Ok(false)
    }
}

impl Outlook {
    pub(in crate::app) fn show_web(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(page) = self.web.as_mut() else {
            return;
        };
        match page.show(ctx, frame) {
            Ok(false) => return,
            Err(error) if page.smoke => panic!("Web engine check failed: {error:#}"),
            Err(error) => self.error = Some(error.to_string()),
            Ok(true) => (),
        }
        if let Some(engine) = &page.engine {
            let _ = engine.view.set_visible(false);
            let _ = engine.view.focus_parent();
        }
        self.web = None;
        self.native_setup = false;
        let _ = Account::remember(None);
        ctx.request_repaint();
    }
}
