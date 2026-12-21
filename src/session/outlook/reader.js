async ({action, id, args, list, pane, row, chrome, visible, button, label, bodySelector, read, confirmedRead, wait, until, render}) => {
    const target = row();
    if (!target) return null;
    const bodies = () => {
        const root = pane();
        if (!root || chrome(root, '[aria-busy=true]').length) return [];
        return [...root.querySelectorAll(bodySelector)].filter(el => visible(el)
            && !el.parentElement.closest(bodySelector));
    };
    const attachments = () => {
        const selector = '[data-attachment-id],[data-attachmentid],[data-app-section=Attachment],'
            + '[data-app-section=Attachments] [role=listitem],[aria-label^="Attachments" i] [role=listitem],'
            + '[aria-label^="Bifogade filer" i] [role=listitem], [role=group][aria-label*="attachment" i],'
            + '[role=group][aria-label*="bifogad" i]';
        return chrome(pane(), selector).filter(el => !el.parentElement.closest(selector)).map(el => {
            const lines = el.innerText.split(/\n/).map(s => s.trim());
            const name = el.getAttribute("data-filename") || el.querySelector('[download]')?.download
                || lines.find(s => /\.\w{1,10}$/.test(s)) || lines[0];
            const size = el.innerText.match(/(\d+(?:[.,]\d+)?)\s*(B|KB|MB)\b/i);
            const bytes = size ? Math.round(Number(size[1].replace(",",".")) * ({B:1,KB:1000,MB:1000000})[size[2].toUpperCase()]) : 0;
            return {el, name, size:bytes};
        }).filter(f => f.name);
    };
    if (action === "download") {
        const original = list.rustyOutlookOpened;
        const file = original?.files[args];
        if (original?.id !== id || !file || !original.body.isConnected
            || !attachments().some(f => f.el === file.el && f.name === file.name)) return null;
        const save = /^(download|ladda ned|ladda ner|hämta)(?:$| \()/i;
        let item = button(file.el,save) || chrome(file.el, 'a[download]')[0];
        if (!item) {
            const menu = button(file.el, /more actions|attachment options|fler åtgärder|alternativ|more options/i)
                || chrome(file.el,'[aria-haspopup=menu]')[0];
            if (!menu) return null;
            const old = new Set(chrome(document,'[role=menu]'));
            menu.click();
            item = await until(() => chrome(document,'[role=menu]').filter(el => !old.has(el))
                .map(el => button(el,save)).find(Boolean));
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
    if (!selected) target.click();
    const loaded = await until(() => {
        const parts = bodies();
        const text = signature(parts);
        return (text || (parts.length && attachments().length)) &&
            (selected || text !== before || previous[0] !== parts[0]) && parts;
    }, 55);
    if (!loaded) return null;
    await wait(180);
    const collapsed = () => chrome(pane(), '[aria-expanded=false],button,[role=button]').filter(el =>
        /^(expand (?:this )?(?:message|conversation)|show (?:previous|more) messages|visa (?:tidigare|fler) meddelanden|expandera (?:meddelande|konversation))\b/i.test(label(el))
        || el.matches('[aria-expanded=false][data-app-section=MessageHeader],[aria-expanded=false][data-app-section=ConversationItem]'));
    if (action === "expand") {
        for (const control of collapsed().slice(0, 40)) {
            if (control.isConnected && !control.matches('[aria-expanded=true]') && row() === target) control.click();
        }
        await until(() => bodies().length > loaded.length, 20);
        await wait(180);
    }
    const parts = bodies();
    if (!parts.length || !row() || (row().matches('[aria-selected=false]') && !selected)) return null;
    const files = attachments();
    list.rustyOutlookOpened = {id, body:parts[0], files};
    const text = parts.map(el => el.innerText).join("\n\n").trim().slice(0, 500000);

    if (action==="inspect") return {state:"opened", text, expandable:collapsed().length>0,
        attachments:files.map(({name,size})=>({name,size}))};

    const invitation = !!button(pane(), /^(accept|tentative|decline|rsvp|acceptera|preliminär|avböj|osa)\b/i);
    return {state:"opened", text, invitation, expandable:collapsed().length > 0, content:render(parts), read:read(row()),
        attachments:files.map(({name,size},index) => ({id:String(index), name,size}))};
}
