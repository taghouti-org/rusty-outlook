#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod mail;
mod session;

use std::sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender}, Arc};
use std::time::Duration;
use eframe::egui;
use mail::{Message, Page};
use reqwest::blocking::Client;

enum Event {
    Prompt(String, String),
    SignedIn(String),
    Loaded(Page, bool),
    Failed(String),
}

struct Job {
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

struct Outlook {
    http: Client,
    client_id: String,
    token: Option<String>,
    job: Option<Job>,
    prompt: Option<(String, String)>,
    status: String,
    demo: bool,
    messages: Vec<Message>,
    next: Option<String>,
    selected: Option<String>,
    query: String,
}

impl Outlook {
    fn new(http: Client, demo: bool) -> Self {
        Self {
            http, client_id: std::env::var("RUSTY_OUTLOOK_CLIENT_ID").unwrap_or_default(),
            token: None, job: None, prompt: None, status: String::new(), demo,
            messages: if demo { mail::demo() } else { Vec::new() },
            next: None, selected: None, query: String::new(),
        }
    }

    fn start(&mut self, ctx: &egui::Context,
             task: impl FnOnce(Client, &dyn Fn(Event), Arc<AtomicBool>) -> anyhow::Result<Event> + Send + 'static) {
        let (tx, events): (Sender<Event>, _) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job { events, cancel: cancel.clone() });
        let http = self.http.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let emit = |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            };
            let result = task(http, &emit, cancel);
            emit(result.unwrap_or_else(|e| Event::Failed(format!("{e:#}"))));
        });
    }

    fn login(&mut self, ctx: &egui::Context) {
        let id = self.client_id.trim().to_owned();
        self.status = "Contacting Microsoft…".into();
        self.start(ctx, move |http, emit, cancel| {
            let token = session::sign_in(&http, &id, |uri, code| emit(Event::Prompt(uri, code)),
                                         || cancel.load(Ordering::Relaxed))?;
            Ok(Event::SignedIn(token))
        });
    }

    fn load(&mut self, ctx: &egui::Context, append: bool) {
        let Some(token) = self.token.clone() else { return };
        let next = if append { self.next.clone() } else { None };
        self.status = "Loading inbox…".into();
        self.start(ctx, move |http, _, _| {
            Ok(Event::Loaded(mail::inbox(&http, &token, next.as_deref())?, append))
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.job.as_ref().and_then(|job| job.events.try_recv().ok()) {
            match event {
                Event::Prompt(uri, code) => {
                    self.prompt = Some((uri, code));
                    self.status = "Waiting for Microsoft sign-in…".into();
                }
                Event::SignedIn(token) => {
                    self.prompt = None;
                    self.token = Some(token);
                    self.load(ctx, false);
                }
                Event::Loaded(page, append) => {
                    if !append { self.messages.clear(); }
                    for msg in page.value {
                        if !self.messages.iter().any(|old| old.id == msg.id) {
                            self.messages.push(msg);
                        }
                    }
                    if !self.messages.iter().any(|m| Some(&m.id) == self.selected.as_ref()) {
                        self.selected = None;
                    }
                    self.next = page.next;
                    self.status.clear();
                    self.job = None;
                }
                Event::Failed(error) => {
                    self.job = None;
                    self.prompt = None;
                    self.status = error;
                }
            }
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Rusty Outlook");
        ui.add_space(12.);
        if let Some((uri, code)) = &self.prompt {
            ui.label("Open this Microsoft page in your browser and enter the code.");
            ui.hyperlink_to(uri, uri);
            ui.horizontal(|ui| {
                ui.monospace(code);
                if ui.button("Copy code").clicked() { ctx.copy_text(code.clone()); }
            });
        } else if self.job.is_none() {
            ui.label("Microsoft application (client) ID");
            ui.text_edit_singleline(&mut self.client_id);
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.client_id.trim().is_empty(), egui::Button::new("Sign in")).clicked() {
                    self.login(ctx);
                }
                if ui.button("Explore demo inbox").clicked() {
                    self.demo = true;
                    self.messages = mail::demo();
                    self.status.clear();
                }
            });
        }
        if self.job.is_some() && ui.button("Cancel sign-in").clicked() {
            self.job = None;
            self.prompt = None;
            self.status.clear();
        }
    }
}

impl eframe::App for Outlook {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        if !self.status.is_empty() {
            egui::TopBottomPanel::bottom("status").show(ctx, |ui| { ui.label(&self.status); });
        }
        if !self.demo && self.token.is_none() {
            egui::CentralPanel::default().show(ctx, |ui| self.welcome(ui, ctx));
            return;
        }
        egui::TopBottomPanel::top("actions").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(if self.demo { "Demo inbox" } else { "Inbox" });
                if !self.demo && ui.add_enabled(self.job.is_none(), egui::Button::new("Refresh")).clicked() {
                    self.load(ctx, false);
                }
                if ui.button(if self.demo { "Leave demo" } else { "Disconnect" }).clicked() {
                    let id = self.client_id.clone();
                    *self = Self::new(self.http.clone(), false);
                    self.client_id = id;
                }
            });
        });
        egui::SidePanel::left("inbox").resizable(true).default_width(310.).show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Filter loaded mail"));
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut count = 0;
                for msg in self.messages.iter().filter(|msg| msg.matches(&self.query)) {
                    count += 1;
                    let label = format!("{}\n{}", msg.sender(), msg.title());
                    let label = if msg.is_read { egui::RichText::new(label) } else { egui::RichText::new(label).strong() };
                    if ui.selectable_label(self.selected.as_ref() == Some(&msg.id), label).clicked() {
                        self.selected = Some(msg.id.clone());
                    }
                    ui.separator();
                }
                if count == 0 && self.job.is_none() && self.status.is_empty() {
                    ui.label(if self.query.is_empty() { "Your inbox is empty." } else { "No matching messages." });
                }
                if self.next.is_some() && ui.add_enabled(self.job.is_none(), egui::Button::new("Load more")).clicked() {
                    self.load(ctx, true);
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(msg) = self.messages.iter().find(|msg| self.selected.as_ref() == Some(&msg.id)) {
                egui::ScrollArea::vertical().id_salt(&msg.id).show(ui, |ui| {
                    ui.heading(msg.title());
                    ui.label(msg.sender());
                    if let Some(addr) = msg.from.as_ref().and_then(|r| r.email_address.address.as_ref()) {
                        ui.label(addr);
                    }
                    ui.weak(&msg.received_date_time);
                    ui.separator();
                    ui.label(&msg.body.content);
                });
            } else {
                ui.label("Select a message to read.");
            }
        });
    }
}

// Check the app's own demo framebuffer, including on runners without a physical display.
fn check_demo_frame(ctx: &egui::Context) {
    let rendered = ctx.input(|input| {
        input.events.iter().any(|event| match event {
            egui::Event::Screenshot { image, .. } => {
                image.pixels.windows(2).any(|pair| pair[0] != pair[1])
            }
            _ => false,
        })
    });
    if rendered {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn main() -> anyhow::Result<()> {
    let smoke_test = std::env::args_os().skip(1).any(|arg| arg == "--smoke-test");
    let demo = smoke_test || std::env::args_os().skip(1).any(|arg| arg == "--demo");
    let http = Client::builder().timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none()).build()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1000., 660.]),
        ..Default::default()
    };
    eframe::run_native(
        "Rusty Outlook",
        options,
        Box::new(move |cc| {
            if smoke_test {
                cc.egui_ctx.on_end_pass("demo smoke test", Arc::new(check_demo_frame));
            }
            Ok(Box::new(Outlook::new(http, demo)))
        }),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}
