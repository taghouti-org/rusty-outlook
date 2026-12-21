use crate::calendar::{monday, Appointment};
use crate::mail::{Detail, Folder, Message};
use crate::service::{Change, Messages, Reply};
use crate::session::{save_json, Settings};
use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
pub struct CachedMail {
    pub folder: Folder,
    pub message: Message,
    pub text: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub account: String,
    pub updated: DateTime<Local>,
    pub mail: Vec<CachedMail>,
    pub weeks: Vec<(NaiveDate, Vec<Appointment>)>,
}

impl Snapshot {
    pub fn new(account: String) -> Self {
        Self {
            account,
            updated: Local::now(),
            mail: vec![],
            weeks: vec![],
        }
    }

    pub fn path(settings: &Settings) -> Option<PathBuf> {
        Some(settings.local_dir()?.join("offline.json"))
    }

    pub fn load(path: &Path, account: &str) -> Result<Self> {
        let data: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        anyhow::ensure!(
            account == data.account,
            "Offline mail belongs to a different account."
        );
        Ok(data)
    }

    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.updated = Local::now();
        save_json(path, self).context("Could not save your offline copy.")
    }

    pub fn store(settings: &Settings, data: Option<&mut Self>) -> Result<()> {
        let path = Self::path(settings).context("A saved account is required for offline mail.")?;
        if let Some(data) = data {
            anyhow::ensure!(
                data.account == settings.name,
                "Sign in to this account first."
            );
            data.save(&path)?;
        } else if path.try_exists()? {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn list(&mut self, page: &Messages) {
        if !page.query.is_empty()
            || matches!(page.folder, Folder::Junk | Folder::Trash | Folder::Drafts)
        {
            return;
        }
        for item in page.items.iter().take(200).rev() {
            let previous = self
                .mail
                .iter()
                .position(|m| m.message.id == item.id)
                .map(|i| self.mail.remove(i));
            let text = previous
                .filter(|old| {
                    old.message.body_preview == item.body_preview
                        && old.message.subject == item.subject
                })
                .and_then(|old| old.text);
            let mut message = item.clone();
            message.bcc_recipients.clear();
            self.mail.insert(
                0,
                CachedMail {
                    folder: page.folder.clone(),
                    message,
                    text,
                },
            );
        }
        self.mail.truncate(200);
    }

    pub fn opened(&mut self, detail: &Detail) {
        if let Some(item) = self.mail.iter_mut().find(|m| m.message.id == detail.id) {
            item.text = Some(detail.text.chars().take(64000).collect());
            if let Some(read) = detail.read {
                item.message.is_read = read;
            }
        }
    }

    pub fn week(&mut self, date: NaiveDate, items: &[Appointment]) {
        let week = monday(date);
        self.weeks.retain(|(day, _)| *day != week);
        self.weeks.insert(0, (week, items.to_owned()));
        self.weeks.truncate(8);
    }

    pub fn record(&mut self, reply: &Reply) -> bool {
        match reply {
            Reply::Messages(page, _) | Reply::Sorted(_, page) => self.list(page),
            Reply::Opened(detail) => self.opened(detail),
            Reply::Week(date, events) => self.week(*date, events),
            Reply::Changed(id, change) => match change {
                Change::Move(Folder::Junk | Folder::Trash) | Change::Report { .. } => {
                    self.mail.retain(|m| m.message.id != *id)
                }
                _ => {
                    if let Some(row) = self.mail.iter_mut().find(|m| m.message.id == *id) {
                        match change {
                            Change::Read(read) => row.message.is_read = *read,
                            Change::Move(to) => row.folder = to.clone(),
                            Change::Snooze(_) => row.folder = Folder::Snoozed,
                            Change::Pin(on) => row.message.pinned = *on,
                            Change::Category(name, on) => row.message.categorize(name, *on),
                            _ => return false,
                        }
                    }
                }
            },
            _ => return false,
        }
        true
    }
}

#[test]
fn offline_copy_is_private_bounded_and_excludes_deleted_items() -> Result<()> {
    use crate::mail::Recipient;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("offline.json");
    let mut snapshot = Snapshot::new("One".to_owned());
    let mut page = Messages::default();
    for n in 0..250 {
        page.items.push(Message {
            id: n.to_string(),
            bcc_recipients: vec![Recipient::new(None, "hidden@example.org".into())],
            ..Default::default()
        });
    }
    snapshot.list(&page);
    snapshot.opened(&Detail {
        id: "1".into(),
        text: "Open body".into(),
        ..Default::default()
    });
    snapshot.list(&page);
    assert_eq!(snapshot.mail.len(), 200);
    snapshot.save(&file)?;
    assert!(!std::fs::read_to_string(&file)?.contains("hidden@example.org"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata()?.permissions().mode() & 0o077, 0);
    }
    assert!(Snapshot::load(&file, "Two").is_err());
    let mut loaded = Snapshot::load(&file, "One")?;
    assert_eq!(loaded.mail[1].text.as_deref(), Some("Open body"));
    loaded.record(&Reply::Changed("1".into(), Change::Move(Folder::Trash)));
    page.folder = Folder::Trash;
    loaded.list(&page);
    assert!(loaded.mail.iter().all(|m| m.message.id != "1"));
    Ok(())
}
