use crate::text::{date, t};
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Local, Utc};
use email_address::EmailAddress;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

#[derive(Default, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Date,
    Sender,
    Size,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Folder {
    #[default]
    Inbox,
    Drafts,
    Sent,
    Archive,
    Junk,
    Trash,
    Snoozed,
    Custom(String),
}

impl Folder {
    pub const ALL: [Folder; 7] = [
        Self::Inbox,
        Self::Drafts,
        Self::Sent,
        Self::Archive,
        Self::Junk,
        Self::Trash,
        Self::Snoozed,
    ];

    pub fn id(&self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Drafts => "drafts",
            Self::Sent => "sentitems",
            Self::Archive => "archive",
            Self::Junk => "junkemail",
            Self::Trash => "deleteditems",
            Self::Snoozed => "snoozed",
            // Only Outlook's own tree control resolves a custom folder name.
            Self::Custom(_) => "inbox",
        }
    }

    pub fn display(&self) -> &str {
        match self {
            Self::Custom(name) => name,
            _ => t(self.label()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Inbox => "Inbox",
            Self::Drafts => "Drafts",
            Self::Sent => "Sent",
            Self::Archive => "Archive",
            Self::Junk => "Junk",
            Self::Trash => "Deleted",
            Self::Snoozed => "Snoozed",
            Self::Custom(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolderEntry {
    pub folder: Folder,
    pub unread: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InboxTab {
    Focused,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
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
    pub displayed_time: Option<String>,
    #[serde(default)]
    pub is_read: bool,
    #[serde(default)]
    pub is_draft: bool,
    #[serde(default)]
    pub has_attachments: bool,
    pub body_preview: Option<String>,
    pub flag: Option<Flag>,
    #[serde(default)]
    pub pinned: bool,
    pub snoozed_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub categories: Vec<String>,
    pub size: Option<u64>,
    pub tab: Option<InboxTab>,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flag {
    pub flag_status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    pub email_address: Address,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
            .unwrap_or_else(|| t("Unknown"))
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
    pub fn categorize(&mut self, name: &str, on: bool) {
        self.categories.retain(|c| !c.eq_ignore_ascii_case(name));
        if on {
            self.categories.push(name.into());
        }
    }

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
            .unwrap_or_else(|| t("(No subject)"))
    }

    pub fn sender(&self) -> &str {
        self.from
            .as_ref()
            .map(Recipient::name)
            .unwrap_or_else(|| t("Unknown sender"))
    }

    pub fn correspondent(&self, folder: &Folder) -> &str {
        if self.is_draft || *folder == Folder::Sent {
            self.to_recipients
                .first()
                .map(Recipient::name)
                .unwrap_or_else(|| t("No recipient"))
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
            return self.displayed_time.clone().unwrap_or_default();
        };
        let local = timestamp.with_timezone(&Local);
        if full {
            format!(
                "{}  ·  {}",
                date(local.date_naive(), "%a, %e %b %Y"),
                local.format("%H:%M")
            )
        } else if local.date_naive() == Local::now().date_naive() {
            local.format("%H:%M").to_string()
        } else {
            date(local.date_naive(), "%b %-d")
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Detail {
    pub id: String,
    pub text: String,
    pub content: Vec<Part>,
    pub expandable: bool,
    pub styles: Vec<u8>,
    pub invitation: bool,
    pub read: Option<bool>,
    pub attachments: Vec<Attachment>,
    /// "To: …" and "Cc: …" as Outlook shows them.
    pub recipients: Vec<String>,
    /// The browser can draw this message as HTML.
    #[serde(skip)]
    pub html: bool,
    #[serde(skip)]
    pub drawn: Option<crate::view::Document>,
    /// The last pane width that was requested, so a failure isn't retried forever.
    #[serde(skip)]
    pub asked: (u32, bool),
    #[serde(skip)]
    pub plain: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub section: bool,
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub heading: bool,
    pub link: String,
    #[serde(default, deserialize_with = "inline_image", skip_serializing)]
    pub image: Option<eframe::egui::ColorImage>,
    #[serde(skip)]
    pub texture: Option<eframe::egui::TextureHandle>,
}

// Decode the browser's bounded canvas output on the mailbox worker.
fn inline_image<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<eframe::egui::ColorImage>, D::Error> {
    use base64::Engine;
    let png = String::deserialize(input)?;
    Ok(base64::engine::general_purpose::STANDARD
        .decode(png)
        .ok()
        .and_then(|bytes| eframe::icon_data::from_png_bytes(&bytes).ok())
        .map(|image| {
            eframe::egui::ColorImage::from_rgba_unmultiplied(
                [image.width as usize, image.height as usize],
                &image.rgba,
            )
        }))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
}

impl Attachment {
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

pub const MAX_UPLOAD: usize = 25_000_000;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Upload {
    pub name: String,
    #[serde(with = "file_bytes")]
    pub data: Arc<[u8]>,
}

mod file_bytes {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    pub fn serialize<S: serde::Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Arc<[u8]>, D::Error> {
        let data = String::deserialize(d)?;
        STANDARD
            .decode(data)
            .map(Arc::from)
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComposeKind {
    #[default]
    New,
    Reply(String),
    ReplyAll(String),
    Forward(String),
    Draft(String),
}

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;

pub fn runs<'a>(text: &'a str, styles: &'a [u8]) -> impl Iterator<Item = (&'a str, u8)> + 'a {
    let mut chars = text.char_indices().enumerate().peekable();
    let style = |index: usize| styles.get(index).copied().unwrap_or_default();
    std::iter::from_fn(move || {
        let (index, (start, _)) = chars.next()?;
        let bits = style(index);
        while chars.peek().is_some_and(|(next, _)| style(*next) == bits) {
            chars.next();
        }
        let end = chars.peek().map_or(text.len(), |(_, (end, _))| *end);
        Some((&text[start..end], bits))
    })
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compose {
    pub kind: ComposeKind,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub text: String,
    pub files: Vec<Upload>,
    pub retained_files: Vec<String>,
    pub styles: Vec<u8>,
    #[serde(skip)]
    pub typing_style: u8,
    pub receipt: bool,
    pub omit_signature: bool,
}

pub fn valid_address(value: &str) -> bool {
    !value.contains(['\n', '\r', ',', ';', '<', '>']) && EmailAddress::is_valid(value)
}

pub fn recipients(value: &str) -> Result<Vec<Recipient>> {
    let mut recipients = Vec::new();
    for item in value
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ensure!(
            valid_address(item),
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
            kind: ComposeKind::ReplyAll(message.id.clone()),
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
            kind: ComposeKind::Draft(message.id.clone()),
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
            styles: detail.styles.clone(),
            ..Default::default()
        }
    }

    pub fn validate(&self, send: bool) -> Result<()> {
        self.check_files()?;
        let reply = matches!(self.kind, ComposeKind::Reply(_) | ComposeKind::ReplyAll(_));
        let to = recipients(&self.to)?;
        let cc = recipients(&self.cc)?;
        let bcc = recipients(&self.bcc)?;
        ensure!(
            !send || !to.is_empty() || !cc.is_empty() || !bcc.is_empty(),
            "Add a recipient first."
        );
        ensure!(
            !send || !reply || !to.is_empty(),
            "This message has no reply address."
        );
        ensure!(
            !reply || !self.text.trim().is_empty(),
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

    pub fn validate_live(&self) -> Result<()> {
        self.check_files()?;
        // Outlook resolves the original recipients, including Reply-To and lists.
        if matches!(self.kind, ComposeKind::Reply(_) | ComposeKind::ReplyAll(_)) {
            ensure!(!self.text.trim().is_empty(), "Write your reply first.");
            return Ok(());
        }
        self.validate(true)
    }

    pub fn check_files(&self) -> Result<()> {
        let mut names = std::collections::HashSet::new();
        let mut total = 0;
        for file in &self.files {
            ensure!(
                file.name == download_name(&file.name) && names.insert(file.name.to_lowercase()),
                "Use unique attachment filenames without special characters."
            );
            total += file.data.len();
            ensure!(total <= MAX_UPLOAD, "Choose files totaling 25 MB or less.");
        }
        Ok(())
    }

    pub fn attach(&mut self, path: &Path) -> Result<()> {
        let name = path
            .file_name()
            .context("Select a file.")?
            .to_string_lossy()
            .to_string();
        let used: usize = self.files.iter().map(|f| f.data.len()).sum();
        let meta = std::fs::metadata(path)?;
        ensure!(meta.is_file(), "Select a regular file.");
        let remaining = MAX_UPLOAD.saturating_sub(used);
        ensure!(
            meta.len() <= remaining as u64,
            "Choose files totaling 25 MB or less."
        );
        let file = std::fs::File::open(path)?;
        ensure!(file.metadata()?.is_file(), "Select a regular file.");
        let mut bytes = Vec::new();
        file.take(remaining as u64 + 1).read_to_end(&mut bytes)?;
        self.files.push(Upload {
            name,
            data: bytes.into(),
        });
        if let Err(error) = self.check_files() {
            self.files.pop();
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attachments_allow_larger_files_without_replacing_a_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.pdf");
        let mut form = Compose::default();
        std::fs::File::create(&file)
            .unwrap()
            .set_len(3_000_000)
            .unwrap();
        form.attach(&file).unwrap();
        assert!(form.attach(&file).is_err());
        let big = dir.path().join("big.pdf");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(22_000_001)
            .unwrap();
        assert!(form.attach(&big).is_err());
        assert_eq!(form.files.len(), 1);
        assert_eq!(form.files[0].data.len(), 3_000_000);
    }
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
