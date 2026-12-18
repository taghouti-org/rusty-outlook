//! Use the GTK event loop for WebKitGTK so both Wayland and X11 work without a polling timer.
use super::{Account, Navigation, Profile};
use crate::Launch;
use anyhow::{ensure, Context, Result};
use gtk::prelude::*;
use gtk::{glib, Button, HeaderBar, IconSize};
use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webkit2gtk::{NavigationPolicyDecisionExt, PolicyDecisionExt, URIRequestExt, WebViewExt};
use wry::{WebView, WebViewBuilderExtUnix, WebViewExtUnix};

// Outlook rejects WebKitGTK's default Linux Safari identifier with OwaBasicUnsupportedException.
const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) ",
    "Chrome/157.0.0.0 Safari/537.36 RustyOutlook/",
    env!("CARGO_PKG_VERSION")
);

thread_local! {
    static NEXT: Cell<Option<Account>> = const { Cell::new(None) };
    static CLOSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(super) fn request(account: Account) {
    NEXT.set(Some(account));
}

// WebKit schedules deferred process cleanup after its last window closes.
// Service that work briefly from the picker instead of keeping a hidden GTK
// window around or delaying the transition back to the native interface.
pub(crate) fn finish_closing(ctx: &eframe::egui::Context) {
    let Some(closed) = CLOSED_AT.get() else {
        return;
    };
    let context = glib::MainContext::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(4) && context.iteration(false) {}
    if closed.elapsed() < Duration::from_secs(3) {
        ctx.request_repaint_after(Duration::from_millis(250));
    } else {
        CLOSED_AT.set(None);
    }
}

// Wry's default popup assumes a GtkApplicationWindow. This host uses a
// GtkWindow, so create a related WebKit view and keep it tied to its opener.
pub(super) fn popup(opener: &webkit2gtk::WebView) -> Option<webkit2gtk::WebView> {
    let parent = opener.toplevel()?.downcast::<gtk::Window>().ok()?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Rusty Outlook");
    window.set_default_size(900, 660);
    window.set_transient_for(Some(&parent));
    window.set_destroy_with_parent(true);
    let child = webkit2gtk::WebView::with_related_view(opener);
    if let Some(settings) = WebViewExt::settings(opener) {
        child.set_settings(&settings);
    }
    let title = window.downgrade();
    child.connect_uri_notify(move |view| {
        if let Some(window) = title.upgrade() {
            let host = view.uri().as_deref().and_then(super::https_host);
            window.set_title(host.as_deref().unwrap_or("Rusty Outlook"));
        }
    });
    child.connect_decide_policy(|_, policy, _| {
        let url = policy
            .downcast_ref::<webkit2gtk::NavigationPolicyDecision>()
            .and_then(|nav| nav.navigation_action())
            .and_then(|action| action.request())
            .and_then(|request| request.uri());
        if url.is_some_and(|url| !super::allow_navigation(&url)) {
            policy.ignore();
            return true;
        }
        false
    });
    child.connect_create(|view, action| {
        let url = action.request()?.uri()?;
        if !super::allow_navigation(&url) {
            return None;
        }
        Some(popup(view)?.upcast())
    });
    let close = window.downgrade();
    child.connect_close(move |_| {
        if let Some(window) = close.upgrade() {
            window.close();
        }
    });
    window.add(&child);
    window.show_all();
    Some(child)
}

pub(crate) fn run(mut launch: Launch) -> Result<()> {
    let mut warning = None;
    if let Some(selected) = Account::for_launch(launch) {
        match window(selected, launch) {
            Ok(false) => return Ok(()),
            Ok(true) => CLOSED_AT.set(Some(Instant::now())),
            Err(error) if launch == Launch::WebSmokeTest => return Err(error),
            Err(error) => warning = Some(format!("Could not open Outlook. {error}")),
        }
        let _ = Account::remember(None);
        launch = Launch::Accounts;
    }
    loop {
        crate::run_native(launch, warning)?;
        let arg = match NEXT.take() {
            Some(Account::Work) => "--work",
            Some(Account::Personal) => "--personal",
            None => return Ok(()),
        };
        // winit keeps the picker's Wayland surface alive until its process exits.
        let Err(error) = std::env::current_exe().and_then(|exe| Command::new(exe).arg(arg).spawn())
        else {
            return Ok(());
        };
        let _ = Account::remember(None);
        launch = Launch::Accounts;
        warning = Some(format!("Could not start the sign-in window. {error}"));
    }
}

fn control(
    bar: &HeaderBar,
    name: &str,
    label: &str,
    view: &Rc<WebView>,
    action: impl Fn(&WebView) + 'static,
) -> Button {
    let button = if !name.is_empty()
        && gtk::IconTheme::default().is_some_and(|theme| theme.has_icon(name))
    {
        Button::from_icon_name(Some(name), IconSize::Button)
    } else {
        Button::with_label(label)
    };
    button.set_tooltip_text(Some(label));
    let view = Rc::downgrade(view);
    button.connect_clicked(move |_| {
        if let Some(view) = view.upgrade() {
            action(&view);
        }
    });
    bar.pack_start(&button);
    button
}

fn window(account: Account, launch: Launch) -> Result<bool> {
    let smoke = launch == Launch::WebSmokeTest;
    if !smoke && launch != Launch::Embedded {
        super::browser::open(account, launch == Launch::Calendar)?;
    }
    if !gtk::is_initialized() {
        glib::set_prgname(Some("rusty-outlook"));
        gtk::init().context("Could not start GTK.")?;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Rusty Outlook");
    window.set_default_size(1210, 720);
    window.set_size_request(650, 480);
    let icon = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(include_bytes!(
        "../../../assets/icon.png"
    )))?;
    window.set_icon(Some(&icon));
    let bar = HeaderBar::new();
    bar.set_show_close_button(true);
    bar.set_title(Some("Rusty Outlook"));
    bar.set_subtitle(Some("Opening Outlook…"));
    window.set_titlebar(Some(&bar));
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add(&container);

    let mut profile = Profile::new(smoke)?;
    let checked = Rc::new(Cell::new(false));
    let confirmed = checked.clone();
    let header = bar.downgrade();
    let builder = profile.builder(account, move |event| match event {
        Navigation::Loading(host, loading) => {
            if let Some(header) = header.upgrade() {
                header.set_subtitle(host.as_deref().or(if loading {
                    Some("Loading…")
                } else {
                    None
                }));
            }
        }
        Navigation::Verified => {
            confirmed.set(true);
            gtk::main_quit();
        }
    });
    let builder = if launch == Launch::Calendar {
        builder.with_url(account.calendar())
    } else {
        builder
    };
    let view = Rc::new(builder.with_user_agent(USER_AGENT).build_gtk(&container)?);
    let spinner = gtk::Spinner::new();
    let web = view.webview();
    web.bind_property("is-loading", &spinner, "active")
        .sync_create()
        .build();
    let previous = control(&bar, "go-previous-symbolic", "Back", &view, |v| {
        let _ = v.go_back();
    });
    let next = control(&bar, "go-next-symbolic", "Forward", &view, |v| {
        let _ = v.go_forward();
    });
    previous.set_sensitive(false);
    next.set_sensitive(false);
    web.connect_load_changed(move |web, _| {
        previous.set_sensitive(web.can_go_back());
        next.set_sensitive(web.can_go_forward());
    });
    control(&bar, "view-refresh-symbolic", "Reload", &view, |v| {
        let _ = v.reload();
    });
    control(&bar, "", "Mail", &view, move |v| {
        let _ = v.load_url(account.url());
    });
    control(&bar, "", "Calendar", &view, move |v| {
        let _ = v.load_url(account.calendar());
    });
    bar.pack_start(&spinner);

    let accounts = Button::with_label("Accounts");
    accounts.set_tooltip_text(Some(
        "Return to the start screen. Use your Outlook profile menu to sign out first.",
    ));
    let go_home = Rc::new(Cell::new(false));
    let back = go_home.clone();
    let parent = window.downgrade();
    accounts.connect_clicked(move |_| {
        back.set(true);
        if let Some(window) = parent.upgrade() {
            window.close();
        }
    });
    bar.pack_end(&accounts);
    let browser = Button::with_label("Open in browser");
    browser.set_tooltip_text(Some(
        "Open Outlook in your default browser with its own sign-in session.",
    ));
    let header = bar.downgrade();
    browser.connect_clicked(move |_| {
        if account.open_in_browser().is_err() {
            if let Some(header) = header.upgrade() {
                header.set_subtitle(Some("Could not open the default browser."));
            }
        }
    });
    bar.pack_end(&browser);
    window.connect_destroy(|_| {
        if gtk::main_level() > 0 {
            gtk::main_quit();
        }
    });
    if smoke {
        glib::timeout_add_local_once(Duration::from_secs(50), gtk::main_quit);
    }
    window.show_all();
    gtk::main();
    ensure!(
        !smoke || checked.get(),
        "Outlook web view did not finish its local self-test."
    );
    Ok(go_home.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    use webkit2gtk::SettingsExt;
    use wry::WebViewBuilder;

    #[test]
    #[ignore = "requires a graphical desktop or xvfb-run"]
    fn link_opens_a_related_window() {
        gtk::init().unwrap();
        let parent = gtk::Window::new(gtk::WindowType::Toplevel);
        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        parent.add(&container);
        let profile = tempfile::tempdir().unwrap();
        let mut context = wry::WebContext::new(Some(profile.path().into()));
        let completed = Rc::new(Cell::new(false));
        let result = completed.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_incognito(true)
            .with_user_agent(USER_AGENT)
            .with_new_window_req_handler(super::super::new_window)
            .with_document_title_changed_handler(move |title| {
                if title == "opened" || title == "blocked" {
                    result.set(title == "opened");
                    gtk::main_quit();
                }
            })
            .with_html(
                r#"<!doctype html><script>
                window.onload = () => {
                    const popup = window.open("about:blank");
                    document.title = popup && !popup.closed && popup.navigator.userAgent === navigator.userAgent
                        ? "opened" : "blocked";
                };
            </script>"#,
            )
            .build_gtk(&container)
            .unwrap();
        // Only this local test page may open a popup without a user gesture.
        WebViewExt::settings(&view.webview())
            .unwrap()
            .set_javascript_can_open_windows_automatically(true);
        glib::timeout_add_local_once(Duration::from_secs(15), gtk::main_quit);
        parent.show_all();
        gtk::main();
        assert!(completed.get());
        let children: Vec<_> = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
            .filter(|window| window.transient_for().as_ref() == Some(&parent))
            .collect();
        assert_eq!(children.len(), 1);
        assert!(children[0].is_visible());
        parent.close();
    }
}
