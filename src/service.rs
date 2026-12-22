use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::{Duration, Instant};

use crate::calendar::{Appointment, EventForm};
use crate::demo::Demo;
use crate::mail::{Compose, Detail, Folder, FolderEntry, InboxTab, Message, Recipient};
use crate::session::{OutlookSession, Settings};
use anyhow::{Context, Result};
use chrono::NaiveDate;
use eframe::egui;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum Change {
    Read(bool),
    Flag(bool),
    Pin(bool),
    Category(String, bool),
    Snooze(Snooze),
    Report { phishing: bool },
    Move(Folder),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Snooze {
    Later,
    Tomorrow,
    NextWeek,
}

impl Snooze {
    pub fn wake(self) -> chrono::DateTime<chrono::Local> {
        use chrono::{Duration, Local};
        let now = Local::now();
        let date = match self {
            Self::Later => return now + Duration::hours(3),
            Self::Tomorrow => now.date_naive() + Duration::days(1),
            Self::NextWeek => crate::calendar::monday(now.date_naive()) + Duration::weeks(1),
        };
        date.and_hms_opt(9, 0, 0)
            .and_then(|d| d.and_local_timezone(Local).earliest())
            .unwrap_or(now + Duration::days(1))
    }
}

#[derive(Default, Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Messages {
    pub folders: Vec<FolderEntry>,
    pub tab: Option<InboxTab>,
    pub folder: Folder,
    pub query: String,
    pub items: Vec<Message>,
    pub next: Option<String>,
}

impl Messages {
    pub fn folders(&self) -> Vec<Folder> {
        let mut folders = Folder::ALL
            .into_iter()
            .filter(|f| {
                *f != Folder::Snoozed || self.folders.iter().any(|entry| &entry.folder == f)
            })
            .collect::<Vec<_>>();
        for entry in &self.folders {
            if !folders.contains(&entry.folder) {
                folders.push(entry.folder.clone());
            }
        }
        folders
    }
    pub fn append(&mut self, page: Messages) {
        let mut ids: std::collections::HashSet<_> =
            self.items.iter().map(|m| m.id.clone()).collect();
        self.items
            .extend(page.items.into_iter().filter(|m| ids.insert(m.id.clone())));
        self.next = page.next;
    }
}

pub enum Request {
    Mcp(crate::mcp::Call),
    Offline(Option<Box<crate::offline::Snapshot>>),
    Profile,
    ViewOutlook,
    Show(crate::view::View),
    Render(crate::view::Update),
    Back,
    List {
        folder: Folder,
        tab: Option<InboxTab>,
        query: String,
        next: Option<String>,
    },
    CreateFolder(String),
    Sort(crate::mail::Sort),
    Open(String),
    Expand(String),
    Draw {
        id: String,
        width: u32,
        scale: f32,
        dark: bool,
    },
    LayoutReport(PathBuf),
    Change(String, Change),
    Signature,
    Suggest(String, tokio::sync::oneshot::Sender<Vec<Recipient>>),
    Write(Box<Compose>, bool),
    Schedule(Box<Compose>),
    ConfirmSend,
    Download {
        message: String,
        file: String,
        path: PathBuf,
    },
    Week(NaiveDate),
    PrefetchWeek {
        date: NaiveDate,
        passive: bool,
    },
    SaveEvent(EventForm),
    RemoveEvent(String),
    Disconnect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    BrowserSignIn,
    Profile,
    SigningOut,
    Rendering,
    Working(&'static str),
}

impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Self::BrowserSignIn => "Connecting to Microsoft…",
            Self::Profile => "Opening mailbox…",
            Self::SigningOut => "Signing out…",
            Self::Rendering => "Updating…",
            Self::Working(label) => label,
        }
    }
}

impl Request {
    pub fn activity(&self) -> Activity {
        Activity::Working(match self {
            Self::Profile => return Activity::Profile,
            Self::Offline(_) => "Updating offline copy…",
            Self::Mcp(_) => "Reading Outlook…",
            Self::ViewOutlook | Self::Show(_) => "Opening Outlook…",
            Self::Render(_) | Self::Draw { .. } => return Activity::Rendering,
            Self::Back => "Returning…",
            Self::List { query, .. } if !query.is_empty() => "Searching all folders…",
            Self::List { .. } => "Loading messages…",
            Self::CreateFolder(_) => "Creating folder…",
            Self::Sort(_) => "Sorting…",
            Self::Open(_) => "Opening message…",
            Self::Expand(_) => "Loading conversation…",
            Self::LayoutReport(_) => "Reading Outlook…",
            Self::Change(..) => "Updating message…",
            Self::Signature => "Loading signature…",
            Self::Suggest(..) => "Searching Outlook…",
            Self::Write(_, true) | Self::Schedule(_) => "Preparing message…",
            Self::ConfirmSend => "Sending…",
            Self::Write(_, false) => "Saving draft…",
            Self::Download { .. } => "Saving attachment…",
            Self::Week(_) | Self::PrefetchWeek { .. } => "Loading calendar…",
            Self::SaveEvent(_) => "Saving event…",
            Self::RemoveEvent(_) => "Removing event…",
            Self::Disconnect => return Activity::SigningOut,
        })
    }
}

pub enum Reply {
    Offline(bool),
    Profile(String),
    ViewingOutlook,
    Showing(crate::view::View),
    Frame(Option<crate::view::Frame>),
    Returned,
    Messages(Messages, bool),
    FolderCreated(Folder),
    Sorted(crate::mail::Sort, Messages),
    Opened(Detail),
    Drawn(String, Option<crate::view::Document>),
    Changed(String, Change),
    Review(String),
    Written(bool),
    Downloaded(PathBuf),
    Week(NaiveDate, Vec<Appointment>),
    SavedEvent(NaiveDate),
    RemovedEvent,
    Disconnected,
}

pub enum Event {
    Prompt,
    Connected,
    Account(Settings),
    Warning(String),
    Finished(Result<Reply>),
    Update(Messages, bool),
    Signature(Option<Detail>),
    WeekPreview(NaiveDate, Result<Vec<Appointment>>),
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
    commands: Option<mpsc::Sender<Request>>,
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
    pub fn stop_sign_in_on_exit(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.commands = None;
        // Let the worker reap the browser and discard the temporary profile before process exit.
        while self
            .events
            .recv_timeout(std::time::Duration::from_secs(5))
            .is_ok()
        {}
    }

    pub fn mailbox(&self) -> Option<mpsc::Sender<Request>> {
        self.commands.clone()
    }

    pub fn send(&self, request: Request) -> Result<()> {
        self.commands
            .as_ref()
            .context("The mailbox connection closed.")?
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
                let mut account = settings;
                let result = account.forget().map(|()| Reply::Disconnected);
                emit(Event::Finished(result));
                return;
            }
            let auth = if start == Start::Demo {
                Ok(Backend::Demo(Demo::new()))
            } else {
                OutlookSession::connect(
                    settings,
                    start == Start::Restore,
                    || emit(Event::Prompt),
                    flag.clone(),
                )
                .map(|session| Backend::Outlook(Box::new(session)))
            };
            let mut backend = match auth {
                Ok(backend) => backend,
                Err(error) => {
                    emit(Event::Finished(Err(error)));
                    return;
                }
            };
            let mut next_signature = None;
            let mut next_mail = Instant::now() + Duration::from_secs(3);
            emit(Event::Connected);
            while !flag.load(Ordering::Relaxed) {
                let mut wake = next_mail;
                if let (Some(next), Backend::Outlook(session)) = (&mut next_signature, &mut backend)
                {
                    if Instant::now() >= *next {
                        let result = session.poll_signature(|| {
                            emit(Event::Warning(
                                "Could not save your signature on this device.".into(),
                            ));
                        });
                        let delay = match result {
                            Ok(None) => Duration::from_millis(300),
                            Ok(Some(detail)) => {
                                emit(Event::Signature(Some(detail)));
                                Duration::from_secs(15 * 60)
                            }
                            Err(_) => {
                                emit(Event::Signature(None));
                                Duration::from_secs(60)
                            }
                        };
                        *next = Instant::now() + delay;
                    }
                    wake = wake.min(*next);
                }
                let request = match requests
                    .recv_timeout(wake.saturating_duration_since(Instant::now()))
                {
                    Ok(request) => request,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < next_mail => continue,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        next_mail = Instant::now() + Duration::from_secs(3);
                        if let Backend::Outlook(session) = &mut backend {
                            if let Ok(Some((page, arrived))) = session.changes() {
                                if let Err(error) = session.update_cache(|cache| {
                                    cache.list(&page);
                                    true
                                }) {
                                    emit(Event::Warning(error.to_string()));
                                }
                                emit(Event::Update(page, arrived));
                            }
                        }
                        continue;
                    }
                };
                if let Request::Mcp(call) = request {
                    if !call.reply.is_closed() {
                        let result = match &mut backend {
                            Backend::Outlook(session) => {
                                session.lookup(call.query, &call.open_unread, &call.reply)
                            }
                            Backend::Demo(_) => {
                                Err(anyhow::anyhow!("MCP needs a connected mailbox."))
                            }
                        };
                        let _ = call.reply.send(result);
                    }
                    continue;
                }
                if matches!(request, Request::Signature) {
                    next_signature = Some(Instant::now());
                    continue;
                }
                if let Request::Suggest(query, reply) = request {
                    if let Backend::Outlook(session) = &mut backend {
                        if !reply.is_closed() {
                            let people = session.suggest(&query, || reply.is_closed());
                            if reply.send(people.unwrap_or_default()).is_ok() {
                                ctx.request_repaint();
                            }
                        }
                    }
                    continue;
                }
                let preview = if let Request::PrefetchWeek { date, passive } = request {
                    Some((date, passive))
                } else {
                    None
                };
                if matches!(request, Request::Profile) {
                    if let Backend::Outlook(session) = &mut backend {
                        if let Err(error) = session.save() {
                            emit(Event::Warning(format!(
                                "Could not save your sign-in. {error}"
                            )));
                        }
                        if let Err(error) = session.restore_cache() {
                            emit(Event::Warning(format!(
                                "Could not restore offline mail. {error}"
                            )));
                        }
                        emit(Event::Account(session.settings().clone()));
                        if let Some(detail) = session.settings().cached_signature() {
                            emit(Event::Signature(Some(detail)));
                        }
                        next_signature = Some(Instant::now());
                    }
                }
                let result = match &mut backend {
                    Backend::Demo(demo) => demo.perform(request),
                    Backend::Outlook(session) => {
                        let result = session.perform(request);
                        if let Ok(reply) = &result {
                            if let Err(error) = session.update_cache(|cache| cache.record(reply)) {
                                emit(Event::Warning(error.to_string()));
                            }
                        }
                        result
                    }
                };
                if let Some((date, passive)) = preview {
                    if passive && result.is_err() {
                        continue;
                    }
                    emit(Event::WeekPreview(
                        date,
                        result.and_then(|reply| match reply {
                            Reply::Week(_, events) => Ok(events),
                            _ => anyhow::bail!("Calendar week is unavailable."),
                        }),
                    ));
                    continue;
                }
                let done = matches!(result, Ok(Reply::Disconnected));
                emit(Event::Finished(result));
                if done {
                    break;
                }
            }
        });
        Self {
            commands: Some(commands),
            events,
            cancelled,
        }
    }
}

enum Backend {
    Demo(Demo),
    Outlook(Box<OutlookSession>),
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
