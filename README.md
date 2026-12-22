# <img src="assets/icon.png" width="38" alt=""> Rusty Outlook

A fast native Outlook mail and calendar client for Linux, written in Rust. It signs in through your own browser, so you don't need a Microsoft application ID.

[Install](#install) · [Connect a mailbox](#connect-a-mailbox) · [User guide](docs/native-client.md) · [Releases](https://github.com/taghouti-org/rusty-outlook/releases)

![The demo inbox in dark mode, with the folder list, messages and an open email](docs/inbox.png)

## What it does

- **Full emails:** messages appear as HTML with working links, attachments and the whole earlier exchange.
- **Mail tools:** search, reply, forward, move, flag, categorize, snooze and pin. You check the recipients before anything is sent.
- **Calendar:** day, week, month and agenda views, with meeting reminders.
- **Stays in the tray:** closing the window keeps it running. A red dot on the icon means unread mail. It can start there when you log in.
- **Useful notifications:** see who wrote and the subject, and click to open the message.
- **Dark by default:** emails are dark too. Switch to light in **Settings**.
- **Updates itself:** the Debian package finds new versions and installs them when you agree.
- **Several accounts**, optional offline reading, and optional read access for [local AI clients](docs/mcp.md).

![A week of demo appointments in dark mode](docs/calendar.png)

## Install

On Debian or Ubuntu (64-bit Intel or AMD, Ubuntu 22.04 or newer):

```sh
curl -fLO https://github.com/taghouti-org/rusty-outlook/releases/latest/download/rusty-outlook_amd64.deb
sudo apt install ./rusty-outlook_amd64.deb
```

You also need Chrome, Chromium, Edge, Brave or Vivaldi for signing in. Start **Rusty Outlook** from your applications menu, or try it without an account:

```sh
rusty-outlook --demo
```

For other Linux distributions, the [latest release](https://github.com/taghouti-org/rusty-outlook/releases/latest) has a `.tar.gz` with the program. On Windows and macOS, [build it from source](#build-from-source).

### Updates

The app checks GitHub when it starts and every six hours. It downloads a new version, compares it with the checksum published with the release, and shows **Install and restart**. Your system then asks for an administrator password. Turn checks off, or run one now, in **Settings → Updates**.

The `.tar.gz` version only tells you about a new release and opens the download page.

## Connect a mailbox

1. Select **Work or school** or **Personal**.
2. Select **Stay signed in on this device** to keep your sign-in for next time.
3. Choose **Sign in with Microsoft** and finish in the window that opens.

Rusty Outlook reads the Outlook web page in a separate, hidden browser profile. What works depends on your account, your organization and Microsoft's page. If something is unavailable, choose **Open Outlook**. The [user guide](docs/native-client.md) covers every feature, keyboard shortcuts and where your data is stored.

## Build from source

You need stable Rust. On Debian or Ubuntu, install these libraries first:

```sh
sudo apt install build-essential pkg-config libx11-dev libxi-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libgl1-mesa-dev
```

<details>
<summary>Fedora, Windows and macOS</summary>

- **Fedora:** `sudo dnf install gcc gcc-c++ pkgconf-pkg-config libX11-devel libXi-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel mesa-libGL-devel`
- **Windows:** the MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK
- **macOS:** Xcode Command Line Tools

</details>

```sh
git clone https://github.com/taghouti-org/rusty-outlook.git
cd rusty-outlook
cargo run --release --locked -- --demo
```

To make a `.deb` yourself, install `jq` and `desktop-file-utils`, then run `cargo build --release --locked` and `bash packaging/linux.sh`. The [contribution guide](CONTRIBUTING.md) explains the code, tests and releases.

## Credits and license

This is a fork of [Max-Gulda/rusty-outlook](https://github.com/Max-Gulda/rusty-outlook), and follows ideas from [Rusty Teams](https://github.com/danieldaeschle/rusty-teams). It is not affiliated with Microsoft.

Available under the [MIT License](LICENSE).
