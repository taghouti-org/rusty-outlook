use super::*;
use crate::view::{Frame, Input, Pointer, Update, View};
use eframe::egui::{ColorImage, Key, Modifiers};
use serde_json::Value;

pub(super) struct Embedded {
    view: View,
    size: [u32; 2],
    last: Value,
    loading: Instant,
}

impl OutlookSession {
    pub(super) fn show(&mut self, view: View) -> Result<Reply> {
        self.mail()?;
        let url = match &view {
            View::Calendars => Some(self.url("calendar", "view/week")),
            View::Appointment { date, id, action } => {
                self.open_appointment(*date, id, *action)?;
                None
            }
            View::ReviewEvent(_) => bail!("Open the event editor first."),
            View::Prepared(_) => bail!("Prepare your message first."),
            View::Rules => Some(self.url("mail", "options/mail/rules")),
            View::People => Some(self.url("people", "")),
            View::Tasks => Some(if self.settings.personal {
                "https://to-do.live.com/tasks/".into()
            } else {
                "https://to-do.office.com/tasks/".into()
            }),
            View::Shared(address) => {
                ensure!(
                    !self.settings.personal && valid_mailbox(address),
                    "Enter a shared mailbox address for a work or school account."
                );
                Some(self.url("mail", &format!("{address}/inbox")))
            }
            View::Original(id) | View::Invitation(id) => {
                let result = self.mail()?.read("open", id)?;
                ensure!(result["state"] == "opened", "Reopen the message first.");
                None
            }
            View::Draft(id) => {
                ensure!(
                    self.folder == Folder::Drafts && self.query.is_empty(),
                    "Open the message in Drafts first."
                );
                self.composing = true;
                let result = self.mail()?.read("draft", id)?;
                ensure!(
                    result["state"] == "editing",
                    "Could not open this draft. Refresh Drafts and try again."
                );
                None
            }
        };
        if let Some(url) = url {
            self.page()?.open_tool(&url)?;
        }
        Ok(self.embed(view))
    }

    pub(super) fn embed(&mut self, view: View) -> Reply {
        self.embedded = Some(Embedded {
            view: view.clone(),
            size: [0, 0],
            last: Value::Null,
            loading: Instant::now(),
        });
        Reply::Showing(view)
    }

    pub(super) fn back(&mut self) -> Result<Reply> {
        let calendar = self.embedded.take().is_some_and(|v| {
            matches!(
                v.view,
                View::Appointment { .. } | View::Calendars | View::ReviewEvent(_)
            )
        });
        if let Some(page) = self.page.as_mut() {
            page.close_tool();
        }
        if calendar {
            self.discard_calendar();
        }
        Ok(Reply::Returned)
    }
}

fn valid_mailbox(address: &str) -> bool {
    email_address::EmailAddress::is_valid(address)
        && address
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@_+.-".contains(&b))
}

impl Embedded {
    fn bounds(&self, page: &mut Page, copy: bool) -> Result<Value> {
        let area = match self.view {
            View::Calendars | View::Appointment { .. } | View::ReviewEvent(_) => "calendar",
            View::Tasks => "tasks",
            View::People => "people",
            _ => "mail",
        };
        let original = match &self.view {
            View::Original(id) => id.as_str(),
            _ => "",
        };
        page.evaluate(&format!(
            "({})({},{},{},{copy})",
            include_str!("view.js"),
            json!(work_origin()),
            json!(area),
            json!(original)
        ))
    }

    // Only the private app tab is rendered. Never forward events after a document
    // change, during sign-in, or to a different Microsoft application.
    pub(super) fn render(&mut self, page: &mut Page, update: Update) -> Result<Option<Frame>> {
        let [w, h] = update.size;
        let size = [w.clamp(960, 1600), h.clamp(580, 1060)];
        if size != self.size {
            self.last = Value::Null;
            page.call(
                "Emulation.setDeviceMetricsOverride",
                json!({
                    "width":size[0],"height":size[1],"mobile":false,"deviceScaleFactor":1
                }),
            )?;
            self.size = size;
        }
        let mut copied = None;
        let mut bounds = self.bounds(page, false)?;
        if !bounds.is_null() && self.last == bounds {
            for event in update.events {
                if self.view.read_only()
                    && !matches!(
                        event,
                        Input::Pointer {
                            kind: Pointer::Scroll(_),
                            ..
                        }
                    )
                {
                    continue;
                }
                match event {
                    Input::Copy => copied = self.bounds(page, true)?.as_str().map(str::to_owned),
                    Input::Text(text) if text.len() <= 1_000_000 => {
                        page.call("Input.insertText", json!({"text":text}))?;
                    }
                    Input::Text(_) => bail!("Paste less than 1 MB at a time."),
                    Input::Key(key, modifiers) => key_press(page, key, modifiers)?,
                    Input::Pointer {
                        position,
                        kind,
                        modifiers,
                    } => {
                        let [x, y] = ["x", "y"].map(|k| bounds[k].as_f64().unwrap_or_default());
                        let [width, height] =
                            ["width", "height"].map(|k| bounds[k].as_f64().unwrap_or_default());
                        let coord = |m: f32, len: f64| (m.clamp(0., 1.) as f64 * len).min(len - 1.);
                        let mut params = json!({"x":x+coord(position[0],width),"y":y+coord(position[1],height),"modifiers":mods(modifiers)});
                        let action = match kind {
                            Pointer::Scroll([dx, dy]) => {
                                params["deltaX"] = json!(dx);
                                params["deltaY"] = json!(dy);
                                "mouseWheel"
                            }
                            Pointer::Move(down) => {
                                params["buttons"] = json!(u8::from(down));
                                "mouseMoved"
                            }
                            Pointer::Up(count) | Pointer::Down(count) => {
                                params["clickCount"] = json!(count);
                                params["button"] = json!("left");
                                if matches!(kind, Pointer::Down(_)) {
                                    "mousePressed"
                                } else {
                                    "mouseReleased"
                                }
                            }
                        };
                        params["type"] = json!(action);
                        page.call("Input.dispatchMouseEvent", params)?;
                    }
                }
                bounds = self.bounds(page, false)?;
                if bounds != self.last {
                    break;
                }
            }
        }
        if bounds.is_null() {
            self.last = Value::Null;
            ensure!(self.loading.elapsed()<Duration::from_secs(12),"The Microsoft view is unavailable or needs sign-in. Return to Rusty Outlook and refresh.");
            return Ok(None);
        }
        self.loading = Instant::now();
        let clip = json!({"x":bounds["x"],"y":bounds["y"],"width":bounds["width"],"height":bounds["height"],"scale":1});
        let data=page.call("Page.captureScreenshot",json!({"format":"png","clip":clip,"captureBeyondViewport":false,"optimizeForSpeed":true}))?;
        let after = self.bounds(page, false)?;
        if after != bounds {
            self.last = Value::Null;
            return Ok(None);
        }
        self.last = bounds;
        let bytes = base64::engine::general_purpose::STANDARD.decode(
            data["data"]
                .as_str()
                .context("No Outlook content to display.")?,
        )?;
        let image = eframe::icon_data::from_png_bytes(&bytes)?;
        let pixels = ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.rgba,
        );
        Ok(Some(Frame { pixels, copied }))
    }
}

fn mods(m: Modifiers) -> u8 {
    u8::from(m.alt)
        | (u8::from(m.ctrl) << 1)
        | (u8::from(m.mac_cmd) << 2)
        | (u8::from(m.shift) << 3)
}

fn key_press(page: &mut Page, key: Key, modifiers: Modifiers) -> Result<()> {
    let code = match key {
        Key::Enter => 13,
        Key::Tab => 9,
        Key::Backspace => 8,
        Key::Delete => 46,
        Key::Escape => 27,
        Key::ArrowUp => 38,
        Key::ArrowDown => 40,
        Key::ArrowLeft => 37,
        Key::ArrowRight => 39,
        Key::Home => 36,
        Key::End => 35,
        Key::PageUp => 33,
        Key::PageDown => 34,
        Key::A | Key::B | Key::I | Key::U | Key::Z | Key::Y if modifiers.command => {
            key.name().as_bytes()[0] as i32
        }
        _ => return Ok(()),
    };
    let (name, physical) = if code >= 65 {
        (
            key.name().to_ascii_lowercase(),
            format!("Key{}", key.name()),
        )
    } else {
        (format!("{key:?}"), format!("{key:?}"))
    };
    for kind in ["keyDown", "keyUp"] {
        let text = if key == Key::Enter && kind == "keyDown" {
            "\r"
        } else {
            ""
        };
        page.call("Input.dispatchKeyEvent",json!({"type":kind,"key":name,"code":physical,"text":text,"windowsVirtualKeyCode":code,"modifiers":mods(modifiers)}))?;
    }
    Ok(())
}

#[test]
fn shared_mailbox_cannot_change_url_structure() {
    assert!(valid_mailbox("community+test@example.org"));
    for input in [
        "",
        "mail",
        "a@invalid/test",
        "a/b@example.org",
        "a?c@example.org",
        "a#b@example.org",
        "a%2fb@example.org",
    ] {
        assert!(!valid_mailbox(input));
    }
}
