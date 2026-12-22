async ({action, id, args, list, pane, row, chrome, visible, button, label, bodySelector, read, confirmedRead, wait, until, render, textLines, html, extras}) => {
    // Say where opening stopped, so a layout report can explain it.
    const stopped = stage => action === "open" || action === "expand" ? {state:"stopped", stage} : null;
    const target = row();
    if (!target) return stopped("row");
    let patient = true;
    const bodies = () => {
        const root = pane();
        // Wait for a loading pane at first. Later only a loading message counts, not a summary or an add-in.
        if (!root || chrome(root, '[aria-busy=true]').some(el => patient || el.querySelector(bodySelector))) return [];
        return [...root.querySelectorAll(bodySelector)].filter(el => visible(el)
            && !el.parentElement.closest(bodySelector));
    };
    const extra = () => extras(pane(), bodies(), {chrome, textLines, bodySelector});
    const attachments = () => {
        const selector = '[data-attachment-id],[data-attachmentid],[data-app-section=Attachment],'
            + '[data-app-section=Attachments] [role=listitem],[aria-label^="Attachments" i] [role=listitem],'
            + '[aria-label^="Bifogade filer" i] [role=listitem], [role=group][aria-label*="attachment" i],'
            + '[role=group][aria-label*="bifogad" i]';
        const marked = chrome(pane(), selector).filter(el => !el.parentElement.closest(selector));
        const cards = extra().cards().filter(el => !marked.some(m => m.contains(el) || el.contains(m)));
        return [...marked, ...cards].map(el => {
            const lines = textLines(el);
            const name = el.getAttribute("data-filename") || el.querySelector('[download]')?.download
                || lines.find(s => /\.\w{1,10}$/.test(s)) || lines[0];
            const size = el.innerText.match(/(\d+(?:[.,]\d+)?)\s*(B|bytes|octets|KB|Ko|MB|Mo)\b/i);
            const unit = {k:1000, m:1000000}[size?.[2][0].toLowerCase()] || 1;
            const bytes = size ? Math.round(Number(size[1].replace(",",".")) * unit) : 0;
            return {el, name, size:bytes};
        }).filter(f => f.name);
    };
    if (action === "download") {
        const original = list.rustyOutlookOpened;
        const file = original?.files[args];
        if (original?.id !== id || !file || !original.body.isConnected
            || !attachments().some(f => f.el === file.el && f.name === file.name)) return null;
        const save = /^(download|ladda ned|ladda ner|hämta|télécharger)(?:$| \()/i;
        const saver = root => button(root, save) || chrome(root, 'a[download],a[role=menuitem]').find(el => save.test(label(el)));
        let item = saver(file.el) || chrome(file.el, 'a[download]')[0];
        if (!item) {
            const menu = button(file.el, /more actions|attachment options|fler åtgärder|alternativ|more options/i)
                || chrome(file.el,'[aria-haspopup=menu],[aria-haspopup=true],button[aria-expanded]')[0];
            if (!menu) return null;
            const old = new Set(chrome(document,'[role=menu]'));
            menu.click();
            item = await until(() => chrome(document,'[role=menu]').filter(el => !old.has(el))
                .map(saver).find(Boolean));
        }
        if (!item || !file.el.isConnected) return null;
        item.click();
        return {name:file.name};
    }

    const signature = parts => parts.map(el => el.innerText + (el.querySelector("img")?.src || "")).join("\n").trim();
    const previous = bodies();
    const before = signature(previous);
    const selected = target.matches('[aria-selected=true]') || (!target.hasAttribute("aria-selected")
        && list.rustyOutlookOpened?.id === id && list.rustyOutlookOpened.body.isConnected);
    if (action==="inspect" && !args.openUnread && !confirmedRead(target)) return {state:"unread"};
    const subject = textLines(target).filter(s => s.length > 3);
    const shown = () => pane()?.innerText ?? "";
    const shownBefore = shown();
    if (!selected) target.click();
    let tries = 0;
    const loaded = await until(() => {
        patient = ++tries < 25;
        const parts = bodies();
        const text = signature(parts);
        return (text || (parts.length && attachments().length)) &&
            (selected || text !== before || previous[0] !== parts[0]) && parts;
    }, 55);
    patient = false;
    if (!loaded) {
        // Invitations and some notices have no text. Their subject still shows that they are open.
        const lines = pane() ? chrome(pane(), "[role=heading],h1,h2,h3,div,span").filter(el => !el.childElementCount).flatMap(textLines) : [];
        const open = row() && !row().matches('[aria-selected=false]') && (selected || shown() !== shownBefore)
            && !signature(bodies()) && subject.slice(1).some(s => lines.includes(s));
        if (!open) return stopped("body");
    }
    await wait(180);
    // Attachments and the quoted exchange can follow the body. Wait until the pane stops growing.
    for (let still = 0, before = -1, i = 0; still < 5 && i < 25; i++) {
        const now = pane()?.innerText.length ?? 0;
        still = now === before ? still + 1 : 0;
        before = now;
        await wait();
    }
    // Outlook folds quoted replies behind a button that is only an ellipsis, sometimes inside the body.
    const history = el => {
        if (el.matches(':disabled,[aria-haspopup]:not([aria-haspopup=false]),a,a *,[aria-expanded=true]')) return false;
        const name = label(el), text = textLines(el).join("");
        return /\b(message history|trimmed content|quoted text|historique (?:des|du) messages?|meddelandehistorik)\b/i.test(name) && !/^(hide|masquer|dölj)\b/i.test(name)
            || (/^(?:\.{3}|…|[·•⋯]{1,3})$/.test(text) && !/\b(actions?|options?|åtgärder|alternativ)\b/i.test(name));
    };
    const folded = () => [...bodies(), ...extra().quotes()].flatMap(body => [...body.querySelectorAll('button,[role=button]')])
        .concat(chrome(pane(), 'button,[role=button]')).filter(el => visible(el) && history(el));
    const collapsed = () => chrome(pane(), '[aria-expanded=false],button,[role=button]').filter(el =>
        /^(expand (?:this )?(?:message|conversation)|show (?:previous|more) messages|visa (?:tidigare|fler) meddelanden|expandera (?:meddelande|konversation))\b/i.test(label(el))
        || el.matches('[aria-expanded=false][data-app-section=MessageHeader],[aria-expanded=false][data-app-section=ConversationItem]'));
    if (action !== "inspect") {
        // Opening an earlier message can reveal its own folded history.
        const opened = new Set();
        for (let round = 0; round < 4; round++) {
            const controls = [...new Set([...collapsed(), ...folded()])].filter(el => !opened.has(el)).slice(0, 40);
            if (!controls.length) break;
            const size = () => [...bodies(), ...extra().quotes()].reduce((sum, el) => sum + el.innerText.length + 1, 0);
            const shown = size();
            for (const control of controls) {
                opened.add(control);
                if (control.isConnected && !control.matches('[aria-expanded=true]') && row() === target) control.click();
            }
            await until(() => size() > shown, 15);
            await wait(180);
        }
    }
    // Opening earlier messages can replace the body for a moment.
    if (loaded) await until(() => bodies().length, 50);
    const quotes = extra().quotes();
    const parts = [...bodies(), ...quotes].sort((a, b) =>
        a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1);
    if (loaded && !parts.length) return stopped("lost");
    // New mail can push the row off the list. Only a different selection means another message is open.
    if ((action === "inspect" && !row()) || (row()?.matches('[aria-selected=false]') && !selected)) return stopped("selection");
    const files = attachments();
    list.rustyOutlookOpened = {id, body:parts[0] ?? pane(), files};
    const text = parts.map(el => el.innerText).join("\n\n").trim().slice(0, 500000);

    if (action==="inspect") return {state:"opened", text, expandable:collapsed().length>0,
        attachments:files.map(({name,size})=>({name,size}))};

    const invitation = !!button(pane(), /^(accept|tentative|decline|rsvp|acceptera|preliminär|avböj|osa)\b/i);
    const header = part => {
        if (quotes.includes(part)) return "";
        const item = part.closest('[data-app-section=ConversationItem],[data-app-section=MailReadComposeItem],article,[role=listitem]');
        const el = chrome(item, '[data-app-section=MessageHeader],[data-sender-email],header')[0];
        return el ? textLines(el).join(" · ").slice(0, 300) : "";
    };
    // The innermost line that starts with a recipient label, above the first message.
    const recipients = [/^(to|à|till)\s*:/i, /^(cc|kopia)\s*:/i].flatMap(pattern => {
        const lines = chrome(pane(), "div,span").filter(el => pattern.test(el.innerText.trim())
            && (!parts.length || el.compareDocumentPosition(parts[0]) & Node.DOCUMENT_POSITION_FOLLOWING && !el.contains(parts[0])));
        const line = lines.filter(el => !/^[^:]*:\s*$/.test(el.innerText)).at(-1);
        return line ? [textLines(line).join(" ").replace(/\s+/g, " ").slice(0, 2000)] : [];
    });
    return {state:"opened", text, recipients, html:parts.length ? await html(parts, header) : "", invitation, expandable:collapsed().length > 0, content:render(parts), read:row() ? read(row()) : null,
        attachments:files.map(({name,size},index) => ({id:String(index), name,size}))};
}
