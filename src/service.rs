use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;

use crate::calendar::{Appointment, EventForm};
use crate::demo::Demo;
use crate::graph::Graph;
use crate::mail::{Compose, Detail, Folder, Message};
use crate::session::{Prompt, Session, Settings};
use anyhow::{ensure, Context, Result};
use chrono::NaiveDate;
use eframe::egui;

#[derive(Debug, Clone, Copy)]
pub enum Change {
    Read(bool),
    Flag(bool),
    Move(Folder),
}

#[derive(Default, Debug)]
pub struct Messages {
    pub folder: Folder,
    pub search: String,
    pub items: Vec<Message>,
    pub next: Option<String>,
}

impl Messages {
    pub fn append(&mut self, page: Messages) {
        let mut ids: std::collections::HashSet<_> =
            self.items.iter().map(|m| m.id.clone()).collect();
        self.items
            .extend(page.items.into_iter().filter(|m| ids.insert(m.id.clone())));
        self.next = page.next;
    }
}

pub enum Request {
    Profile,
    List {
        folder: Folder,
        search: String,
        next: Option<String>,
    },
    Open(String),
    Change(String, Change),
    Write(Box<Compose>, bool),
    Download {
        message: String,
        file: String,
        path: PathBuf,
    },
    Week(NaiveDate),
    SaveEvent(EventForm),
    RemoveEvent(String),
    Disconnect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Profile,
    Sending,
    SigningOut,
    Working(&'static str),
}

impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Profile => "Opening mailbox…",
            Self::Sending => "Sending…",
            Self::SigningOut => "Signing out…",
            Self::Working(label) => label,
        }
    }
}

impl Request {
    pub fn activity(&self) -> Activity {
        Activity::Working(match self {
            Self::Profile => return Activity::Profile,
            Self::List { .. } => "Loading messages…",
            Self::Open(_) => "Opening message…",
            Self::Change(..) => "Updating message…",
            Self::Write(_, true) => return Activity::Sending,
            Self::Write(_, false) => "Saving draft…",
            Self::Download { .. } => "Saving attachment…",
            Self::Week(_) => "Loading calendar…",
            Self::SaveEvent(_) => "Saving event…",
            Self::RemoveEvent(_) => "Removing event…",
            Self::Disconnect => return Activity::SigningOut,
        })
    }

    pub fn allowed(&self, settings: &Settings) -> bool {
        match self {
            Self::Change(..) | Self::Write(..) => settings.manage_mail,
            Self::Week(_) | Self::SaveEvent(_) | Self::RemoveEvent(_) => settings.calendar,
            _ => true,
        }
    }
}

pub enum Reply {
    Profile(String),
    Messages(Messages, bool),
    Opened(Detail),
    Changed(String, Change),
    Written(bool),
    Downloaded(PathBuf),
    Week(NaiveDate, Vec<Appointment>),
    SavedEvent(NaiveDate),
    RemovedEvent,
    Disconnected,
}

pub enum Event {
    Prompt(Prompt),
    Connected,
    Warning(String),
    Finished(Result<Reply>),
}

pub fn save_file(path: &Path, write: impl FnOnce(&mut std::fs::File) -> Result<()>) -> Result<()> {
    let dir = path.parent().context("Select a destination folder.")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    write(tmp.as_file_mut())?;
    tmp.flush()?;
    tmp.persist_noclobber(path)
        .context("Could not save this file. Choose an unused filename.")?;
    Ok(())
}

pub struct Worker {
    commands: mpsc::Sender<Request>,
    pub events: mpsc::Receiver<Event>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    SignIn,
    Restore,
    Demo,
    Forget,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Worker {
    pub fn send(&self, request: Request) -> Result<()> {
        self.commands
            .send(request)
            .map_err(|_| anyhow::anyhow!("The mailbox connection closed."))
    }

    // One worker owns the session and processes commands in order. Dropping it detaches
    // both channels, so a late reply cannot reach the next signed-in account.
    pub fn start(ctx: &egui::Context, settings: Settings, start: Start) -> Self {
        let (commands, requests) = mpsc::channel();
        let (sender, events) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let emit = |event| {
                let _ = sender.send(event);
                ctx.request_repaint();
            };
            if start == Start::Forget {
                let result = Settings::stored().forget().map(|()| Reply::Disconnected);
                emit(Event::Finished(result));
                return;
            }
            let mut backend = if start == Start::Demo {
                Backend::Demo(Demo::new())
            } else {
                let auth = Session::connect(
                    settings,
                    start == Start::Restore,
                    |p| emit(Event::Prompt(p)),
                    || flag.load(Ordering::Relaxed),
                );
                match auth {
                    Ok(session) => Backend::Live(session),
                    Err(error) => {
                        emit(Event::Finished(Err(error)));
                        return;
                    }
                }
            };
            emit(Event::Connected);
            while let Ok(request) = requests.recv() {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let result = backend.perform(request);
                if let Backend::Live(session) = &mut backend {
                    if let Some(warning) = session.warning.take() {
                        emit(Event::Warning(warning));
                    }
                }
                let done = matches!(result, Ok(Reply::Disconnected));
                emit(Event::Finished(result));
                if done {
                    break;
                }
            }
        });
        Self {
            commands,
            events,
            cancelled,
        }
    }
}

enum Backend {
    Demo(Demo),
    Live(Session),
}

impl Backend {
    fn perform(&mut self, request: Request) -> Result<Reply> {
        match self {
            Self::Demo(demo) => demo.perform(request),
            Self::Live(session) => {
                if matches!(request, Request::Disconnect) {
                    session.settings.forget()?;
                    return Ok(Reply::Disconnected);
                }
                ensure!(
                    request.allowed(&session.settings),
                    "Reconnect with the required permissions."
                );
                if matches!(request, Request::Profile) {
                    session.save();
                }
                let http = session.http.clone();
                Graph::new(&http, session.token()?).perform(request)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paging_keeps_the_original_order_and_deduplicates_messages() {
        let item = |id: &str| Message {
            id: id.into(),
            ..Default::default()
        };
        let mut messages = Messages {
            items: vec![item("first"), item("second")],
            next: Some("page2".into()),
            ..Default::default()
        };
        messages.append(Messages {
            items: vec![item("second"), item("third"), item("third")],
            ..Default::default()
        });
        assert_eq!(
            messages
                .items
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "second", "third"]
        );
        assert!(messages.next.is_none());
    }

    #[test]
    fn download_preserves_existing_files_and_cleans_up_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, "original").unwrap();
        assert!(save_file(&path, |f| Ok(f.write_all(b"new")?)).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
        let other = dir.path().join("report.txt");
        assert!(save_file(&other, |f| {
            f.write_all(b"partial")?;
            anyhow::bail!("read failure")
        })
        .is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
