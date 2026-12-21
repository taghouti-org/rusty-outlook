# Report a security vulnerability

[Report a vulnerability privately on GitHub](https://github.com/Max-Gulda/rusty-outlook/security/advisories/new).
Keep details out of public issues and pull requests.

Include the Rusty Outlook version or commit, operating system, and the part
of the app affected. Describe the impact and the shortest steps to reproduce
the problem with sample data. For sign-in issues, include your browser
and whether the problem appeared in the background or in the sign-in window.

Remove email addresses, message contents, passwords, sign-in links, codes,
tokens, cookies, and session IDs from your report and attachments. Never
upload a browser profile, settings file, offline copy or local draft.

## Local AI access

The [MCP server](docs/mcp.md) is off by default. It binds to the local machine
and requires a token for the selected account. Anyone with that token and local
access can read mail and calendar data while the server is running. A connected
client can transmit those results to its provider. Never share the token in an
issue, prompt or command line. If it leaks, turn off access in Settings, remove
the old token from clients, and enable access again to issue a fresh token.

Local drafts, cached signatures, saved contacts, offline copies and MCP settings
are private files inside the account profile. Rusty Outlook does not encrypt
these files. Protect the device and backups accordingly.

## Sharing a build

Review the staged files, history, screenshots, workflow logs and release assets
before publishing. Use the demo mailbox for screenshots. A local Rust build can
embed absolute paths, including your home directory. Use a clean build runner
or remap build paths and inspect the final package before sharing it.

For example, on Linux with the default Cargo home, build from the repository root.

```sh
export RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=$PWD=/rusty-outlook"
export CFLAGS="-ffile-prefix-map=$HOME=/build -ffile-prefix-map=$PWD=/rusty-outlook"
export CXXFLAGS="$CFLAGS"
cargo build --locked --release
bash packaging/linux.sh
```

Check paths outside your home directory separately if you use custom build
or dependency locations.

For ordinary bugs, use the [public bug report form](https://github.com/Max-Gulda/rusty-outlook/issues/new?template=bug_report.yml).
