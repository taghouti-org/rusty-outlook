# <img src="assets/icon.png" width="38" alt=""> Rusty Outlook

Outlook mail and calendar in a desktop window for **Linux, macOS, and Windows**. Rusty Outlook is an independent Rust project with no affiliation to Microsoft.

[Download the preview](#get-the-app) · [Build from source](#build-from-source) · [Contribute](CONTRIBUTING.md) · [MIT license](LICENSE)

Sign in with a work, school, or personal Microsoft account to use Outlook on the web. No app registration or client ID is needed. You can also explore the optional native mail reader and calendar with offline sample data.

![Rusty Outlook’s native demo with the inbox, reading pane, and a sample attachment](docs/inbox.png)

## Get the app

[Rusty Outlook v0.3.0 Preview](https://github.com/Max-Gulda/rusty-outlook/releases/tag/v0.3.0) brings a dedicated sign-in window to Linux, a new copper icon, and fixes for drafts and calendar edits.

| Platform | Download | Start |
| --- | --- | --- |
| Debian 13 or Ubuntu 24.04, x64 | [Debian package](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/rusty-outlook_0.3.0_amd64.deb) | Open in your package installer. |
| Other Linux, x64 | [Linux archive](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/rusty-outlook-linux-x86_64.tar.gz) | Extract and run `./rusty-outlook`. |
| macOS, Apple silicon | [Apple silicon ZIP](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/rusty-outlook-macos-arm64.zip) | Move **Rusty Outlook.app** to Applications. |
| macOS, Intel | [Intel ZIP](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/rusty-outlook-macos-x86_64.zip) | Move **Rusty Outlook.app** to Applications. |
| Windows, x64 | [Windows ZIP](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/rusty-outlook-windows-x86_64.zip) | Extract and run `rusty-outlook.exe`. |

Compare the SHA-256 digest of your download with [SHA256SUMS](https://github.com/Max-Gulda/rusty-outlook/releases/download/v0.3.0/SHA256SUMS). See [Releases](https://github.com/Max-Gulda/rusty-outlook/releases) for all builds and release notes.

- **Linux** packages require glibc 2.39 or newer. The Debian package installs GTK 3 and WebKitGTK 4.1 dependencies. For the archive on Ubuntu 24.04, install them with `sudo apt install libgtk-3-0t64 libwebkit2gtk-4.1-0`.
- **macOS** builds are ad hoc signed and lack Apple notarization. **Windows** builds are unsigned and require the [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/). Device or organization policies may block preview builds.

## Sign in and use Outlook

1. Choose **Work or school account** or **Personal Microsoft account**.
2. Keep **Open this account type next time** selected to skip the picker on future launches.
3. Complete [Microsoft sign-in](https://support.microsoft.com/en-us/outlook/how-to-sign-in-to-outlook-on-the-web), including any verification your organization requires.

**On Linux**, Rusty Outlook opens a dedicated Chrome, Chromium, or Edge window. Work and personal accounts have separate browser profiles. Mail and Calendar share the same session for each account type. If you installed the Debian package, right-click the launcher for **Open calendar**, **Choose an account**, or **Open in the built-in window**.

**On Windows and macOS**, Outlook opens in the built-in web view. Linux also uses this view when no supported browser is available. The toolbar shows the current host and includes mail, calendar, navigation, and account controls.

<details>
<summary>Account picker and launch options</summary>

![The two Microsoft account choices, default browser links, and offline demo](docs/accounts.png)

| Option | Action |
| --- | --- |
| `--accounts` | Choose an account type again |
| `--work` or `--personal` | Open the corresponding mailbox |
| `--calendar` or `--embedded` | On Linux, use the saved account type or default to work |
| `--demo` | Open the offline demo |
| `--native` | Connect with Microsoft Graph |
| `--help` or `--version` | Print usage or version information without opening a mailbox |

</details>

### Sessions and troubleshooting

- **Upgrading on Linux.** The dedicated browser window has its own profile. You may need to sign in once after switching from the built-in window. To keep using your existing built-in session, launch with `--embedded`.
- **Switch accounts or sign out.** Use the profile menu in Outlook to sign out. Closing the window keeps the session. Use **Accounts** in the built-in toolbar or launch with `--accounts` to return to the picker.
- **A browser is required by your organization.** Use the default-browser links on the picker. Your everyday browser, the dedicated browser profile, and the built-in window each manage their own sign-in.
- **Linux sign-in freezes or reports an unsupported browser.** Update to the [latest preview](#get-the-app) and try the default-browser links on the picker. The built-in Linux view identifies itself as Chrome-compatible, so Microsoft may label it as Chrome on Linux.

Rusty Outlook stores the startup choice in `startup.json`. The browser manages its own cookies, cache, and session. The native Graph client does not import these credentials.

## Try the native interface

Choose **Explore demo mailbox** to try reading, composing, and organizing mail and editing calendar events. The demo never sends mail. It resets when you leave, and files you explicitly save stay on disk.

### Connect a mailbox

To use the native interface with live mail, select **Advanced · Connect with Microsoft Graph**. Only this mode requires a Microsoft Entra application ID. Mail is read-only by default. You can opt into sending, organizing mail, and managing calendar events.

[Set up Microsoft Graph](docs/native-client.md#connect-a-mailbox) · [Features and limits](docs/native-client.md#mail-and-calendar) · [Keyboard shortcuts](docs/native-client.md#keyboard-shortcuts)

## Build from source

Install stable Rust with Cargo and your platform's build tools.

- **Windows** requires the MSVC Rust toolchain, Visual Studio C++ Build Tools, and a Windows SDK.
- **macOS** requires Xcode Command Line Tools.
- **Linux** supports X11 and Wayland. Install the development libraries for your distribution below. A desktop portal with a file chooser or Zenity provides attachment dialogs. Linux Secret Service is optional for the native client's saved sign-in.

<details>
<summary>Debian and Ubuntu dependencies</summary>

```sh
sudo apt install build-essential pkg-config libdbus-1-dev libx11-dev libxi-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev
```

</details>

<details>
<summary>Fedora dependencies</summary>

```sh
sudo dnf install gcc gcc-c++ pkgconf-pkg-config dbus-devel libX11-devel libXi-devel \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel mesa-libGL-devel \
  gtk3-devel webkit2gtk4.1-devel
```

</details>

```sh
git clone https://github.com/Max-Gulda/rusty-outlook.git
cd rusty-outlook
cargo build --release --locked
cargo run --release --locked -- --demo
```

Launch `target/release/rusty-outlook` (`.exe` on Windows) without arguments for Microsoft sign-in.

## Contributing

See the [contribution guide](CONTRIBUTING.md) for the code layout, local tests, and packaging checks. [Report a bug](https://github.com/Max-Gulda/rusty-outlook/issues/new?template=bug_report.yml) using sample data and remove personal information and sign-in details first.

[Report security vulnerabilities privately](SECURITY.md).

[Rusty Teams](https://github.com/danieldaeschle/rusty-teams) inspired the Linux browser profile. Rusty Outlook keeps the mailbox in that window without launching a debugging port or injecting scripts into Outlook.

## License

Rusty Outlook is available under the [MIT License](LICENSE).
