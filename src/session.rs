use anyhow::{bail, ensure, Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod browser;
mod outlook;
pub use outlook::OutlookSession;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    pub choose_account: bool,
    pub personal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_id: Option<String>,
    pub remember: bool,
    pub name: String,
}

pub fn config_dir() -> Result<PathBuf> {
    Ok(ProjectDirs::from("com", "Max-Gulda", "Rusty Outlook")
        .context("Could not locate your configuration folder.")?
        .config_dir()
        .to_owned())
}

pub fn save_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let directory = path.parent().context("Missing settings directory.")?;
    std::fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    let mut buffer = std::io::BufWriter::new(&mut file);
    serde_json::to_writer_pretty(&mut buffer, data)?;
    buffer.flush()?;
    drop(buffer);
    file.persist(path)?;
    Ok(())
}

impl Settings {
    pub fn new_account() -> Self {
        Self {
            choose_account: true,
            ..Default::default()
        }
    }

    fn path() -> Result<PathBuf> {
        Ok(config_dir()?.join("settings.json"))
    }

    pub fn stored() -> Self {
        let mut settings: Self = Self::path()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        settings.remember &= settings.local_dir().is_some();
        settings
    }

    pub fn local_dir(&self) -> Option<PathBuf> {
        let profile = browser::saved_path(self.profile_id.as_deref()?).ok()?;
        (self.remember && profile.symlink_metadata().ok()?.is_dir()).then(|| profile.join("rusty"))
    }

    pub fn same_profile(&self, other: &Self) -> bool {
        self.profile_id.is_some() && self.profile_id == other.profile_id
    }

    pub fn saved_accounts() -> Vec<Self> {
        let mut accounts = Vec::new();
        let primary = Self::stored();
        if primary.remember {
            accounts.push(primary);
        }
        let Ok(dirs) = browser::root().and_then(|root| Ok(std::fs::read_dir(root)?)) else {
            return accounts;
        };
        for entry in dirs.flatten() {
            if !entry.file_type().is_ok_and(|f| f.is_dir()) {
                continue;
            }
            let path = entry.path().join("rusty/account.json");
            let Some(account) = std::fs::read(path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            else {
                continue;
            };
            if account.local_dir() == Some(entry.path().join("rusty"))
                && !accounts.iter().any(|a| a.same_profile(&account))
            {
                accounts.push(account);
            }
        }
        accounts
    }

    fn save(&self) -> Result<()> {
        if let Some(dir) = self.local_dir() {
            save_json(&dir.join("account.json"), self)?;
            let primary = Self::stored();
            if !primary.remember || self.same_profile(&primary) {
                save_json(&Self::path()?, self)?;
            }
        }
        Ok(())
    }

    pub fn forget(&mut self) -> Result<()> {
        let primary = self.same_profile(&Self::stored());
        if let Some(id) = &self.profile_id {
            browser::remove(id)?;
        }
        *self = Self::default();
        if primary {
            let next = Self::saved_accounts()
                .into_iter()
                .next()
                .unwrap_or_default();
            save_json(&Self::path()?, &next)?;
        }
        Ok(())
    }
}

#[test]
fn mcp_access_is_private_to_one_profile_and_revocable() -> Result<()> {
    use crate::mcp::Server;
    let mut account = Settings {
        remember: true,
        name: "One".into(),
        ..Default::default()
    };
    let _profile = browser::profile(&mut account, false)?;
    let file = account.local_dir().unwrap().join("mcp.json");
    let (commands, _requests) = std::sync::mpsc::channel();
    assert!(Server::restore(&account, commands.clone())?.is_none());
    let mut server = Server::enable(&account, commands.clone())?;
    assert!(!server.open_unread());
    server.set_unread(&account, true)?;
    let token = server.token().to_owned();
    drop(server);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata()?.permissions().mode() & 0o077, 0);
    }
    let restored = Server::restore(&account, commands.clone())?.unwrap();
    assert!(restored.token() == token && restored.open_unread());
    drop(restored);
    let mut other = account.clone();
    other.name = "Two".into();
    assert!(Server::restore(&other, commands.clone()).is_err());
    let _other = browser::profile(&mut other, false)?;
    assert!(Server::restore(&other, commands.clone())?.is_none());
    Server::disable(&account)?;
    assert!(!file.exists());
    assert!(Server::restore(&account, commands.clone())?.is_none());
    let new = Server::enable(&account, commands)?;
    assert!(token != new.token() && !new.open_unread());
    Ok(())
}
