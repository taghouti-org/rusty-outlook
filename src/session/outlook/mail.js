async (action, id, workOrigin, args, handler, content, html, extras) => {
    const origins = [
        workOrigin, "https://outlook.office365.com",
        "https://outlook.cloud.microsoft", "https://outlook.live.com"
    ];
    if (location.href === "about:blank") return null;
    if (!origins.includes(location.origin)) return { state: "login" };
    if (!/^\/mail(?:\/|$)/.test(location.pathname) &&
        !(action === "identity" && /^\/calendar(?:\/|$)/.test(location.pathname))) return null;

    // Mail content must never supply a toolbar action, attachment or recipient.
    const bodySelector = '[id^="UniqueMessageBody"], [data-app-section="MessageBody"], .allowTextSelection[role="document"]';
    const visible = el => el?.getClientRects().length && !el.closest('[aria-hidden=true]')
        && getComputedStyle(el).visibility !== "hidden";
    const chrome = (root, selector) => [...(root?.querySelectorAll(selector) || [])]
        .filter(el => visible(el) && !el.closest(bodySelector + ', [contenteditable=true] *'));
    const account = () => {
        const profile = document.getElementById("O365_MeFlexPane_ButtonID");
        if (profile && !profile.closest(bodySelector + ', [contenteditable=true]'))
            return profile.title || profile.getAttribute("aria-label") || "";
        // Some layouts show the mailbox only at the root of the folder tree.
        const roots = [...document.querySelectorAll('[role=tree] [role=treeitem][aria-level="1"][data-folder-name*="@"]')]
            .filter(el => !el.closest(bodySelector + ', [contenteditable=true]'));
        if (roots.length === 1) return roots[0].getAttribute("data-folder-name");
        return document.title.includes("@") ? document.title : "";
    };
    if (action === "identity") return {account:account()};
    const label = el => (el.getAttribute("aria-label") || el.title || el.innerText || "").replace(/\s+/g," ").trim();
    const button = (root, pattern) => chrome(root, 'button,[role=button],[role=menuitem],[role=menuitemradio],[role=menuitemcheckbox]')
        .find(el => !el.matches(':disabled,[aria-disabled=true]') && pattern.test(label(el)));
    // Icon fonts draw their glyphs with private-use characters.
    const textLines = el => el.innerText.split(/\n+/)
        .map(s => s.replace(/[\p{Co}\u200B-\u200F\uFEFF]/gu, "").trim()).filter(Boolean);
    const wait = (ms = 100) => new Promise(resolve => setTimeout(resolve, ms));
    const until = async (probe, attempts = 30) => {
        for (let i = 0; i < attempts; i++) {
            const found = probe();
            if (found) return found;
            await wait();
        }
    };
    const list = chrome(document, '[data-app-section="MessageList"],[role="listbox"]:has([data-convid], [data-itemid])')
        .find(el => !el.closest('[data-app-section="MailReadCompose"]'));
    // Narrow Outlook layouts can hide the message list while composing.
    const independent = action === "send" || action === "signature" || action === "upload"
        || (action === "prepare" && args.kind === "new" && !id);
    if (!list && !independent) return null;
    const selector = '[data-convid], [data-itemid], [role="option"]';
    const rows = () => chrome(list, selector)
        .filter(row => row.innerText.trim() && !row.parentElement.closest(selector) && !row.matches("a, button, input"));
    const key = row => row.getAttribute("data-convid") || row.getAttribute("data-itemid")
        || row.querySelector("[data-convid]")?.getAttribute("data-convid")
        || row.querySelector("[data-itemid]")?.getAttribute("data-itemid") || row.id;
    const unread = row => row.matches('[data-is-read=false]') ||
        /^(?:unread|oläst)\b/i.test(row.getAttribute("aria-label") || "");
    const confirmedRead = row => !unread(row) && (row.matches('[data-is-read=true]')
        || /^(read|läst)(?:[,.:]|$)/i.test(row.getAttribute("aria-label") || "")
        || !!row.querySelector(':is(button,[role=button]):is([aria-label^="Mark as unread" i],[aria-label^="Markera som oläst" i],[title^="Mark as unread" i],[title^="Markera som oläst" i])'));
    const read = row => {
        if (confirmedRead(row)) return true;
        return !unread(row)
            && !row.querySelector('[data-icon-name="MailUnread"],[aria-label^="Mark as read" i],[aria-label^="Markera som läst" i],[title^="Mark as read" i],[title^="Markera som läst" i]');
    };
    const flagged = row => /\b(flagged|flaggat|flaggad)\b/i.test(row.getAttribute("aria-label") || "")
        || !!row.querySelector('[data-icon-name="FlagFilled"],[aria-label^="Unflag" i],[aria-label^="Remove flag" i],[aria-label^="Ta bort flagga" i],[title^="Remove flag" i],[title^="Ta bort flagga" i]');
    const categories = row => chrome(row,'[data-category],[aria-label^="Category:" i],[aria-label^="Kategori:" i]')
            .map(el=>el.getAttribute("data-category") || label(el).replace(/^[^:]+:\s*/,""));
    const pinned = row => !!row.querySelector('[data-icon-name="PinFilled"],[title^="Unpin" i],[aria-label^="Unpin" i],[aria-label^="Ta bort fäst" i]')
            || /\b(pinned|fäst)\b/i.test(row.getAttribute("aria-label") || "");
    if (action === "status") {
        return {state: "mail", account:account() || document.title || "Outlook"};
    }
    let scroll = rows()[0]?.parentElement;
    while (scroll && scroll !== document.body && !(scroll.scrollHeight > scroll.clientHeight
        && /auto|scroll/.test(getComputedStyle(scroll).overflowY))) scroll = scroll.parentElement;
    if (scroll === document.body) scroll = null;
    // Outlook recycles rows as the list scrolls. Return to the page that showed this item.
    const positions = list && (list.rustyOutlookPositions ??= new Map());
    if (action === "list") positions.clear();
    if (scroll && action!=="watch") {
        const top = handler ? positions.get(id) : Number(id);
        if (top != null && scroll.scrollTop !== top) {
            scroll.scrollTop = top;
            await wait(300);
        }
    }
    const tabs = () => chrome(document, '[role=tab], [data-app-section=MessageList] button')
        .filter(el => !el.closest(selector))
        .map(el => ({el,tab:/^(focused|prioriterad)\b/i.test(label(el)) ? "focused"
            : /^(other|övrig|övriga)\b/i.test(label(el)) ? "other" : null})).filter(t => t.tab);
    const activeTab = () => tabs().find(t => t.el.matches('[aria-selected=true],[aria-pressed=true],[data-is-selected=true]'))?.tab;
    const folderRoot = () => chrome(document, '[data-app-section=FolderPane],[data-app-section=FolderList],[role=tree]')
        .find(el => !el.closest('[data-app-section=MailReadCompose]'));
    const folders = () => {
        const known = {
            inbox:"inbox", inkorg:"inbox", drafts:"drafts", utkast:"drafts",
            sent:"sent", "sent items":"sent", skickat:"sent", archive:"archive", arkiv:"archive",
            junk:"junk","junk email":"junk", skräppost:"junk","deleted items":"trash","borttagna objekt":"trash",
            snoozed:"snoozed", snoozat:"snoozed",
            "boîte de réception":"inbox", brouillons:"drafts", "éléments envoyés":"sent", archives:"archive",
            "courrier indésirable":"junk", "éléments supprimés":"trash"
        };
        return chrome(folderRoot(),'[role=treeitem],[data-folder-id],[data-folderid]').flatMap(el => {
            const lines = textLines(el);
            // Outlook stores this name in lower case. Prefer the spelling on screen.
            const stored = el.getAttribute("data-folder-name");
            const shown = stored && lines.find(s => s.toLocaleLowerCase() === stored.toLocaleLowerCase());
            const name = (shown || stored || lines[0] || label(el).split(",")[0])
                .replace(/\s+\[\d+\]$/,"").trim();
            if (!name || name.includes("@") || /^(folder[s]?|mappar|favorites|favoriter|go to groups|gå till grupper|groups|grupper)$/i.test(name)
                || (!el.hasAttribute('role') && el.parentElement.closest('[role=treeitem]'))) return [];
            const count = el.getAttribute("data-unread-count") || label(el).match(/(\d{1,3}(?:[ .,\u00A0\u202F]\d{3})+|\d+)\s+(?:unread|oläst|non lu)/i)?.[1].replace(/\D/g,"")
                || lines[1]?.match(/^\[?(\d+)\]?$/)?.[1] || lines[0]?.match(/\s+(\d+)$/)?.[1];
            return [{el, folder:known[name.toLocaleLowerCase()] || {custom:name},
                unread:count == null ? null : Number(count)}];
        });
    };
    if (handler) {
        const row = () => rows().find(row => key(row) === id);
        if (id && ["prepare", "change", "download", "inspect"].includes(action)) {
            const target = row();
            if (!target || (!target.matches('[data-convid],[data-itemid]') &&
                !target.querySelector('[data-convid],[data-itemid]'))) return null;
        }
        const pane = () => chrome(document, '[data-app-section="MailReadCompose"], [data-app-section="ReadingPane"], #ReadingPaneContainerId')[0];
        return handler({action, id, args, list, pane, row, rows, key, read, confirmedRead, flagged, pinned, categories,
            visible, chrome, label, button, bodySelector, wait, until, tabs, activeTab, folders, folderRoot,
            account, textLines, html, extras, render:parts => content(parts, visible, chrome, label)});
    }

    if (action==="watch" && (scroll?.scrollTop>2 || list.closest('[aria-busy=true]') || chrome(list,'[role=progressbar]').length)) return null;
    const items = [];
    for (const row of rows().slice(0, 120)) {
        const id = key(row);
        if (!id || items.some(m => m.id === id)) continue;
        if (scroll) positions.set(id, scroll.scrollTop);
        const description = row.getAttribute("aria-label") || "";
        const lines = textLines(row);
        if (lines.length > 2 && /^\p{Lu}{1,2}$/u.test(lines[0])) lines.shift();
        const sender = lines.shift() || "";
        const when = lines.findIndex(s => /^(?:(?:\p{L}{2,4}\.? )?\d{1,2}:\d{2}|(?:\p{L}{2,4}\.? )?\d{4}-\d\d-\d\d|(?:\p{L}{2,4}\.? )?\d{1,2}\/\d{1,2}(?:\/\d{2,4})?)(?:\s|$)/u.test(s));
        const displayedTime = when >= 0 ? lines.splice(when, 1)[0] : null;
        const subject = lines.shift() || description || "(No subject)";
        const address = row.querySelector("[data-sender-email]")?.getAttribute("data-sender-email") || sender.match(/[\w.+-]+@[\w.-]+\.\w+/)?.[0];
        const person = {emailAddress: {name: sender, address}};
        const timestamp = row.querySelector("time[datetime]")?.dateTime || row.getAttribute("data-received-at")
            // The tooltip of the short time has the full local date.
            || [...row.querySelectorAll("[title]")].map(el => el.title.match(/(\d{4}-\d\d-\d\d) (\d\d:\d\d)$/))
                .filter(Boolean).map(m => `${m[1]}T${m[2]}`)[0];
        const size = Number(row.getAttribute("data-size")) || null;
        items.push({
            id, subject, displayedTime, from: person, bodyPreview: lines.join(" "), pinned:pinned(row), categories:categories(row), size,
            receivedDateTime: Number.isFinite(Date.parse(timestamp)) ? new Date(timestamp).toISOString() : null,
            isRead: read(row), isDraft: row.matches('[data-is-draft=true]') || /^(draft|utkast)\b/i.test(description),
            hasAttachments: !!row.querySelector('[data-icon-name="Attach"], [data-icon-name="AttachRegular"]')
                || /\b(?:has attachments?|har bifogade filer|contient des pièces jointes)\b/i.test(description),
            flag: flagged(row) ? {flagStatus: "flagged"} : null
        });
    }
    const next = scroll && scroll.scrollTop + scroll.clientHeight < scroll.scrollHeight - 2
        ? String(Math.floor(scroll.scrollTop + scroll.clientHeight * 0.85)) : null;
    return {state:"mail", items, next, folders:folders().map(({folder,unread}) => ({folder,unread})), tab:activeTab() || null};
}
