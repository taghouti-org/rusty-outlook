# Contributing to Rusty Outlook

Start with the [build instructions](README.md#build-from-source). You can test
the app with `cargo run --release --locked -- --demo`. It uses
sample messages and events and needs no Microsoft account.

## Reproduce a problem

For suspected vulnerabilities, [report privately](SECURITY.md).

Search [existing issues](https://github.com/Max-Gulda/rusty-outlook/issues)
first. For a new issue, include the app version or commit, operating system,
what you expected, what happened, and the shortest steps that reproduce it.
Mention whether you used a live account or the offline demo. For sign-in
issues, include your browser and sign-in method. On Linux, specify Wayland or X11.

Use synthetic examples. Keep real mail, screenshots of private accounts,
sign-in URLs, codes, tokens, cookies, browser profiles, and session IDs out
of public issues and pull requests.

## Where to make changes

| Area | Source |
| --- | --- |
| Startup and launch options | [main.rs](src/main.rs) |
| Sign-in, mail and calendar screens | [app.rs](src/app.rs) and [app/](src/app) |
| Microsoft sign-in and browser profiles | [session.rs](src/session.rs) and [browser.rs](src/session/browser.rs) |
| Outlook browser session and native reader | [outlook.rs](src/session/outlook.rs) and [outlook/](src/session/outlook/) |
| Mailbox worker, demo and offline data | [service.rs](src/service.rs), [demo.rs](src/demo.rs), [offline.rs](src/offline.rs) |
| Local MCP server and mailbox queries | [mcp.rs](src/mcp.rs), [mcp/](src/mcp), [agent.rs](src/session/outlook/agent.rs) |
| English and Swedish interface | [text.rs](src/text.rs) |
| Desktop packaging | [packaging/](packaging) and [desktop.yml](.github/workflows/desktop.yml) |

Keep browser operations off the UI thread. The demo and live client share
mailbox commands. Check both when changing the interface. Use synthetic
messages and appointments in the [browser tests](src/session/outlook/tests.rs).

## Check a change

Keep each pull request focused on one user-visible outcome. For a bug fix,
include a test that fails before the fix. Describe how you tested it and
call out any platform you could not verify.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

In a graphical session, run the packaged app or the release binary with
`--smoke-test` to check the sign-in screen, demo inbox and calendar. On headless Linux,
install `xvfb` and `xauth` and run the following check.

```sh
xvfb-run -a target/release/rusty-outlook --smoke-test
```

On Linux with a Chromium browser and `dbus-daemon`, run the browser and tray
tests on a virtual display and an isolated session bus. The browser test uses
a temporary profile and local fixtures for sign-in, session reuse, mail and
calendar actions, embedded Microsoft controls and all five MCP tools. MCP tests
use a random port and synthetic data. They need no credentials.

```sh
xvfb-run -a dbus-run-session -- cargo test --release --locked -- --ignored
```

Pull requests that change the app or packaging run desktop checks on
Linux, Windows, and both Mac architectures. The manual
[desktop workflow](https://github.com/Max-Gulda/rusty-outlook/actions/workflows/desktop.yml)
also produces downloadable packages.

## Releases

Each push to `main` that changes more than documentation runs
`.github/workflows/release.yml`. It tests the app, then builds, installs and
launches the Debian package. To publish, raise `version` in `Cargo.toml` and
`Cargo.lock`. The workflow creates the tag and the release, and installed
copies offer the update.

## Packaging and artwork

- On Debian or Ubuntu, install `desktop-file-utils` and `jq`, then run
  `bash packaging/linux.sh` after a release build. On macOS, install `jq`
  and run `bash packaging/macos.sh`. Packages appear in `target/dist/`.
- Run `shellcheck packaging/*.sh` when changing the scripts.
- Edit [the source icon](assets/rusty-outlook.svg) and regenerate the PNG
  and ICO files with `bash packaging/icons.sh`. The script uses
  `rsvg-convert` and `icotool`.
- To refresh the documentation images, set `RUSTY_OUTLOOK_ACCOUNTS_SCREENSHOT`,
  `RUSTY_OUTLOOK_DEMO_SCREENSHOT` and `RUSTY_OUTLOOK_CALENDAR_SCREENSHOT` to separate PNG paths for the offline
  `--smoke-test`. Review the generated images before committing them.
