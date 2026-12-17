# Rusty Outlook

An unofficial Rust desktop client for Outlook mail and calendar on **macOS, Linux and Windows**. It uses native windows and the Microsoft Graph API. You can try every screen with a local demo mailbox.

![Rusty Outlook showing a sample inbox, message and attachment](docs/inbox.png)

## Get the app

Choose a package from [Releases](https://github.com/Max-Gulda/rusty-outlook/releases). The [desktop build workflow](https://github.com/Max-Gulda/rusty-outlook/actions/workflows/desktop.yml) also provides packages for manually triggered builds.

| System | Package | Start |
| --- | --- | --- |
| Windows x64 | `rusty-outlook-windows-x86_64.zip` | Extract the zip and open `rusty-outlook.exe`. |
| macOS on Apple silicon | `rusty-outlook-macos-arm64.zip` | Unzip and move **Rusty Outlook.app** to Applications. |
| macOS on Intel | `rusty-outlook-macos-x86_64.zip` | Unzip and move **Rusty Outlook.app** to Applications. |
| Ubuntu or Debian x64 | `rusty-outlook_0.2.0_amd64.deb` | Open with the package installer or run `sudo apt install ./rusty-outlook_0.2.0_amd64.deb`. |
| Linux x64 | `rusty-outlook-linux-x86_64.tar.gz` | Extract the archive and run `./rusty-outlook` in a graphical session. |

The Windows executable is unsigned. The Mac app uses an ad hoc signature and has no Apple notarization. Your operating system or organization may block these downloads. You can also [build from source](#build-from-source).

The Linux packages target x86-64 desktops with glibc 2.39 or newer, including Ubuntu 24.04 and Debian 13. For older distributions, use the source build. To verify a download, compare its SHA-256 hash with the matching entry in the release's `SHA256SUMS` file.

On first launch, choose **Explore demo mailbox**. Read a message, reply, save a draft or add a calendar event. The demo runs offline, never sends mail and resets when you leave it. Files you explicitly save stay on disk.

## Connect a mailbox

**You need a Microsoft Entra application (client) ID** for a live mailbox. Use a desktop app registration approved by your organization or register your own. The public builds do not supply a shared registration. A client secret is unnecessary. Enter your password only on Microsoft's sign-in page.

1. In the [Microsoft Entra admin center](https://entra.microsoft.com/), go to **App registrations → New registration**. Select account types that include your mailbox. For both personal and work mailboxes, include personal Microsoft accounts and accounts in any organizational directory. Copy the **Application (client) ID** from Overview. [Microsoft registration guide](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app)
2. Under **Authentication → Add a platform → Mobile and desktop applications**, add `http://localhost` as a redirect URI. Rusty Outlook uses a temporary local port and [authorization code flow with PKCE](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow). [Desktop app configuration](https://learn.microsoft.com/en-us/entra/identity-platform/scenario-desktop-app-configuration)
3. Under **API permissions**, choose **Microsoft Graph → Delegated permissions** and configure the permissions for the features you want. Your organization may require administrator consent. [Graph permissions reference](https://learn.microsoft.com/en-us/graph/permissions-reference)
4. Open Rusty Outlook, paste the application ID and choose access. For a single organization, enter the tenant ID or domain under **Sign-in options**. Leave it empty for the default `common` authority.
5. Choose **Sign in with Microsoft**, finish in your browser and return to the app. If browser redirection is unavailable, you can enable **Allow public client flows** in Entra and choose [device code sign-in](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code) in the app if your organization permits it.

| Access | Delegated scopes |
| --- | --- |
| Read mail and download attachments (default) | `User.Read`, `Mail.Read`, `offline_access` |
| Send and organize mail | `User.Read`, `Mail.ReadWrite`, `Mail.Send`, `offline_access` |
| View and manage calendar events | Adds `Calendars.ReadWrite` to the chosen mail access |

The app renews the session while it is open. **Stay signed in** stores a refresh token in Windows Credential Manager, macOS Keychain or Linux Secret Service. If the keyring is unavailable, the app warns you and keeps the new session in memory. The app stores public configuration separately in `settings.json` in the user's configuration directory. Mail, event data and access tokens are kept in memory. **Sign out** removes the saved sign-in. If automatic sign-in fails, use **Forget saved sign-in**. Browser cookies and previously granted Microsoft consent are managed separately.

## Working with mail and calendar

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
sudo apt install build-essential pkg-config libdbus-1-dev libx11-dev libxi-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

Linux supports X11 and Wayland. A desktop portal with a file chooser or Zenity provides attachment dialogs. An unlocked Secret Service keyring is optional.

```sh
cargo test --locked
cargo run --locked -- --demo
cargo build --release --locked
```

Run the resulting `target/release/rusty-outlook` (`.exe` on Windows) without arguments for sign-in. Set `RUSTY_OUTLOOK_CLIENT_ID` before launch to prefill a public client ID. Distributors can set `RUSTY_OUTLOOK_DEFAULT_CLIENT_ID` at build time or as a GitHub Actions repository variable. Only use a public application ID you are authorized to distribute.

The tests use local HTTP servers for the identity and Graph request flows with synthetic credentials and messages. The `--smoke-test` switch renders a demo message, verifies the framebuffer and exits. On a headless Linux machine, run `xvfb-run -a target/release/rusty-outlook --smoke-test`. These checks do not authenticate a live Microsoft account.

Run `bash packaging/linux.sh` after a release build on Debian or Ubuntu with `desktop-file-utils` and `jq` installed. On macOS, use `bash packaging/macos.sh` with `jq` installed. The [workflow](.github/workflows/desktop.yml) shows how each archive is created, extracted and launched.

## Design

[Rusty Teams](https://github.com/danieldaeschle/rusty-teams) inspired the native desktop architecture and demo mode. Rusty Outlook separates the egui interface in `src/app/`, authentication in `src/session.rs`, and [Microsoft Graph](https://learn.microsoft.com/en-us/graph/api/user-list-messages?view=graph-rest-1.0) requests in `src/graph.rs`. A worker handles network requests away from the UI thread. The live client and local demo use the same commands and results.
