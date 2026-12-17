//! Use the GTK event loop for WebKitGTK so both Wayland and X11 work without a polling timer.
use super::{Account, Navigation, Profile};
use crate::Launch;
use anyhow::{ensure, Context, Result};
use gtk::prelude::*;
use gtk::{glib, Button, HeaderBar, IconSize};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use wry::{WebView, WebViewBuilderExtUnix};

// Both UI loops run on the main thread. The account picker leaves its loop
// before handing control to GTK, and returns here when Accounts is selected.
thread_local! {
    static NEXT: Cell<Option<Account>> = const { Cell::new(None) };
}

pub(super) fn request(account: Account) {
    NEXT.set(Some(account));
}

pub(crate) fn run(mut launch: Launch) -> Result<()> {
    let mut account = Account::for_launch(launch);
    loop {
        let mut warning = None;
        if let Some(selected) = account {
            match window(selected, launch == Launch::WebSmokeTest) {
                Ok(false) => return Ok(()),
                Ok(true) => (),
                Err(error) if launch == Launch::WebSmokeTest => return Err(error),
                Err(error) => warning = Some(format!("Could not open Outlook. {error}")),
            }
            let _ = Account::remember(None);
            launch = Launch::Accounts;
        }
        crate::run_native(launch, warning)?;
        account = NEXT.take();
        if account.is_none() {
            return Ok(());
        }
    }
}

fn control(
    bar: &HeaderBar,
    name: &str,
    label: &str,
    view: &Rc<WebView>,
    action: impl Fn(&WebView) + 'static,
) {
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
}

fn window(account: Account, smoke: bool) -> Result<bool> {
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
    let view = Rc::new(builder.build_gtk(&container)?);
    control(&bar, "go-previous-symbolic", "Back", &view, |v| {
        let _ = v.go_back();
    });
    control(&bar, "go-next-symbolic", "Forward", &view, |v| {
        let _ = v.go_forward();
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
    let browser = Button::with_label("Browser");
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
