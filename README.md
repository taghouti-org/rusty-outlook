# Rusty Outlook

An unofficial native Rust desktop inbox reader for macOS, Linux and Windows. Browse recent Outlook messages, filter loaded mail by subject or sender, open the plain-text reading pane, refresh, and page back through older mail. Opening a message preserves its read status on the server.

## Run the demo

Install stable Rust with Cargo. Use Xcode Command Line Tools on macOS, or the MSVC Rust toolchain with Visual Studio C++ Build Tools on Windows. On Debian or Ubuntu, install these desktop dependencies first.

```sh
sudo apt install build-essential pkg-config libx11-dev libxi-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

Run `cargo run --locked -- --demo` from the project directory on any of the three platforms.

The [desktop build workflow](https://github.com/Max-Gulda/rusty-outlook/actions/workflows/desktop.yml) builds, tests and launches the packaged demo for Intel and Apple silicon Macs, x64 Windows and x64 Linux. Select **Run workflow** to create downloadable packages. Mac builds use an ad hoc signature and Windows builds are unsigned.

Select a sender or subject to read a message. The demo uses three local fixtures and works offline once built. Run `cargo test` for the filter and paging checks.

## Connect a mailbox

1. In Microsoft Entra, register an application. Choose supported account types that include the mailbox you want to open. For work and personal Outlook accounts together, select the multitenant and personal Microsoft accounts option.
2. Under **Authentication**, enable **Allow public client flows**. Under **API permissions**, add the Microsoft Graph **delegated** permission `Mail.Read`. Your organization may require administrator approval or restrict device-code sign-in.
3. Start `cargo run --release`, paste the application (client) ID, and choose **Sign in**. You can also set `RUSTY_OUTLOOK_CLIENT_ID` before launch. The client ID is public. This flow does not use a client secret.
4. Open the Microsoft verification link, enter the displayed code, and finish signing in. The inbox loads after consent. Select **Disconnect** to clear the local session.

This version targets Microsoft’s global Graph service. It holds mail and the access token in memory for the current process. After the token expires, disconnect and sign in again. The initial release is scoped to reading the inbox. Sending, calendar and attachments are outside this version.

## Design

Rusty Teams' [workspace](https://github.com/danieldaeschle/rusty-teams/blob/main/Cargo.toml) separates desktop UI, account session and service access. Its [app entry point](https://github.com/danieldaeschle/rusty-teams/blob/main/crates/app/src/main.rs) also exposes a demo mode. Rusty Outlook adapts those ideas in a single crate: `main.rs` owns the native egui window, `session.rs` implements Microsoft device authorization, and `mail.rs` loads Graph inbox pages. Network work runs in background threads.

The client uses Microsoft's documented [device authorization flow](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code) and [list messages API](https://learn.microsoft.com/en-us/graph/api/user-list-messages?view=graph-rest-1.0).
