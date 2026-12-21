async ({args, row, rows, chrome, button, label, read, flagged, pinned, categories, until, wait}) => {
    const action = args.custom ? "custom" : args.action || args;
    const target = row();
    if (!target || rows().some(r => r !== target && r.matches('[aria-selected=true]') && target.matches('[aria-selected=true]')))
        return null;
    const exact = name => ({test: text => text === name});
    const matches = {
        read: read, unread: r => !read(r), flag: flagged, unflag: r => !flagged(r),
        pin: pinned, unpin: r => !pinned(r), category: r => categories(r).includes(args.name) === args.on
    }[action];
    const done = () => {
        const current = row();
        return matches ? current && matches(current) : !current;
    };
    if (done()) return {state:"changed"};

    // In Deleted Items and search results Delete may be permanent. Only use Move there.
    const inFolder = /^\/mail\/(?:\d+\/)?(?:inbox|sentitems|archive|drafts)(?:\/|$)/i.test(location.pathname);
    const controls = {
        read: /^(mark as read|markera som läst)\b/i,
        unread: /^(mark as unread|markera som oläst)\b/i,
        flag: /^(flag|flag message|flagga|flagga meddelande|flagga för uppföljning)(?:$| \()/i,
        unflag: /^(unflag|remove flag|clear flag|ta bort flaggan?|rensa flagga|avflagga)(?:$| \()/i,
        pin: /^(pin|pin message|fäst|fäst meddelande)(?:$| \()/i,
        unpin: /^(unpin|unpin message|ta bort fäst.*|lossa)(?:$| \()/i,
        archive: /^(archive|arkivera|arkiv)(?:\s*\(.*\))?$/i,
        delete: inFolder && /^(delete|ta bort)(?:$| \()/i,
        spam: /^(report junk|report spam|rapportera skräppost)$/i,
        phishing: /^(report phishing|rapportera nätfiske)$/i
    };
    const move = /^(move to|move|flytta till|flytta)(?:\s*[.…›(].*)?$/i;
    const report = /^(report|rapportera)$/i;
    const parent = {
        category: /^(categorize|categorise|kategorisera)\b/i,
        snooze: /^(snooze|snooza|skjut upp)\b/i,
        spam:report, phishing:report
    }[action] || move;
    const deleted = /^(deleted items|deleted|borttagna objekt|borttaget)$/i;
    const submenu = {
        inbox: /^(inbox|inkorg)$/i, archive: /^(archive|arkiv)$/i,
        deleteditems:deleted, delete:deleted, junkemail: /^(junk email|junk|skräppost)$/i,
        custom: exact(args.custom), category:exact(args.name),
        snooze: {
            later: /^(later today|senare i dag|senare idag)\b/i,
            tomorrow: /^(tomorrow|i morgon|imorgon)\b/i,
            nextWeek: /^(next week|nästa vecka)\b/i
        }[args.when],
        spam:controls.spam, phishing:controls.phishing
    }[action];
    const menus = () => chrome(document, '[role=menu], [role=listbox], .ms-ContextualMenu')
        .filter(el => !el.contains(target));
    const previous = new Set(menus());
    const menuItem = pattern => menus().filter(m => !previous.has(m)).map(m => button(m,pattern)).find(Boolean);
    let pattern = controls[action];
    let item = pattern && button(target, pattern);
    if (!item) {
        target.dispatchEvent(new MouseEvent("mouseover", {bubbles:true}));
        await wait();
        if (matches && done()) return {state:"changed"};
        if (target !== row()) return null;
        item = pattern && button(target, pattern);
    }
    if (!item) {
        const rect = target.getBoundingClientRect();
        target.dispatchEvent(new MouseEvent("contextmenu", {
            bubbles:true, cancelable:true, button:2, clientX:rect.left+20, clientY:rect.top+10
        }));
        const entry = await until(() => (pattern && menuItem(pattern)) || (submenu && menuItem(parent)), 15);
        if (matches && done()) return {state:"changed"};
        if (!entry || target !== row()) return null;
        if (pattern && pattern.test(label(entry))) item = entry;
        else {
            pattern = submenu;
            entry.dispatchEvent(new MouseEvent("mouseover", {bubbles:true}));
            if (!await until(() => menuItem(pattern), 4)) entry.click();
            item = await until(() => menuItem(pattern));
        }
    }
    if (matches && done()) return {state:"changed"};
    if (!item?.isConnected || target !== row() || !pattern.test(label(item))) return null;
    if (action === "category" && item.getAttribute("aria-checked") === String(args.on)) return {state:"changed"};
    const dialogs = () => chrome(document,'[role=dialog],[role=alertdialog]');
    const existing = new Set(dialogs());
    item.click();
    if (action === "phishing" || action === "spam") {
        const reason = action === "phishing" ? /phishing|nätfiske/i : /report junk|report spam|rapportera skräppost/i;
        const dialog = await until(() => dialogs().find(el => !existing.has(el) && reason.test(el.innerText)), 8);
        if (dialog && target === row()) button(dialog,report)?.click();
    }
    // Never retry a toggle. A late operation can still finish on the server.
    return await until(done) ? {state:"changed"} : null;
}
