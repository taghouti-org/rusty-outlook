# <img src="assets/icon.png" width="38" alt=""> Rusty Outlook

A native Outlook mail and calendar client for **Linux, macOS, and Windows**. Rusty Outlook is an independent Rust project with no affiliation to Microsoft.

[Build from source](#build-from-source) · [Connect a mailbox](docs/native-client.md#connect-a-mailbox) · [Contribute](CONTRIBUTING.md) · [MIT license](LICENSE)

Read and organize mail, draft replies, and plan meetings in a native window. A dedicated browser profile keeps Outlook signed in behind the app. A window appears when Microsoft needs your input. Choose **Explore demo mailbox** to try the interface offline.

![Rusty Outlook’s demo inbox, reading pane, and a sample attachment](docs/inbox.png)

## Get the app

[Build the current source](#build-from-source) for the new sign-in flow. The [v0.3.0 preview downloads](https://github.com/Max-Gulda/rusty-outlook/releases/tag/v0.3.0) predate this change.

## Connect a mailbox

1. Select **Work or school** or **Personal**.
2. Select **Stay signed in on this device** if you want to reuse the browser profile next time.
3. Choose **Sign in with Microsoft** and complete any prompts in the separate window.

Opening a conversation marks it as read. Right-click a conversation to change that status or its flag. Press **Enter** in search to search across folders. Select **New mail**, **Reply**, **Reply all** or **Forward**, then **Review and send** to check the recipients before sending.

Start typing a name or email address in **To**, **Cc** or **Bcc** to see saved contacts and Outlook suggestions. Click a match or select it with the arrow keys and press **Enter** or **Tab**.

New messages preview your Outlook signature. Remembered accounts keep a local copy across restarts. Rusty Outlook checks for changes in the background after sign-in and every 15 minutes while running. Use **Signature → Refresh from Outlook** for an immediate check. The [compose guide](docs/native-client.md#compose-and-send) covers local signatures and how to finish a message if Outlook asks you to check the draft.

Select the calendar icon for **Day**, **Week**, **Month** and **Agenda** views. Drag an appointment to propose a new time. Review and save changes in the Microsoft controls inside the app.

![A week of demo appointments in Rusty Outlook](docs/calendar.png)

Use your account menu to switch mailboxes. **Settings** includes Swedish, dark mode, the mail ribbon, signatures, notifications, reminders, undo send and optional offline reading.

For a trusted local AI client, enable **Settings → MCP**. The [MCP guide](docs/mcp.md) explains how to connect Codex or another client to search and read mail and list calendar events. Access is off by default.

The app uses Outlook’s rendered controls. Availability depends on your account, permissions and Outlook layout. If a control is unavailable, choose **Open Outlook** in Mail. Close that window and choose **Refresh** when you return.

[Features and limits](docs/native-client.md#mail-and-calendar) · [Keyboard shortcuts](docs/native-client.md#keyboard-shortcuts) · [Saved sign-in](docs/native-client.md#saved-sign-in)

<details>
<summary>Launch options</summary>

| Option | Action |
| --- | --- |
| No option or `--native` | Open the inbox, restoring a saved sign-in when available |
| `--accounts` | Skip the saved session and show sign-in |
| `--calendar` | Open the native calendar after sign-in |
| `--offline` | Read a saved offline copy of your primary mailbox and calendar |
| `--demo` | Open the offline demo |
| `--help` or `--version` | Print usage or version information without opening a mailbox |

</details>

## Build from source

Install stable Rust with Cargo and your platform's build tools. Outlook sign-in requires Chrome, Chromium, Edge, Brave or Vivaldi.

- **Windows** requires the MSVC Rust toolchain, Visual Studio C++ Build Tools, and a Windows SDK.
- **macOS** requires Xcode Command Line Tools.
- **Linux** supports X11 and Wayland. Install the development libraries for your distribution below. A desktop portal with a file chooser or Zenity provides attachment dialogs.

<details>
<summary>Debian and Ubuntu dependencies</summary>

```sh
sudo apt install build-essential pkg-config libx11-dev libxi-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

</details>

<details>
<summary>Fedora dependencies</summary>

```sh
sudo dnf install gcc gcc-c++ pkgconf-pkg-config libX11-devel libXi-devel \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel mesa-libGL-devel
```

</details>

```sh
git clone https://github.com/Max-Gulda/rusty-outlook.git
cd rusty-outlook
cargo build --release --locked
cargo run --release --locked -- --demo
```

Launch `target/release/rusty-outlook` (`.exe` on Windows) without arguments to open your mailbox or sign in.

## Contributing

See the [contribution guide](CONTRIBUTING.md) for the code layout, local tests, and packaging checks. [Report a bug](https://github.com/Max-Gulda/rusty-outlook/issues/new?template=bug_report.yml) using sample data and remove personal information and sign-in details first.

[Report security vulnerabilities privately](SECURITY.md).

## License

Rusty Outlook is available under the [MIT License](LICENSE).
