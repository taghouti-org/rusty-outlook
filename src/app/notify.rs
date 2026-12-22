//! Desktop notifications. On Linux one connection sends them all and reports clicks.

pub struct Notice {
    pub summary: String,
    pub body: String,
    pub clicked: Box<dyn FnOnce() + Send>,
}

pub use platform::send;

#[cfg(any(windows, target_os = "macos"))]
mod platform {
    pub fn send(notice: super::Notice) {
        std::thread::spawn(move || {
            let _ = notify_rust::Notification::new()
                .summary(&notice.summary)
                .body(&notice.body)
                .show();
        });
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::Notice;
    use std::collections::{HashMap, VecDeque};
    use std::sync::{mpsc, Arc, Mutex, OnceLock};
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::Value;

    type Waiting = Arc<Mutex<VecDeque<(u32, Box<dyn FnOnce() + Send>)>>>;

    /// The desktop forgets old notifications long before this.
    const KEPT: usize = 200;

    pub fn send(notice: Notice) {
        static SENDER: OnceLock<mpsc::Sender<Notice>> = OnceLock::new();
        let sender = SENDER.get_or_init(|| {
            let (sender, notices) = mpsc::channel::<Notice>();
            std::thread::spawn(move || {
                let mut service = None;
                for notice in notices {
                    if service.is_none() {
                        service = Service::connect().ok();
                    }
                    let sent = service.as_ref().map(|s| s.notify(notice));
                    if !matches!(sent, Some(Ok(()))) {
                        eprintln!("Could not show a desktop notification.");
                        service = None;
                    }
                }
            });
            sender
        });
        let _ = sender.send(notice);
    }

    pub(super) struct Service {
        proxy: Proxy<'static>,
        waiting: Waiting,
    }

    impl Service {
        pub fn connect() -> zbus::Result<Self> {
            let proxy = Proxy::new(
                &Connection::session()?,
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
            )?;
            let waiting = Waiting::default();
            let actions = proxy.receive_signal("ActionInvoked")?;
            let clicks = waiting.clone();
            std::thread::spawn(move || {
                for signal in actions {
                    let Ok((id, _action)) = signal.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let clicked = {
                        let mut waiting = clicks.lock().unwrap();
                        let index = waiting.iter().position(|(sent, _)| *sent == id);
                        index.and_then(|index| waiting.remove(index))
                    };
                    if let Some((_, clicked)) = clicked {
                        clicked();
                    }
                }
            });
            Ok(Self { proxy, waiting })
        }

        pub fn notify(&self, notice: Notice) -> zbus::Result<()> {
            // The body allows simple markup, so text from a message has to be escaped.
            let body = notice
                .body
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let hints = HashMap::from([
                ("desktop-entry", Value::from("rusty-outlook")),
                ("category", Value::from("email.arrived")),
            ]);
            // Held while sending, so a very fast click still finds its notification.
            let mut waiting = self.waiting.lock().unwrap();
            let id: u32 = self.proxy.call(
                "Notify",
                &(
                    "Rusty Outlook",
                    0_u32,
                    "rusty-outlook",
                    notice.summary,
                    body,
                    ["default", "Open"].as_slice(),
                    hints,
                    -1_i32,
                ),
            )?;
            waiting.push_back((id, notice.clicked));
            if waiting.len() > KEPT {
                waiting.pop_front();
            }
            Ok(())
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;
    use zbus::zvariant::OwnedValue;

    struct Desktop(mpsc::Sender<(String, String)>, u32);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Desktop {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &mut self,
            _app: String,
            _replaces: u32,
            _icon: String,
            summary: String,
            body: String,
            actions: Vec<String>,
            _hints: std::collections::HashMap<String, OwnedValue>,
            _timeout: i32,
        ) -> u32 {
            assert_eq!(actions[0], "default");
            self.0.send((summary, body)).unwrap();
            self.1 += 1;
            self.1
        }
    }

    #[test]
    #[ignore = "requires an isolated session bus"]
    fn tray_notices_report_the_click_of_the_right_message() {
        let (sender, shown) = mpsc::channel();
        let path = "/org/freedesktop/Notifications";
        let desktop = zbus::blocking::connection::Builder::session()
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at(path, Desktop(sender, 0))
            .unwrap()
            .build()
            .unwrap();
        let (sender, clicks) = mpsc::channel();
        for name in ["first", "second"] {
            let sender = sender.clone();
            send(Notice {
                summary: name.into(),
                body: "<b>A & B</b>".into(),
                clicked: Box::new(move || sender.send(name).unwrap()),
            });
        }
        let wait = Duration::from_secs(5);
        assert_eq!(
            shown.recv_timeout(wait).unwrap(),
            ("first".into(), "&lt;b&gt;A &amp; B&lt;/b&gt;".into())
        );
        shown.recv_timeout(wait).unwrap();
        for id in [2_u32, 2, 1] {
            desktop
                .emit_signal(
                    None::<&str>,
                    path,
                    "org.freedesktop.Notifications",
                    "ActionInvoked",
                    &(id, "default"),
                )
                .unwrap();
        }
        assert_eq!(clicks.recv_timeout(wait).unwrap(), "second");
        assert_eq!(clicks.recv_timeout(wait).unwrap(), "first");
    }
}
