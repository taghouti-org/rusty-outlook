# Rusty Outlook

A desktop app for Outlook mail and calendar on **macOS, Linux and Windows**, written in Rust. This is an independent project with no affiliation to Microsoft.

**Sign in with your existing Microsoft account.** Choose **Work or school account** or **Personal Microsoft account**. Microsoft handles sign-in in the Outlook window. You don't need an Azure subscription, an Entra app registration or a client ID to use this mode.

![Rusty Outlook account choices](docs/accounts.png)

## Get the app

Choose a package from [Releases](https://github.com/Max-Gulda/rusty-outlook/releases). The [desktop build workflow](https://github.com/Max-Gulda/rusty-outlook/actions/workflows/desktop.yml) also provides packages for manually triggered builds.

| System | Package | Start |
| --- | --- | --- |
| Windows x64 | `rusty-outlook-windows-x86_64.zip` | Extract the zip and open `rusty-outlook.exe`. |
| macOS on Apple silicon | `rusty-outlook-macos-arm64.zip` | Unzip and move **Rusty Outlook.app** to Applications. |
| macOS on Intel | `rusty-outlook-macos-x86_64.zip` | Unzip and move **Rusty Outlook.app** to Applications. |
| Ubuntu or Debian x64 | `rusty-outlook_0.2.0_amd64.deb` | Open with the package installer or run `sudo apt install ./rusty-outlook_0.2.0_amd64.deb`. |
| Linux x64 | `rusty-outlook-linux-x86_64.tar.gz` | Extract the archive and run `./rusty-outlook` in a graphical session. |

The Windows executable is unsigned and requires the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/). The Mac app uses an ad hoc signature and has no Apple notarization. Your operating system or organization may block these downloads. You can also [build from source](#build-from-source).

The Linux packages target x86-64 desktops with glibc 2.39 or newer, including Ubuntu 24.04 and Debian 13. The `.deb` installs GTK 3 and WebKitGTK 4.1 as dependencies. The archive requires those libraries to be installed separately (on Ubuntu 24.04, `sudo apt install libgtk-3-0t64 libwebkit2gtk-4.1-0`). For older distributions with compatible libraries, use the source build. To verify a download, compare its SHA-256 hash with the matching entry in the release's `SHA256SUMS` file.

## Sign in and use Outlook

1. Open Rusty Outlook. Choose your account type and complete [Microsoft's sign-in](https://support.microsoft.com/en-us/outlook/how-to-sign-in-to-outlook-on-the-web), including any verification your organization requires.
2. Leave **Open this account type next time** selected to reopen your mailbox directly. Microsoft may ask you to verify your identity again when your session expires.
3. To sign out, use your profile menu in Outlook. Closing the window or choosing another account type keeps the browser session.

On Linux, Rusty Outlook opens a dedicated window using Chrome, Chromium or Edge, in that order. Sign-in and the mailbox share one window. Each account type has its own persistent browser profile, separate from Rusty Teams and your everyday browser. Right-click the launcher to choose **Open calendar** or **Choose an account**. Mail and Calendar use the same session for each account type.

The built-in window is available on Linux through **Open in the built-in window** and opens automatically if none of those browsers is installed. It has a separate sign-in session. Its toolbar shows the site host and offers Mail, Calendar, Back, Forward, Reload and Accounts. **Accounts** clears the startup preference. If your organization requires a managed browser, use the browser links on the start screen.

The startup preference in `startup.json` contains only the account type. The browser manages cookies, cache and sign-in state. The native mail client does not import browser cookies or tokens.

Launch with `--accounts` to show the start screen, `--work` or `--personal` to open a particular account type, or `--native` to use Microsoft Graph. On Linux, `--calendar` and `--embedded` use the saved account type and default to work if none is saved. Run `rusty-outlook --help` or `rusty-outlook --version` from a terminal without opening a mailbox.

## Try the native interface

Choose **Explore demo mailbox** to try the Rust mail reader and calendar with sample data. The demo runs offline, never sends mail and resets when you leave it. Files you explicitly save stay on disk.

![The native Rust interface with a sample inbox, message and attachment](docs/inbox.png)

## Connect a mailbox

**Only the optional native interface needs a Microsoft Entra application (client) ID.** In **Advanced · Connect with Microsoft Graph**, you can enter this public identifier to let Microsoft recognize the app requesting access. Use an existing desktop registration approved for your account or follow the steps below. You never need to enter a client secret. Enter your password only on Microsoft's sign-in page.

1. In the [Microsoft Entra admin center](https://entra.microsoft.com/), go to **App registrations → New registration**. Select account types that include your mailbox. For both personal and work mailboxes, include personal Microsoft accounts and accounts in any organizational directory. Copy the **Application (client) ID** from Overview. [Microsoft registration guide](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app)
2. Under **Authentication → Add a platform → Mobile and desktop applications**, add `http://localhost` as a redirect URI. Rusty Outlook uses a temporary local port and [authorization code flow with PKCE](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow). [Desktop app configuration](https://learn.microsoft.com/en-us/entra/identity-platform/scenario-desktop-app-configuration)
3. Under **API permissions**, choose **Microsoft Graph → Delegated permissions** and configure the permissions for the features you want. Your organization may require administrator consent. [Graph permissions reference](https://learn.microsoft.com/en-us/graph/permissions-reference)
4. In Rusty Outlook, open **Advanced · Connect with Microsoft Graph**, paste the application ID and choose access. For a single organization, enter the tenant ID or domain under **Sign-in options**. Leave it empty for the default `common` authority.
5. Choose **Sign in with Microsoft**, finish in your browser and return to the app. If browser redirection is unavailable, you can enable **Allow public client flows** in Entra and choose [device code sign-in](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code) in the app if your organization permits it.

| Access | Delegated scopes |
| --- | --- |
| Read mail and download attachments (default) | `User.Read`, `Mail.Read`, `offline_access` |
| Send and organize mail | `User.Read`, `Mail.ReadWrite`, `Mail.Send`, `offline_access` |
| View and manage calendar events | Adds `Calendars.ReadWrite` to the chosen mail access |

The Graph client renews the session while it is open. **Stay signed in** stores a refresh token in Windows Credential Manager, macOS Keychain or Linux Secret Service. If the keyring is unavailable, the app warns you and keeps the new session in memory. The app stores public configuration separately in `settings.json` in the user's configuration directory. Mail, event data and access tokens are kept in memory. **Sign out** removes the saved sign-in. If automatic sign-in fails, use **Forget saved sign-in**. Browser cookies and previously granted Microsoft consent are managed separately.

## Native mail and calendar features

- Browse Inbox, Drafts, Sent, Archive, Junk and Deleted. Opening a message preserves its read status. Use the toolbar to change read status, flag, archive, move to Deleted or return a message to Inbox.
- Type to filter loaded messages. Press **Enter** or use the search button to search the current folder on the server. Select **Load more** for another page. Unread and Flagged apply to loaded messages.
- Compose plain-text messages with To, Cc and Bcc. Separate addresses with commas or semicolons. Save a new message as a draft, reopen it to edit or send it, reply or forward. **Reply all** puts the other visible recipients in Cc so you can review or remove them before sending. A successful send means Microsoft accepted the request for delivery.
- Attach files totaling up to **2.5 MB** to a new message. Editing a draft retains its existing attachments and saves its body as plain text. Choose an attachment in the reading pane to save it under an unused filename.
- Browse the primary calendar one week at a time in your computer's local time zone. Select an event title for details. Create, reschedule or remove individual timed personal events. The app preserves existing event notes when editing. For meetings, recurring series, all-day events or other advanced edits, use **Open in Outlook** when available.

The client supports one active mailbox on Microsoft's global Graph service. Live mail requires a network connection. The reading pane requests plain text and does not load external images. This version has no offline mailbox cache, rich-text editor or background sending after exit.

### Keyboard shortcuts

Use Command on macOS and Ctrl on Windows and Linux.

| Shortcut | Action |
| --- | --- |
| Ctrl/Command + N | Start a new message or calendar event |
| Ctrl/Command + F | Focus the mail filter |
| Ctrl/Command + R | Reply to the open message |
| Ctrl/Command + S | Save a new message as a draft, update a draft or save an event |
| F5 | Refresh the current folder or week |
| Esc | Clear a search, return to the message list or ask to discard edits |

## Build from source

Install stable Rust with Cargo. Windows builds need the MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK. On macOS, install Xcode Command Line Tools. On Debian or Ubuntu, install the desktop build dependencies.

```sh
sudo apt install build-essential pkg-config libdbus-1-dev libx11-dev libxi-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev libgtk-3-dev libwebkit2gtk-4.1-dev
```

Linux supports X11 and Wayland. A desktop portal with a file chooser or Zenity provides attachment dialogs. An unlocked Secret Service keyring is optional for the Graph client.

```sh
cargo test --locked
cargo run --locked -- --demo
cargo build --release --locked
```

Run the resulting `target/release/rusty-outlook` (`.exe` on Windows) without arguments for sign-in. For the optional Graph connection, set `RUSTY_OUTLOOK_CLIENT_ID` before launch to prefill a public client ID. Distributors can set `RUSTY_OUTLOOK_DEFAULT_CLIENT_ID` at build time or as a GitHub Actions repository variable. Only use a public application ID you are authorized to distribute.

The tests use local HTTP servers and synthetic Graph data. Run these additional checks in a graphical session, or prefix each command with `xvfb-run -a` on headless Linux.

- `--smoke-test` checks the account screen and a demo message, then exits. To export both previews, set `RUSTY_OUTLOOK_ACCOUNTS_SCREENSHOT` and `RUSTY_OUTLOOK_DEMO_SCREENSHOT` to separate PNG paths.
- `--web-smoke-test` opens an isolated web view and checks a local page. Set `RUSTY_OUTLOOK_SMOKE_SITE` to `work` or `personal` to check the corresponding Microsoft sign-in page instead. These online checks stop at sign-in without submitting credentials or accessing a mailbox.
- On Linux, run `xvfb-run -a cargo test --locked link_opens_a_related_window -- --ignored` to test WebKit pop-up windows with a local page. This graphical test runs separately from the other unit tests.
- On Wayland, start with `--accounts` and choose **Work or school account**. The picker should close and leave a single responsive Outlook window. Close it and repeat with **Personal Microsoft account**. Stop at sign-in. The Linux `work` smoke test also checks Outlook's browser compatibility redirect in the built-in view.

Run `bash packaging/linux.sh` after a release build on Debian or Ubuntu with `desktop-file-utils` and `jq` installed. On macOS, use `bash packaging/macos.sh` with `jq` installed. The [workflow](.github/workflows/desktop.yml) shows how each archive is created, extracted and launched.

## Design

[Rusty Teams](https://github.com/danieldaeschle/rusty-teams) inspired the dedicated browser profile on Linux. Rusty Outlook keeps the mailbox in that window. It does not open a debugging port or inject scripts into Outlook. The built-in mode uses WebView2 on Windows, WKWebView on macOS and WebKitGTK on Linux. WebKitGTK sends a Chrome-compatible user agent to avoid Outlook's unsupported basic interface, so Microsoft may label it as Chrome on Linux.

The optional native client uses egui in `src/app/`, authentication in `src/session.rs`, and [Microsoft Graph](https://learn.microsoft.com/en-us/graph/api/user-list-messages?view=graph-rest-1.0) requests in `src/graph.rs`. A worker handles network requests away from the UI thread. The Graph client and local demo use the same commands and results.

## License

Rusty Outlook is available under the [MIT License](LICENSE).
