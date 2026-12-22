# Using Rusty Outlook

## Connect a mailbox

Choose **Work or school** or **Personal**, then **Sign in with Microsoft**. Complete any password or multifactor prompts on your identity provider’s page. Rusty Outlook uses a Chromium-based browser with its own profile. You don't need a Microsoft application ID.

![Sign-in screen](accounts.png)

## Saved sign-in

Select **Stay signed in on this device** to reuse the same profile when you restart or update the app. A normal update replaces the binary and leaves the profile in place. Sign-in prompts can still appear if a session expires, the profile is unavailable, or your organization requires reauthentication. If a browser session can’t survive a restart, the sign-in window stays minimized. With the option off, the profile is temporary.

Click your account avatar to switch between connected accounts or add one. Each account has a separate browser profile, worker and mailbox. Finish an open editor before switching. To skip automatic sign-in, launch with `--accounts`. Select **Switch or add account** to open another saved profile.

**Sign out** and **Forget saved sign-in** remove the selected profile, including its local drafts, contacts, signature, Quick Steps, offline copy and AI access token. Save anything you want to keep first. Messages and meetings already saved to Microsoft stay there. Closing the app normally keeps remembered accounts.

## Mail and calendar

### Find and organize mail

- Use the left rail to switch between Mail and Calendar. The **Settings** gear controls the ribbon, appearance, English or Swedish, notifications, tray icon, meeting reminders and Undo send.
- Choose **Focused** or **Other** when Outlook offers those tabs. The folder pane shows unread counts where available. Right-click a folder to change Favorites. Select **New folder** to create one.
- Typing filters loaded messages. Press **Enter** or click the magnifying glass to search across folders. Use advanced search to combine criteria. **Load more** adds another page. Clear search to return to the folder. Sorting and filters generally apply to loaded rows. Rusty Outlook can also request a sort from Outlook when dates or sizes are missing.
- Opening a conversation requests an immediate read update. In **Unread** it stays open until you move on. Right-click a row to mark it read or unread or change its flag. If Outlook cannot confirm a change, refresh before retrying.
- Use checkboxes, Ctrl/Command-click or Shift-click to select conversations. The ribbon offers actions including archive, move, report, categorize, pin and snooze. Actions apply to conversations as grouped by Outlook. Bulk actions run in order and stop on the first failure. Earlier changes can already have taken effect.
- **Quick Steps** combines mark read, flag and move. Use **Inbox rules** for server-side rules. **People** includes local contacts, recent correspondents and a link to Microsoft’s directory. **Microsoft To Do** and **Open shared mailbox** use Microsoft’s signed-in controls. Shared mailboxes require a work or school account with permission.
- Messages are drawn as HTML at the width of the reading pane, with working links. The drawing uses a separate blank page that can’t run scripts. In dark mode their colours are turned dark as well. Choose **Show as text** to select or copy text. Opening a conversation also opens its earlier messages and folded quotes. If a message is incomplete or doesn’t open, choose **Settings → Save layout report**. The report masks words, names and addresses and stays on your device. **Original message** shows Outlook’s HTML rendering in a read-only panel. Remote content follows Outlook’s settings. Select an attachment to save it under an unused name.
- While idle, the app checks the first page of the active folder every three seconds. Search, paging and Microsoft editors can pause these updates. **Refresh** spins while checking for updates and shows a checkmark on success. Desktop notifications and tray availability depend on your operating system.
- Closing the window keeps Rusty Outlook running in the tray, so mail and reminders continue. The tray icon shows a red dot while your inbox has unread mail. Click the tray icon or start the app again to bring the window back. If you close the window on search results or after **Load more**, it returns to the inbox so it can notify you. Choose **Quit** in the tray menu to exit. To exit on close instead, clear **Keep running in the tray when I close the window** in Settings. The sign-in screen, the demo and offline reading always exit. On Wayland the window is minimized and may pause updates until you reopen it.

### Updates

On Linux, the app checks GitHub for a new release when it starts and every six hours. The Debian package downloads it, checks its SHA-256 checksum and offers **Install and restart**. Your system asks for an administrator password. Other Linux copies open the download page instead. Clear **Check for updates automatically** in Settings to stop, or choose **Check now**.

### Notifications and starting at login

- A new message in the inbox shows its sender and subject. Click the notification to open it. Several messages at once are listed together and open the inbox. If another folder or inbox tab is open, the notification only says that there is new mail.
- Clear **Show the sender and subject** in Settings to keep names and subjects out of notifications. **Notify me about new mail** turns them off. Do Not Disturb hides them.
- On Linux, choose **Open in the tray when I log in** to start without a window. The window opens if you need to sign in, or if the desktop has no system tray. `--background` does the same from a terminal.
- A notification also tells you once when an update is waiting while the window is hidden or behind others.

### Compose and send

- Select **New mail**, **Reply**, **Reply all** or **Forward**. Use **Cc** or **Bcc** beside the To field to add copies. Attach or drop files up to 25 MB in total. Outlook or your organization may impose a lower limit.
- Type part of a name or email address in **To**, **Cc**, **Bcc** or **Invite**. Saved contacts and addresses from the loaded message list appear first. After two characters and a short pause, Rusty Outlook asks your signed-in Outlook account for matching people. **↑** and **↓** move through the list. Click a match or press **Enter** or **Tab** to insert it. **Esc** dismisses the list. Commas and semicolons separate recipients.
- **Signature** previews your default for new mail in Outlook on the web. A remembered account restores the last preview from this device, including formatting, links and available inline images. Temporary accounts keep the preview in memory for the session.
- Rusty Outlook checks for changes in the background after sign-in and every 15 minutes while running. If a check fails, the last preview stays visible. Choose **Signature → Refresh from Outlook** to check immediately. Outlook applies the actual signature when preparing the draft, including the default for replies and forwards. Check it during review.
- To use a local text signature, open **Signature → Signature settings** and enter one. Choose **Insert local signature** or enable automatic insertion for new messages. Check the final signature during review, especially for images and links.
- Remembered accounts autosave unsent messages and attached files on your device. **More options → Save locally** closes the editor. Open **Local drafts** to resume. **Discard** removes the local draft. Use **Save draft** on new mail or edit an existing Outlook draft to work in Microsoft’s editor.
- **Review and send** prepares the message in Outlook, including attachments and any read receipt request. Check the recipients, subject, text and filenames before choosing **Send**. The Undo send countdown delays submission for ten seconds by default. After submission, check Sent and Drafts if delivery is uncertain. Cancelling review leaves the native editor open and Outlook may retain a draft.
- If recipients or fields cannot be verified, the Outlook editor opens inside the app. Check the draft, fill in anything missing and finish there. **Back to Rusty Outlook** keeps your native copy. Choose **Done in Outlook** only when finished. Check Sent and Drafts before retrying.
- **Schedule send** opens Outlook’s scheduling controls. Confirm the date and time there. Scheduling and sending directly in Microsoft’s editor use its own controls and timing.

### Calendar

- Select the calendar icon or start with `--calendar`. Choose **Day**, **Week**, **Month** or **Agenda**. In narrow windows Agenda opens first. Month loads extra weeks in the background. Select **Today** to return to the current date.
- Choose **New event** or double-click a time slot. Enter attendees, Teams meeting and recurrence options as needed. Use **Scheduling Assistant** for availability. Drag an appointment to propose a move.
- **Review in Outlook** opens the signed-in event editor inside Rusty Outlook. Compare the proposal with the editor, especially times, attendees and recurrence. Fill in any missing fields and save or send in Outlook. Select **Done in Outlook** after saving. **Back to Rusty Outlook** returns without confirming the proposal.
- Open an appointment or invitation to respond, edit or remove it. Confirm the operation and any series scope in Microsoft’s controls. **Shared calendars** uses your account’s existing permissions.
- Calendar loads in a separate hidden tab alongside Mail. Switching back shows cached events while checking for changes. If a load fails, **Refresh** can reopen Calendar without restarting Mail. The reader recognizes English and Swedish event labels. For best results, start the week on Monday and use the same time zone on your device and in Outlook. Reminders use timed events the app can read while running.

### Availability and local data

Rusty Outlook reads the controls that Microsoft renders. Account permissions, language, layout and service changes can affect results. Some actions open Microsoft’s own controls inside the app. If a control is unavailable, **Open Outlook** in Mail opens the dedicated browser window. Close it and use **Refresh** to return.

**Keep a copy for offline reading** in Settings saves up to 200 recent message previews, text from messages opened while enabled, and eight weeks of calendar data for a remembered account. The copy omits attachment contents, inline images and Bcc fields, and skips Drafts, Junk and Deleted folder lists. Select **Work offline** from sign-in or launch with `--offline`. The copy is read-only, can be out of date, and is deleted when you switch the setting off.

Per-account files live under `rusty/` in each private browser profile. These include the Outlook signature preview (`signature.json`), local drafts with their attachments, contacts, preferences specific to that account, and any enabled offline copy or MCP token. Rusty Outlook does not encrypt these files. The browser also manages its own cache and session data. Use a protected device and backups.

**Settings → MCP** optionally grants local AI clients read access to mail and calendar data. [Connect a client or revoke access](mcp.md). MCP is off by default.

**Explore demo mailbox** uses sample data. Nothing is sent and the demo resets when you leave. Files you explicitly save stay on disk.

## Keyboard shortcuts

Use Command on macOS and Ctrl on Windows and Linux.

| Shortcut | Action |
| --- | --- |
| Ctrl/Command + F | Focus search, then press Enter to search across folders |
| Ctrl/Command + A | Select visible messages when no text field has focus |
| F5 | Refresh the folder or calendar |
| Esc | Clear a selection or search, return to the list or ask to discard an edit |
| Ctrl/Command + N | Start a new message or calendar event |
| Ctrl/Command + R | Reply to the selected message |
| Ctrl/Command + S | Save a supported draft or review an event |
