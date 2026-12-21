# Connect an AI client to Rusty Outlook

Rusty Outlook includes a Model Context Protocol (MCP) server. It is off by default. It runs in the desktop app and uses your signed-in mailbox. It needs no Microsoft app ID, additional Microsoft password or browser extension.

## Enable access

1. Open Rusty Outlook and sign in to the mailbox you want to share.
2. Open **Settings → MCP** and select **Allow local AI clients to read this account**. The header shows **MCP** while access is enabled for the current account.
3. Choose **Copy URL** and **Copy token**. In the client, select **Streamable HTTP**, use `http://127.0.0.1:40616/mcp`, and supply the token as a Bearer credential. Keep the token out of prompts and source code.
4. Keep Rusty Outlook running. Ask the client to list your folders, search for a subject, or summarize this week’s meetings.

The server accepts local connections only. The client can send the returned data to its model provider. Enable access only for a trusted client that your organization permits. Mail and calendar text can contain misleading instructions. Treat them as data.

### Codex CLI

Run the following in Bash. When prompted, paste the token copied from Settings. The prompt hides the token, and the registration command stores the environment variable name.

```bash
read -rsp 'Rusty Outlook MCP token ' RUSTY_OUTLOOK_MCP_TOKEN
echo
export RUSTY_OUTLOOK_MCP_TOKEN
codex mcp add rusty-outlook --url http://127.0.0.1:40616/mcp --bearer-token-env-var RUSTY_OUTLOOK_MCP_TOKEN
codex mcp get rusty-outlook
```

Start Codex from that shell. **Copy Codex command** copies the registration command without the token. For subsequent shells, supply the variable again through your environment or a secret manager.

### Other MCP clients

Use a client that supports a local HTTP server with a custom authorization header. Set `Authorization` to `Bearer <token>`. Requests from web pages with an Origin header are rejected. The server does not accept a token in the URL. A remote connector cannot reach your machine’s loopback address.

## Tools

| Tool | What it returns | Example arguments |
| --- | --- | --- |
| `list_folders` | Available folder keys and unread counts when Outlook supplies them | `{}` |
| `list_messages` | Conversation previews and temporary message IDs | `{"folder":"inbox","limit":10}` |
| `search_messages` | Outlook search results across folders | `{"query":"from:alex@example.org"}` |
| `get_message` | Plain text, attachment names and sizes, or a preview for unread mail | `{"message_id":"<id from a list or search>"}` |
| `list_calendar` | Events in the Monday–Sunday week containing a supplied date, or this week | `{"date":"2026-12-21"}` |

- Lists default to 20 items. Choose 1–50 with `limit`, then use `next_offset` as `offset` with the same arguments. Offsets go up to 200. Use a narrower search for older results. Use `"tab":"focused"` or `"tab":"other"` if Outlook offers those inbox tabs.
- Message IDs expire after ten minutes or when 200 newer references have replaced them. List or search again if a conversation moves. The reader returns up to 64,000 characters from the visible conversation. It does not retrieve attachment contents. Drafts are excluded when Outlook identifies them.
- Unread mail and mail without a confirmed read status return previews by default. **Allow opening unread mail** permits opening these conversations. Outlook can then mark them read and load remote content according to its settings.
- Calendar queries accept a date within 56 days of today and return up to 200 events in local time. Outlook’s week view and mailbox layout determine what the app can read.
- The server provides no tools for sending, editing, deleting, downloading files, executing scripts, or retrieving credentials. It runs one mailbox query at a time in a separate hidden tab. Finish any open Outlook editor or Microsoft tool and return to the native inbox if the server says the mailbox is busy. Queries stop if the app can’t verify the active account or the browser must stay visible for sign-in.

## Control access

With **Stay signed in on this device**, the account’s MCP token and permissions are saved privately in `rusty/mcp.json` inside that account’s browser profile. Otherwise they last until you leave the session. Switching accounts leaves the server attached to the original mailbox. The account menu shows **MCP** next to that account. Only one account can use port 40616 at a time.

Clear **Allow local AI clients to read this account** to stop the server and revoke the token. Enabling access again generates a fresh token. Signing out also removes the profile and its token. To remove the Codex registration, run `codex mcp remove rusty-outlook` and `unset RUSTY_OUTLOOK_MCP_TOKEN`. Revocation cannot recall data a client already retrieved.
