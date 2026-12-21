use super::{icon, style::*, Compose, Editor, Outlook};
use crate::session::save_json;
use anyhow::{Context as _, Result};
use eframe::egui::*;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Recovery {
    file: Option<PathBuf>,
    last: Option<Compose>,
    checked: Option<Instant>,
    pending: Option<JoinHandle<Result<()>>>,
}

fn read(path: &Path) -> Result<Compose> {
    let mut form: Compose = serde_json::from_slice(&std::fs::read(path)?)?;
    form.check_files()?;
    form.styles.truncate(form.text.chars().count());
    Ok(form)
}

impl Recovery {
    fn wait(&mut self) -> Result<()> {
        if let Some(task) = self.pending.take() {
            if let Err(error) = task
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Draft writer stopped.")))
            {
                self.last = None;
                return Err(error).context("Could not save your local draft.");
            }
        }
        Ok(())
    }

    fn save(&mut self, root: &Path, form: &Compose, force: bool) -> Result<()> {
        if !force
            && (self
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
                || self.pending.as_ref().is_some_and(|w| !w.is_finished()))
        {
            return Ok(());
        }
        self.checked = Some(Instant::now());
        self.wait()?;
        if self.last.as_ref() != Some(form)
            && (self.file.is_some()
                || !form.to.is_empty()
                || !form.cc.is_empty()
                || !form.bcc.is_empty()
                || !form.subject.is_empty()
                || !form.text.is_empty()
                || !form.files.is_empty())
        {
            let path = self
                .file
                .get_or_insert_with(|| {
                    root.join(format!("{}.json", chrono::Utc::now().timestamp_micros()))
                })
                .clone();
            let mut snapshot = form.clone();
            self.last = Some(form.clone());
            self.pending = Some(std::thread::spawn(move || {
                if snapshot.styles.iter().all(|s| *s == 0) {
                    snapshot.styles.clear();
                }
                save_json(&path, &snapshot)
            }));
        }
        if force {
            self.wait()?;
        }
        Ok(())
    }

    pub fn matches(&self, form: &Compose) -> bool {
        self.last.as_ref() == Some(form)
    }

    pub fn saved(&self) -> bool {
        self.last.is_some() && self.pending.is_none()
    }

    fn remove(mut self) -> Result<()> {
        self.wait()?;
        if let Some(file) = self.file.take() {
            if file.try_exists()? {
                std::fs::remove_file(file)?;
            }
        }
        Ok(())
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        let _ = self.wait();
    }
}

pub(super) struct LocalDraft {
    file: PathBuf,
    title: String,
    recipient: String,
}

impl Outlook {
    pub(super) fn remove_recovery(&mut self) {
        if let Err(error) = std::mem::take(&mut self.recovery).remove() {
            self.error = Some(format!("{} {error}", t("Could not clear the local draft.")));
        }
    }

    pub(super) fn autosave(&mut self, ctx: &Context, close: bool) {
        if self.demo {
            return;
        }
        let Some(Editor::Letter(form)) = &self.editor else {
            return;
        };
        let Some(root) = self.settings.local_dir() else {
            return;
        };
        match self.recovery.save(&root.join("drafts"), form, close) {
            Err(error) => self.error = Some(format!("{error:#}")),
            Ok(()) if close => {
                if self.recovery.saved() {
                    self.editor = None;
                    self.recovery = Recovery::default();
                    self.tell(t("Saved on this device. Open Local drafts to continue."));
                } else {
                    self.error = Some(t("Write something before saving a draft.").into());
                }
            }
            Ok(()) => ctx.request_repaint_after(Duration::from_secs(1)),
        }
    }

    pub(super) fn show_drafts(&mut self) {
        let Some(dir) = self.settings.local_dir() else {
            return;
        };
        let root = dir.join("drafts");
        let load = || -> Result<Vec<LocalDraft>> {
            let mut drafts = Vec::new();
            if root.try_exists()? {
                for file in std::fs::read_dir(root)? {
                    let file = file?;
                    let path = file.path();
                    if !file.file_type()?.is_file() || path.extension().is_none_or(|s| s != "json")
                    {
                        continue;
                    }
                    #[derive(serde::Deserialize)]
                    struct Summary {
                        subject: String,
                        to: String,
                    }
                    let summary = serde_json::from_slice::<Summary>(&std::fs::read(&path)?)?;
                    drafts.push(LocalDraft {
                        file: path,
                        title: summary.subject,
                        recipient: summary.to,
                    });
                }
            }
            drafts.sort_by(|a, b| b.file.cmp(&a.file));
            Ok(drafts)
        };
        match load() {
            Ok(drafts) => self.local_drafts = Some(drafts),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(super) fn local_drafts(&mut self, ctx: &Context) {
        let Some(drafts) = &self.local_drafts else {
            return;
        };
        let mut close = false;
        let modal = Modal::new(Id::new("local drafts")).show(ctx, |ui| {
            ui.set_width(420.);
            ui.horizontal(|ui| {
                ui.label(title(t("Local drafts")));
                if tool(ui, icon::X, t("Close")).clicked() {
                    close = true;
                }
            });
            if drafts.is_empty() {
                ui.label(muted(t("No drafts saved on this device.")));
            }
            ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                for draft in drafts {
                    let subject = if draft.title.trim().is_empty() {
                        t("(No subject)")
                    } else {
                        &draft.title
                    };
                    if ui
                        .add(Button::new(format!("{}    {}", subject, draft.recipient)).truncate())
                        .clicked()
                    {
                        match read(&draft.file) {
                            Ok(form) => {
                                self.recovery.file = Some(draft.file.clone());
                                self.recovery.last = Some(form.clone());
                                self.editor = Some(Editor::Letter(form));
                            }
                            Err(error) => self.error = Some(error.to_string()),
                        }
                        close = true;
                    }
                }
            });
        });
        if close || modal.should_close() {
            self.local_drafts = None;
        }
    }
}

#[test]
fn autosave_restores_formatting_recipients_and_attachments_then_clears_only_this_draft() {
    use crate::mail::{Upload, BOLD};
    let root = tempfile::tempdir().unwrap();
    let mut recovery = Recovery::default();
    let mut form = Compose {
        subject: "Start".into(),
        to: "pat@example.org".into(),
        text: "Å".into(),
        styles: vec![BOLD],
        files: vec![Upload {
            name: "test.txt".into(),
            data: b"abc".to_vec().into(),
        }],
        ..Default::default()
    };
    recovery.save(root.path(), &form, true).unwrap();
    let path = recovery.file.clone().unwrap();
    assert!(read(&path).unwrap() == form);
    form.subject = "Updated".into();
    recovery.save(root.path(), &form, true).unwrap();
    assert!(read(&path).unwrap() == form);
    let mut other = Recovery::default();
    other.save(root.path(), &form, true).unwrap();
    recovery.remove().unwrap();
    assert!(!path.exists() && other.file.as_ref().unwrap().is_file());
}
