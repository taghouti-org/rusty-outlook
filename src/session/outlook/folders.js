async ({action, id, args, folderRoot, folders, activeTab, tabs, button, chrome, visible, label, until, wait}) => {
    if (action === "sort") {
        const name = {date:/^(date|datum)$/i, size:/^(size|storlek)$/i, sender:/^(from|från)$/i}[args];
        const control = /^(sort|sort by|sortera|sortera efter)(?:$|[ :])/i;
        const open = button(document, control) || button(document, /^(filter|filtrera)(?:$|[ :])/i);
        if (!open || !name || open.closest('[data-app-section=MailReadCompose],[data-convid],[data-itemid]')) return null;
        const existing = new Set(chrome(document,'[role=menu], [role=listbox]'));
        const find = pattern => chrome(document,'[role=menu], [role=listbox]').filter(el => !existing.has(el))
            .map(el => button(el,pattern)).find(Boolean);
        open.click();
        const option = await until(() => find(name) || find(control));
        if (!option) return null;
        if (!name.test(label(option))) option.click();
        const sort = await until(() => find(name));
        if (!sort) return null;
        sort.click();
        if (!await until(() => !visible(sort) || sort.matches('[aria-checked=true]'))) return null;
        await wait(300);
        return {state:"sorted"};
    }
    if (action === "tab") {
        if (activeTab() === args) return {state:"selected"};
        const item = tabs().find(t => t.tab === args);
        if (!item) return null;
        item.el.click();
        if (!await until(() => activeTab() === args)) return null;
        await wait(250);
        return {state:"selected"};
    }
    const root = folderRoot();
    if (!root || !id.trim() || id.length > 255) return null;
    const find = () => folders().filter(f => f.folder.custom === id);
    if (action === "folder") {
        const found = find();
        if (found.length !== 1) return null;
        const selected = () => find().some(f => f.el.matches('[aria-selected=true], [aria-current=page], [data-is-selected=true]'));
        if (selected()) return {state:"selected"};
        const before = location.href;
        found[0].el.click();
        if (!await until(() => selected() || location.href !== before)) return null;
        await wait(300);
        return {state:"selected"};
    }
    if (find().length) return null;
    const add = button(root,/^(create new folder|new folder|create folder|ny mapp|skapa ny mapp|skapa mapp)$/i);
    if (!add) return null;
    const previous = new Set(chrome(root,'input'));
    add.click();
    const input = await until(() => chrome(root,'input').find(el => !previous.has(el)));
    if (!input) return null;
    input.focus();
    if (!document.execCommand("insertText",false,id) || input.value !== id) return null;
    input.dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",code:"Enter",keyCode:13,bubbles:true,cancelable:true}));
    return await until(() => find().length) ? {state:"created"} : null;
}
