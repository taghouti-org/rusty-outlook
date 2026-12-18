use crate::graph::ItemVersion;
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Local, Utc};
use email_address::EmailAddress;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Folder {
    #[default]
    Inbox,
    Drafts,
    Sent,
    Archive,
    Junk,
    Trash,
}

impl Folder {
    pub const ALL: [Folder; 6] = [
        Self::Inbox,
        Self::Drafts,
        Self::Sent,
        Self::Archive,
        Self::Junk,
        Self::Trash,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Drafts => "drafts",
            Self::Sent => "sentitems",
            Self::Archive => "archive",
            Self::Junk => "junkemail",
            Self::Trash => "deleteditems",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Drafts => "Drafts",
            Self::Sent => "Sent",
            Self::Archive => "Archive",
            Self::Junk => "Junk",
            Self::Trash => "Deleted",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    #[serde(rename = "@odata.etag")]
    pub etag: Option<String>,
    pub change_key: Option<String>,
    pub subject: Option<String>,
    pub from: Option<Recipient>,
    #[serde(default)]
    pub reply_to: Vec<Recipient>,
    #[serde(default)]
    pub to_recipients: Vec<Recipient>,
    #[serde(default)]
    pub cc_recipients: Vec<Recipient>,
    #[serde(default)]
    pub bcc_recipients: Vec<Recipient>,
    pub received_date_time: Option<DateTime<Utc>>,
    #[serde(default)]
    pub is_read: bool,
    #[serde(default)]
    pub is_draft: bool,
    #[serde(default)]
    pub has_attachments: bool,
    pub body_preview: Option<String>,
    pub flag: Option<Flag>,
    pub web_link: Option<String>,
}

#[derive(Clone, Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flag {
    pub flag_status: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    pub email_address: Address,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Address {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub address: Option<String>,
}

impl Recipient {
    pub fn new(name: Option<String>, address: String) -> Self {
        Self {
            email_address: Address {
                name,
                address: Some(address),
            },
        }
    }

    pub fn name(&self) -> &str {
        self.email_address
            .name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(self.email_address.address.as_deref())
            .unwrap_or("Unknown")
    }

    pub fn email(&self) -> &str {
        self.email_address.address.as_deref().unwrap_or_default()
    }
}

pub fn addresses(recipients: &[Recipient]) -> String {
    recipients
        .iter()
        .map(Recipient::email)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

impl Message {
    pub fn reply_copies(&self, account: &str) -> Vec<Recipient> {
        let mut excluded = std::collections::HashSet::from([account.to_ascii_lowercase()]);
        for person in self.reply_to.iter().chain(&self.from) {
            excluded.insert(person.email().to_ascii_lowercase());
        }
        // Include only visible recipients. Bcc from a sent message or draft is private.
        self.to_recipients
            .iter()
            .chain(&self.cc_recipients)
            .filter(|person| {
                let email = person.email();
                !email.is_empty() && excluded.insert(email.to_ascii_lowercase())
            })
            .cloned()
            .collect()
    }

    pub fn title(&self) -> &str {
        self.subject
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("(No subject)")
    }

    pub fn sender(&self) -> &str {
        self.from
            .as_ref()
            .map(Recipient::name)
            .unwrap_or("Unknown sender")
    }

    pub fn correspondent(&self, folder: Folder) -> &str {
        if self.is_draft || folder == Folder::Sent {
            self.to_recipients
                .first()
                .map(Recipient::name)
                .unwrap_or("No recipient")
        } else {
            self.sender()
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        q.is_empty()
            || self.title().to_lowercase().contains(&q)
            || self.from.iter().chain(&self.to_recipients).any(|p| {
                p.name().to_lowercase().contains(&q) || p.email().to_lowercase().contains(&q)
            })
            || self
                .body_preview
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&q)
    }

    pub fn flagged(&self) -> bool {
        self.flag
            .as_ref()
            .is_some_and(|flag| flag.flag_status == "flagged")
    }

    pub fn timestamp(&self, full: bool) -> String {
        let Some(timestamp) = self.received_date_time else {
            return String::new();
        };
        let local = timestamp.with_timezone(&Local);
        let format = if full {
            "%a, %e %b %Y  ·  %H:%M"
        } else if local.date_naive() == Local::now().date_naive() {
            "%H:%M"
        } else {
            "%b %-d"
        };
        local.format(format).to_string()
    }
}

#[derive(Default, Debug, Clone)]
pub struct Detail {
    pub id: String,
    pub text: String,
    pub attachments: Vec<Attachment>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub is_inline: bool,
    #[serde(rename = "@odata.type", default)]
    pub kind: String,
}

impl Attachment {
    pub fn downloadable(&self) -> bool {
        self.kind.ends_with(".fileAttachment") || self.kind.ends_with(".itemAttachment")
    }

    pub fn filename(&self) -> String {
        download_name(&self.name)
    }
}

pub fn download_name(value: &str) -> String {
    let name = value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .replace(|c: char| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'), "_");
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace() || c.is_control());
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit();
    if name.is_empty() {
        "attachment".to_owned()
    } else if device {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

pub fn size_label(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f32 / 1_000_000.)
    } else if bytes >= 1000 {
        format!("{} KB", bytes.div_ceil(1000))
    } else {
        format!("{bytes} B")
    }
}

#[derive(Clone)]
pub struct Upload {
    pub name: String,
    pub data: Arc<[u8]>,
}

#[derive(Clone, Debug, Default)]
pub enum ComposeKind {
    #[default]
    New,
    Reply(String),
    Forward(String),
    Draft(ItemVersion),
}

#[derive(Default, Clone)]
pub struct Compose {
    pub kind: ComposeKind,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub text: String,
    pub files: Vec<Upload>,
    pub retained_files: Vec<String>,
}

pub fn recipients(value: &str) -> Result<Vec<Recipient>> {
    let mut recipients = Vec::new();
    for item in value
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ensure!(
            !item.contains(['\n', '\r', '<', '>']) && EmailAddress::is_valid(item),
            "Check the address “{item}”. Use email addresses separated by commas."
        );
        recipients.push(Recipient::new(None, item.into()));
    }
    Ok(recipients)
}

impl Compose {
    pub fn reply(message: &Message) -> Self {
        let to = if message.reply_to.is_empty() {
            message
                .from
                .as_ref()
                .map(Recipient::email)
                .unwrap_or_default()
                .to_owned()
        } else {
            addresses(&message.reply_to)
        };
        Self {
            kind: ComposeKind::Reply(message.id.clone()),
            to,
            subject: if message
                .title()
                .get(..3)
                .is_some_and(|s| s.eq_ignore_ascii_case("re:"))
            {
                message.title().to_string()
            } else {
                format!("Re: {}", message.title())
            },
            ..Self::default()
        }
    }

    pub fn reply_all(message: &Message, account: &str) -> Self {
        Self {
            cc: addresses(&message.reply_copies(account)),
            ..Self::reply(message)
        }
    }

    pub fn forward(message: &Message) -> Self {
        Self {
            kind: ComposeKind::Forward(message.id.clone()),
            subject: format!("Fw: {}", message.title()),
            ..Self::default()
        }
    }

    pub fn edit(message: &Message, detail: &Detail) -> Self {
        Self {
            kind: ComposeKind::Draft(ItemVersion {
                id: message.id.clone(),
                etag: message.etag.clone(),
            }),
            to: addresses(&message.to_recipients),
            cc: addresses(&message.cc_recipients),
            bcc: addresses(&message.bcc_recipients),
            subject: message.subject.clone().unwrap_or_default(),
            text: detail.text.clone(),
            retained_files: detail
                .attachments
                .iter()
                .map(Attachment::filename)
                .collect(),
            files: Vec::new(),
        }
    }

    pub fn validate(&self, send: bool) -> Result<()> {
        let to = recipients(&self.to)?;
        let cc = recipients(&self.cc)?;
        let bcc = recipients(&self.bcc)?;
        ensure!(
            !send || !to.is_empty() || !cc.is_empty() || !bcc.is_empty(),
            "Add a recipient first."
        );
        ensure!(
            !send || !matches!(self.kind, ComposeKind::Reply(_)) || !to.is_empty(),
            "This message has no reply address."
        );
        ensure!(
            !matches!(self.kind, ComposeKind::Reply(_)) || !self.text.trim().is_empty(),
            "Write your reply first."
        );
        ensure!(
            !self.subject.contains(['\r', '\n']),
            "Use a single line for the subject."
        );
        ensure!(
            !self.subject.trim().is_empty()
                || !self.text.trim().is_empty()
                || !self.files.is_empty()
                || !self.retained_files.is_empty(),
            "Add a subject, message or attachment."
        );
        ensure!(
            send || matches!(self.kind, ComposeKind::New | ComposeKind::Draft(_)),
            "Only new messages can be saved as drafts."
        );
        Ok(())
    }

    pub fn attach(&mut self, path: &Path) -> Result<()> {
        // Leave room for base64 expansion and message content in Graph's single POST.
        const MAX_FILES: usize = 2_500_000;
        ensure!(
            matches!(self.kind, ComposeKind::New),
            "Add files when composing a new message."
        );
        let name = path
            .file_name()
            .context("Select a file.")?
            .to_string_lossy()
            .to_string();
        let used: usize = self.files.iter().map(|f| f.data.len()).sum();
        let file = std::fs::File::open(path)?;
        ensure!(file.metadata()?.is_file(), "Select a regular file.");
        let mut bytes = Vec::new();
        file.take((MAX_FILES - used + 1) as u64)
            .read_to_end(&mut bytes)?;
        ensure!(
            used + bytes.len() <= MAX_FILES,
            "Choose files totaling 2.5 MB or less."
        );
        self.files.push(Upload {
            name,
            data: bytes.into(),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_matches_sender_or_subject_case_insensitively() {
        let message = Message {
            subject: Some("Handover".into()),
            from: Some(Recipient::new(Some("Sam".into()), "sam@example.org".into())),
            ..Default::default()
        };
        assert!(message.matches(" sam "));
        assert!(message.matches("HANDOVER"));
        assert!(!message.matches("Thursday"));
    }
    #[test]
    fn reply_prefers_reply_to_over_from() {
        let message = Message {
            id: "x".into(),
            from: Some(Recipient::new(None, "from@example.org".into())),
            reply_to: vec![Recipient::new(None, "list@example.org".into())],
            ..Default::default()
        };
        assert_eq!(Compose::reply(&message).to, "list@example.org");
    }
    #[test]
    fn reply_all_excludes_the_mailbox_duplicates_and_hidden_addresses() {
        let person = |addr: &str| Recipient::new(None, addr.into());
        let message = Message {
            subject: Some("RE: Check-in".into()),
            from: Some(person("from@example.org")),
            reply_to: vec![person("answers@example.org")],
            to_recipients: vec![person("ME@example.org"), person("jo@example.org")],
            cc_recipients: vec![
                person("Jo@EXAMPLE.ORG"),
                person("answers@example.org"),
                person("other@example.org"),
            ],
            bcc_recipients: vec![person("hidden@example.org")],
            ..Default::default()
        };
        let form = Compose::reply_all(&message, "me@example.org");
        assert_eq!(form.to, "answers@example.org");
        assert_eq!(form.cc, "jo@example.org, other@example.org");
        assert!(form.bcc.is_empty());
        assert_eq!(form.subject, "RE: Check-in");
        assert!(form.validate(true).is_err());
    }
    #[test]
    fn sending_requires_valid_recipients_but_drafts_can_be_incomplete() {
        let mut mail = Compose {
            text: "Hello".into(),
            ..Default::default()
        };
        assert!(mail.validate(false).is_ok());
        assert!(mail.validate(true).is_err());
        mail.to = "sam@example.org; jo@example.org".into();
        assert!(mail.validate(true).is_ok());
        mail.cc = "abc\r\nBcc: other@example.org".into();
        assert!(mail.validate(true).is_err());
    }
    #[test]
    fn download_suggests_only_a_filename() {
        let mut item: Attachment =
            serde_json::from_str(r#"{"id":"x","name":"../../folder\\photo.jpg","size":10}"#)
                .unwrap();
        assert_eq!(item.filename(), "photo.jpg");
        item.name = "C:\\exports\\NUL.txt".into();
        assert_eq!(item.filename(), "_NUL.txt");
        item.name = "example\u{202e}gnp\0.exe".into();
        assert_eq!(item.filename(), "example_gnp_.exe");
        item.name = "..".into();
        assert_eq!(item.filename(), "attachment");
    }
}
