# Contributing to Rusty Outlook

Start with the [build instructions](README.md#build-from-source). You can test
the native interface with `cargo run --release --locked -- --demo`. It uses
sample messages and events and needs no Microsoft account.

## Reproduce a problem

For suspected vulnerabilities, [report privately](SECURITY.md).

Search [existing issues](https://github.com/Max-Gulda/rusty-outlook/issues)
first. For a new issue, include the app version or commit, operating system,
what you expected, what happened, and the shortest steps that reproduce it.
Mention whether you used the dedicated browser window, the built-in web
view, the demo, or Microsoft Graph. On Linux, include the browser name and
whether you use Wayland or X11.

Use synthetic examples. Keep real mail, screenshots of private accounts,
sign-in URLs, codes, tokens, cookies, browser profiles, and session IDs out
of public issues and pull requests.

## Where to make changes

| Area | Source |
| --- | --- |
| Startup and launch options | [main.rs](src/main.rs) |
| Account picker and native screens | [app.rs](src/app.rs) and [app/](src/app) |
| Microsoft sign-in window and Linux browser selection | [web.rs](src/app/web.rs) and [web/](src/app/web) |
| Native authentication and keyring | [session.rs](src/session.rs) |
| Mailbox worker, Graph requests, and offline data | [service.rs](src/service.rs), [graph.rs](src/graph.rs), [demo.rs](src/demo.rs) |
| Desktop packaging | [packaging/](packaging) and [desktop.yml](.github/workflows/desktop.yml) |

Keep network and keyring operations off the UI thread. The demo and live
client share the same mailbox commands. For a change to those commands,
check both backends. The [Graph](src/graph/contracts.rs) and
[sign-in](src/session/contracts.rs) tests use local HTTP servers.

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
`--smoke-test` to check the account screen and demo inbox, then with
`--web-smoke-test` to load a local page in a temporary web profile. On
headless Linux, install `xvfb` and `xauth` and run the following checks.

```sh
xvfb-run -a target/release/rusty-outlook --smoke-test
xvfb-run -a target/release/rusty-outlook --web-smoke-test
xvfb-run -a cargo test --release --locked link_opens_a_related_window -- --ignored
```

For changes to sign-in, test both account choices from `--accounts`. On
Wayland, verify that the picker closes and leaves one responsive window.
To check Microsoft's public sign-in pages in the built-in view, set
`RUSTY_OUTLOOK_SMOKE_SITE` to `work`, `personal`, `work-calendar`, or
`personal-calendar` for `--web-smoke-test`. These optional online tests stop
before authentication.

Pull requests that change the app or packaging run desktop checks on
Linux, Windows, and both Mac architectures. The manual
[desktop workflow](https://github.com/Max-Gulda/rusty-outlook/actions/workflows/desktop.yml)
also produces downloadable packages and can check the public sign-in pages.

## Packaging and artwork

- On Debian or Ubuntu, install `desktop-file-utils` and `jq`, then run
  `bash packaging/linux.sh` after a release build. On macOS, install `jq`
  and run `bash packaging/macos.sh`. Packages appear in `target/dist/`.
- Run `shellcheck packaging/*.sh` when changing the scripts.
- Edit [the source icon](assets/rusty-outlook.svg) and regenerate the PNG
  and ICO files with `bash packaging/icons.sh`. The script uses
  `rsvg-convert` and `icotool`.
- To refresh the documentation images, set `RUSTY_OUTLOOK_ACCOUNTS_SCREENSHOT`
  and `RUSTY_OUTLOOK_DEMO_SCREENSHOT` to separate PNG paths for the offline
  `--smoke-test`. Review the generated images before committing them.
