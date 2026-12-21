use super::Outlook;
use crate::mail::Folder;
use crate::session::{save_json, Settings};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Personal {
    pub signature: String,
    pub auto_signature: bool,
    pub contacts: Vec<crate::mail::Recipient>,
    pub favorites: Vec<Folder>,
    pub steps: Vec<super::commands::QuickStep>,
}

impl Default for Personal {
    fn default() -> Self {
        Self {
            signature: String::new(),
            auto_signature: false,
            contacts: Vec::new(),
            steps: super::commands::QuickStep::defaults(),
            favorites: vec![Folder::Inbox, Folder::Sent, Folder::Drafts],
        }
    }
}

impl Personal {
    pub fn load(settings: &Settings) -> Self {
        settings
            .local_dir()
            .and_then(|dir| std::fs::read(dir.join("personal.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

impl Outlook {
    pub(super) fn save_personal(&mut self) {
        if self.demo {
            return;
        }
        if let Some(dir) = self.settings.local_dir() {
            if let Err(error) = save_json(&dir.join("personal.json"), &self.personal) {
                self.error = Some(error.to_string());
            }
        }
    }
}
