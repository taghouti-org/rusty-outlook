use super::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::process::Child;
use std::sync::mpsc;

struct Tab {
    target: String,
    session: String,
}

// Only the browser launched with our private pipe can answer these calls.
pub(super) struct Page {
    child: Child,
    input: Option<std::io::PipeWriter>,
    replies: mpsc::Receiver<Value>,
    sequence: u64,
    session: String,
    calendar: Option<Tab>,
    tool: Option<Tab>,
    picker: Option<(Tab, Instant)>,
    signature: Option<(Tab, Instant)>,
    calendar_active: bool,
    hidden: bool,
    cancelled: Arc<AtomicBool>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.input = None;
        browser::close(&mut self.child);
    }
}

impl Page {
    pub fn start(
        dir: &std::path::Path,
        hidden: bool,
        url: &str,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self> {
        let (child, input, output) = browser::launch(dir, hidden)?;
        let (send, replies) = mpsc::sync_channel(4);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(output);
            loop {
                let mut bytes = Vec::new();
                if reader
                    .by_ref()
                    .take(8 * 1024 * 1024)
                    .read_until(0, &mut bytes)
                    .is_err()
                    || bytes.pop() != Some(0)
                {
                    break;
                }
                let Ok(reply) = serde_json::from_slice::<Value>(&bytes) else {
                    break;
                };
                if reply.get("id").is_some() && send.send(reply).is_err() {
                    break;
                }
            }
        });
        let mut page = Self {
            child,
            input: Some(input),
            replies,
            sequence: 0,
            session: String::new(),
            calendar: None,
            tool: None,
            picker: None,
            signature: None,
            calendar_active: false,
            hidden,
            cancelled,
        };
        let start = Instant::now();
        let target = loop {
            let targets = page.call("Target.getTargets", json!({}))?;
            if let Some(target) = targets["targetInfos"].as_array().and_then(|list| {
                list.iter()
                    .find(|t| t["type"] == "page" && t["url"] == "about:blank")
            }) {
                break target["targetId"].clone();
            }
            ensure!(
                start.elapsed() < Duration::from_secs(5),
                "Could not find the Outlook sign-in window."
            );
            std::thread::sleep(Duration::from_millis(100));
        };
        page.session = page.attach(target.as_str().context("Missing Outlook tab.")?)?;
        page.navigate(url)?;
        Ok(page)
    }

    fn attach(&mut self, target: &str) -> Result<String> {
        let attached = self.call(
            "Target.attachToTarget",
            json!({"targetId":target, "flatten":true}),
        )?;
        Ok(attached["sessionId"]
            .as_str()
            .context("Could not connect to the Outlook tab.")?
            .to_owned())
    }

    fn new_tab(&mut self, url: &str) -> Result<Tab> {
        let created = self.call("Target.createTarget", json!({"url":url,"background":true}))?;
        let target = created["targetId"]
            .as_str()
            .context("Could not open Outlook.")?
            .to_owned();
        match self.attach(&target) {
            Ok(session) => Ok(Tab { target, session }),
            Err(error) => {
                let _ = self.call("Target.closeTarget", json!({"targetId":target}));
                Err(error)
            }
        }
    }

    pub fn open_calendar(&mut self, url: &str) -> Result<()> {
        self.calendar = Some(self.new_tab(url)?);
        Ok(())
    }

    pub fn poll_signature(&mut self, url: &str) -> Result<Option<Value>> {
        ensure!(self.hidden, "Outlook is busy.");
        let Some((tab, started)) = self.signature.take() else {
            self.signature = Some((self.new_tab(url)?, Instant::now()));
            return Ok(None);
        };
        // Route only this read to the background tab, without switching the visible view.
        let previous = self.tool.replace(tab);
        let result = self.read("signature", "");
        let tab = std::mem::replace(&mut self.tool, previous).unwrap();
        if result
            .as_ref()
            .is_ok_and(|d| d.is_null() || d["state"] == "login")
            && started.elapsed() < Duration::from_secs(15)
        {
            self.signature = Some((tab, started));
            return Ok(None);
        }
        let _ = self.call("Target.closeTarget", json!({"targetId": tab.target}));
        let data = result?;
        ensure!(
            data["text"].is_string() && data["content"].is_array(),
            "Could not load the Outlook signature."
        );
        Ok(Some(data))
    }

    pub fn open_tool(&mut self, url: &str) -> Result<()> {
        let tab = self.new_tab(url)?;
        self.select_tool(tab)
    }

    fn select_tool(&mut self, tab: Tab) -> Result<()> {
        self.tool = Some(tab);
        if self.hidden {
            if let Err(error) = self.call("Page.bringToFront", json!({})) {
                self.close_tool();
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn open_picker(&mut self, url: &str) -> Result<()> {
        ensure!(self.hidden && self.tool.is_none(), "Outlook is busy.");
        match self.picker.take() {
            Some((tab, _)) => self.select_tool(tab),
            None => self.open_tool(url),
        }
    }

    pub fn park_picker(&mut self) {
        self.picker = self.tool.take().map(|tab| (tab, Instant::now()));
        let _ = self.call("Page.bringToFront", json!({}));
    }

    pub fn expire_picker(&mut self) {
        if self
            .picker
            .as_ref()
            .is_some_and(|(_, last)| last.elapsed() >= Duration::from_secs(60))
        {
            self.close_picker();
        }
    }

    pub fn close_picker(&mut self) {
        if let Some((tab, _)) = self.picker.take() {
            let _ = self.call("Target.closeTarget", json!({"targetId":tab.target}));
        }
    }

    pub fn close_tool(&mut self) {
        if let Some(tab) = self.tool.take() {
            let _ = self.call("Target.closeTarget", json!({"targetId":tab.target}));
        } else {
            let _ = self.call("Emulation.clearDeviceMetricsOverride", json!({}));
        }
        if self.hidden {
            let _ = self.call("Page.bringToFront", json!({}));
        }
    }

    pub fn close_calendar(&mut self) {
        self.calendar_active = false;
        if let Some(tab) = self.calendar.take() {
            let _ = self.call("Target.closeTarget", json!({"targetId":tab.target}));
        }
    }

    pub fn select_calendar(&mut self, calendar: bool) -> Result<()> {
        if self.calendar_active != calendar {
            self.calendar_active = calendar;
            // Let the active page render normally without raising a visible window.
            if self.hidden {
                self.call("Page.bringToFront", json!({}))?;
            }
        }
        Ok(())
    }

    pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sequence += 1;
        let timeout =
            Duration::from_millis(params["timeout"].as_u64().unwrap_or(0).max(28_000) + 2_000);
        let mut request = json!({"id": self.sequence, "method":method, "params":params});
        if !self.session.is_empty() && !method.starts_with("Target.") {
            request["sessionId"] = if let Some(tab) = &self.tool {
                json!(tab.session)
            } else if self.calendar_active {
                json!(
                    self.calendar
                        .as_ref()
                        .context("Calendar tab is closed.")?
                        .session
                )
            } else {
                json!(self.session)
            };
        }
        let mut bytes = serde_json::to_vec(&request)?;
        bytes.push(0);
        self.input
            .as_mut()
            .context("Sign-in window closed.")?
            .write_all(&bytes)
            .context("The Outlook window closed.")?;
        let start = Instant::now();
        loop {
            ensure!(
                !self.cancelled.load(Ordering::Relaxed),
                "Sign-in cancelled."
            );
            let mut reply = match self.replies.recv_timeout(Duration::from_millis(150)) {
                Ok(reply) => reply,
                Err(mpsc::RecvTimeoutError::Timeout) if start.elapsed() < timeout => continue,
                Err(_) => bail!("The Outlook window closed or stopped responding."),
            };
            if reply["id"] != self.sequence {
                continue;
            }
            if reply.get("error").is_some() {
                // A redirect can replace the document while a readiness probe is running.
                if method == "Runtime.evaluate" && reply["error"]["code"] == -32000 {
                    return Ok(Value::Null);
                }
                bail!("The browser could not complete {method}.");
            }
            return Ok(reply["result"].take());
        }
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }

    pub fn closed(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub fn minimize(&mut self) -> Result<()> {
        let window = self.call("Browser.getWindowForTarget", json!({}))?;
        self.call(
            "Browser.setWindowBounds",
            json!({
                "windowId":window["windowId"], "bounds":{"windowState":"minimized"}
            }),
        )?;
        Ok(())
    }

    pub fn new_window(&mut self, url: &str) -> Result<()> {
        self.call("Target.createTarget", json!({"url":url,"newWindow":true}))?;
        Ok(())
    }

    pub fn navigate(&mut self, url: &str) -> Result<()> {
        let response = self.call("Page.navigate", json!({"url":url}))?;
        ensure!(
            response.get("errorText").is_none(),
            "Could not load Outlook. Check your connection."
        );
        Ok(())
    }

    pub fn watch(&mut self, calendar: bool) -> Result<Value> {
        let previous = std::mem::replace(&mut self.calendar_active, calendar);
        let result = if calendar {
            self.read("calendar", "0")
        } else {
            self.read("watch", "")
        };
        self.calendar_active = previous;
        result
    }

    pub fn read(&mut self, action: &str, id: &str) -> Result<Value> {
        self.run(action, id, Value::Null)
    }

    pub fn run(&mut self, action: &str, id: &str, args: Value) -> Result<Value> {
        let script = if action == "event" {
            include_str!("event.js")
        } else if action == "calendar" {
            include_str!("calendar.js")
        } else {
            include_str!("mail.js")
        };
        let handler = match action {
            "open" | "inspect" | "expand" | "download" => include_str!("reader.js"),
            "prepare" | "send" => include_str!("compose.js"),
            "signature" => include_str!("signature.js"),
            "upload" => include_str!("upload.js"),
            "draft" => include_str!("draft.js"),
            "change" => include_str!("change.js"),
            "folder" | "createFolder" | "tab" | "sort" => include_str!("folders.js"),
            "search" | "suggest" => include_str!("search.js"),
            _ => "null",
        };
        let content = match action {
            "open" | "expand" | "signature" => include_str!("content.js"),
            _ => "null",
        };
        let expression = format!(
            "({})({},{},{},{args},{handler},{content})",
            script,
            json!(action),
            json!(id),
            json!(work_origin())
        );
        self.evaluate_with_timeout(&expression, if action == "prepare" { 60000 } else { 15000 })
    }

    pub(super) fn evaluate(&mut self, expression: &str) -> Result<Value> {
        self.evaluate_with_timeout(expression, 15000)
    }

    fn evaluate_with_timeout(&mut self, expression: &str, timeout: u32) -> Result<Value> {
        let mut output = self.call(
            "Runtime.evaluate",
            json!({
                "expression":expression, "returnByValue":true, "awaitPromise":true, "timeout":timeout
            }),
        )?;
        ensure!(
            output.get("exceptionDetails").is_none(),
            "Outlook’s layout could not be read."
        );
        Ok(output["result"]["value"].take())
    }

    pub fn download(&mut self, message: &str, file: &str, path: &std::path::Path) -> Result<()> {
        let dir = tempfile::tempdir()?;
        self.call(
            "Browser.setDownloadBehavior",
            json!({
                "behavior":"allow", "downloadPath":dir.path()
            }),
        )?;
        let result = (|| {
            let data = self.run("download", message, json!(file))?;
            let name = data["name"]
                .as_str()
                .context("Reopen the message to download this attachment.")?;
            ensure!(
                name == crate::mail::download_name(name),
                "Unsupported attachment filename."
            );
            let received = dir.path().join(name);
            let start = Instant::now();
            // Chromium renames a partial download when it finishes.
            while !received.is_file() {
                ensure!(
                    !self.cancelled.load(Ordering::Relaxed)
                        && start.elapsed() < Duration::from_secs(30),
                    "Outlook did not finish downloading this attachment."
                );
                std::thread::sleep(Duration::from_millis(100));
            }
            crate::service::save_file(path, |out| {
                std::io::copy(&mut std::fs::File::open(received)?, out)?;
                Ok(())
            })
        })();
        self.call("Browser.setDownloadBehavior", json!({"behavior":"default"}))?;
        result
    }
}
