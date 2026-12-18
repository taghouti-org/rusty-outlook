# The native mail and calendar client

To try the native interface without a Microsoft account, choose **Explore demo mailbox**. The demo uses local sample data. To use Outlook on the web instead, go back to [Microsoft sign-in](../README.md#sign-in-and-use-outlook).

## Connect a mailbox

The native client uses a public Microsoft Entra application ID. If you have an approved desktop registration, start at step 4. Never enter a client secret. Enter your password only on Microsoft's sign-in page.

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

## Saved sign-in

The Graph client renews the session while it is open. **Stay signed in** stores a refresh token in Windows Credential Manager, macOS Keychain or Linux Secret Service. If the keyring is unavailable, the app warns you and keeps the new session in memory.

The app stores public configuration separately in `settings.json` in the user's configuration directory. Mail, event data and access tokens are kept in memory. **Sign out** closes this window’s session and removes the saved sign-in if it still belongs to this session. If automatic sign-in fails, use **Forget saved sign-in**. Browser cookies and previously granted Microsoft consent are managed separately.

To prefill a client ID, set `RUSTY_OUTLOOK_CLIENT_ID` before launch. Distributors can set `RUSTY_OUTLOOK_DEFAULT_CLIENT_ID` at build time or as a GitHub Actions variable for manual builds. Only use a public ID you are authorized to distribute.

## Mail and calendar

- Browse Inbox, Drafts, Sent, Archive, Junk and Deleted. Opening a message preserves its read status. Use the toolbar to change read status, flag, archive, move to Deleted or return a message to Inbox.
- Type to filter loaded messages. Press **Enter** or use the search button to search the current folder on the server. Select **Load more** for another page. Unread and Flagged apply to loaded messages.
- Compose plain-text messages with To, Cc and Bcc. Separate addresses with commas or semicolons. Save a new message as a draft, reopen it to edit or send it, reply or forward. **Reply all** puts the other visible recipients in Cc so you can review or remove them before sending. A successful send means Microsoft accepted the request for delivery.
- Attach files totaling up to **2.5 MB** to a new message. Editing a draft retains its existing attachments and saves its body as plain text. Choose an attachment in the reading pane to save it under an unused filename.
- Browse the primary calendar one week at a time in your computer's local time zone. Select an event title for details. Create, reschedule or remove individual timed personal events. The app preserves existing event notes when editing. For meetings, recurring series, all-day events or other advanced edits, use **Open in Outlook** when available.

The client supports one active mailbox on Microsoft's global Graph service. Live mail requires a network connection. The reading pane requests plain text and does not load external images. This version has no offline mailbox cache, rich-text editor or background sending after exit.

## If something changes while you edit

- **Draft or event changed.** The app checks the original version before saving edits or deleting an event. If Microsoft reports a conflict, keep the editor open while you copy your changes. Then discard the local edit, refresh, and reopen the item to merge your changes.
- **Send status uncertain.** Check Sent and Drafts before trying again. A connection can drop after Microsoft accepts a request.
- **Keyring unavailable.** Unlock the system keyring and try again. A warning about an older saved sign-in means you can remove it with **Forget saved sign-in** in the advanced setup.

## Keyboard shortcuts

Use Command on macOS and Ctrl on Windows and Linux.

| Shortcut | Action |
| --- | --- |
| Ctrl/Command + N | Start a new message or calendar event |
| Ctrl/Command + F | Focus the mail filter |
| Ctrl/Command + R | Reply to the open message |
| Ctrl/Command + S | Save a new message as a draft, update a draft or save an event |
| F5 | Refresh the current folder or week |
| Esc | Clear a search, return to the message list or ask to discard edits |
