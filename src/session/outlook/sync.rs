use super::*;

#[derive(Default)]
pub(super) struct Live {
    baseline: Option<Messages>,
    pub silence: bool,
}

fn inbox_count(page: &Messages) -> Option<usize> {
    let inbox = page.folders.iter().find(|f| f.folder == Folder::Inbox)?;
    // Outlook shows no number at zero. Only trust that when it does show numbers elsewhere.
    inbox
        .unread
        .or_else(|| page.folders.iter().any(|f| f.unread.is_some()).then_some(0))
}

impl Live {
    pub fn reset(&mut self, page: &Messages, paged: bool) {
        self.baseline = (!paged && page.query.is_empty()).then(|| page.clone());
        self.silence = false;
    }

    fn observe(&mut self, page: Messages) -> Option<(Messages, bool)> {
        let old = self.baseline.as_ref()?;
        let quiet = std::mem::take(&mut self.silence);
        if &page == old || page.folder != old.folder || page.tab != old.tab {
            return None;
        }
        let arrived = !quiet
            && match (inbox_count(old), inbox_count(&page)) {
                (Some(before), Some(after)) => after > before,
                _ => {
                    page.folder == Folder::Inbox
                        && page.items.iter().find(|m| !m.pinned).is_some_and(|new| {
                            !new.is_read
                                && !old
                                    .items
                                    .iter()
                                    .any(|m| m.id == new.id && m.body_preview == new.body_preview)
                        })
                }
            };
        self.baseline = Some(page.clone());
        Some((page, arrived))
    }
}

impl Settings {
    fn signature_path(&self) -> Option<PathBuf> {
        Some(self.local_dir()?.join("signature.json"))
    }

    fn signature_data(&self) -> Option<serde_json::Value> {
        let file = std::fs::read(self.signature_path()?).ok()?;
        let data: serde_json::Value = serde_json::from_slice(&file).ok()?;
        if self.name.is_empty()
            || data["account"] != self.name
            || !data["content"].is_array()
            || !data["text"].is_string()
        {
            return None;
        }
        Some(data)
    }

    pub fn cached_signature(&self) -> Option<Detail> {
        serde_json::from_value(self.signature_data()?).ok()
    }

    fn save_signature(&self, mut data: serde_json::Value) -> Result<()> {
        if let Some(path) = self.signature_path() {
            data["account"] = json!(self.name);
            if self.signature_data().as_ref() != Some(&data) {
                save_json(&path, &data)?;
            }
        }
        Ok(())
    }
}

impl OutlookSession {
    pub fn poll_signature(&mut self, save_failed: impl FnOnce()) -> Result<Option<Detail>> {
        let url = self.url("mail", "options/accounts-category/signatures-subcategory");
        let Some(data) = self.page()?.poll_signature(&url)? else {
            return Ok(None);
        };
        self.verify_mailbox(
            data["account"]
                .as_str()
                .context("Missing Outlook account.")?,
        )?;
        // Keep the bounded PNG data before the UI converts the images to textures.
        let detail = Detail::deserialize(&data)?;
        if self.settings.save_signature(data).is_err() {
            save_failed();
        }
        Ok(Some(detail))
    }

    pub fn changes(&mut self) -> Result<Option<(Messages, bool)>> {
        if let Some(page) = &mut self.page {
            page.expire_picker();
        }
        if self.viewing || self.composing || self.embedded.is_some() || self.live.baseline.is_none()
        {
            return Ok(None);
        }
        let data = self.page()?.watch(false)?;
        if data["state"] != "mail" {
            return Ok(None);
        }
        let page = Self::messages(&self.folder, data, String::new())?;
        Ok(self.live.observe(page))
    }

    pub(super) fn messages(
        folder: &Folder,
        mut data: serde_json::Value,
        query: String,
    ) -> Result<Messages> {
        let mut items: Vec<crate::mail::Message> = serde_json::from_value(data["items"].take())?;
        if *folder == Folder::Drafts && query.is_empty() {
            for item in &mut items {
                item.is_draft = true;
            }
        }
        let tab = if *folder == Folder::Inbox && query.is_empty() {
            serde_json::from_value(data["tab"].take())?
        } else {
            None
        };
        Ok(Messages {
            items,
            folder: folder.clone(),
            tab,
            folders: serde_json::from_value(data["folders"].take())?,
            query,
            next: data["next"].as_str().map(str::to_owned),
        })
    }
}

#[test]
fn signature_survives_restart_only_in_its_remembered_account() -> Result<()> {
    let mut settings = Settings {
        name: "ada@example.org".into(),
        remember: true,
        ..Default::default()
    };
    let _profile = browser::profile(&mut settings, false)?;
    let file = settings.signature_path().unwrap();
    let data = json!({
        "text": "Ada",
        "content": [
            {"text":"Ada", "bold":true, "link":"https://example.org"},
            {"image":base64::engine::general_purpose::STANDARD.encode(crate::ICON_PNG)}
        ]
    });
    settings.save_signature(data.clone())?;
    let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&settings)?)?;
    let preview = restored.cached_signature().unwrap();
    assert_eq!(preview.text, "Ada");
    assert!(preview.content[0].bold && preview.content[1].image.is_some());
    assert_eq!(preview.content[0].link, "https://example.org");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata()?.permissions().mode() & 0o077, 0);
    }
    let mut other = settings.clone();
    other.name = "different@example.org".into();
    assert!(other.cached_signature().is_none());
    other.remember = false;
    other.save_signature(data)?;
    assert!(other.cached_signature().is_none());
    assert!(restored.cached_signature().is_some());
    std::fs::write(&file, "{")?;
    assert!(restored.cached_signature().is_none());
    restored.save_signature(json!({"text":"", "content":[]}))?;
    assert!(restored.cached_signature().unwrap().text.is_empty());
    Ok(())
}

#[test]
fn refresh_paging_and_manual_unread_do_not_notify() {
    use crate::mail::{FolderEntry, Message};
    let mut live = Live::default();
    let mut page = Messages {
        folders: vec![FolderEntry {
            folder: Folder::Inbox,
            unread: Some(1),
        }],
        ..Default::default()
    };
    live.reset(&page, false);
    assert!(live.observe(page.clone()).is_none());
    page.items.push(Message {
        id: "new".into(),
        ..Default::default()
    });
    page.folders[0].unread = Some(2);
    assert!(live.observe(page.clone()).unwrap().1);
    assert!(live.observe(page.clone()).is_none());
    live.silence = true;
    page.folders[0].unread = Some(3);
    assert!(!live.observe(page.clone()).unwrap().1);
    page.folder = Folder::Archive;
    page.folders.push(FolderEntry {
        folder: Folder::Trash,
        unread: Some(9),
    });
    page.folders[0].unread = None;
    live.reset(&page, false);
    page.folders[0].unread = Some(1);
    assert!(
        live.observe(page.clone()).unwrap().1,
        "the first unread message counts too"
    );
    live.reset(&page, true);
    page.folders[0].unread = Some(4);
    assert!(live.observe(page).is_none());
}
