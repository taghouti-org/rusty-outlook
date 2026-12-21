({chrome, label, render, account}) => {
    // Opening a blank web composer just for a preview can create a real mailbox draft.
    if (!location.pathname.endsWith("/options/accounts-category/signatures-subcategory") || !account()) return null;
    const namedBy = el => (el.getAttribute("aria-labelledby") || "").split(/\s+/)
        .map(id => document.getElementById(id)?.innerText).join(" ").trim();
    // Let the mailbox process other commands while Outlook opens the signature editor.
    const editing = document.rustyOutlookSignature;
    if (editing) {
        const editor = chrome(document, '[role=dialog] [contenteditable=true][role=textbox]')
            .find(el => /^(signature|signatur)$/i.test(el.ariaLabel));
        if (!editor || !chrome(editor.closest('[role=dialog]'),"input").some(input => input.value === editing)) return null;
        const images = [...editor.querySelectorAll("img")];
        const text = editor.innerText.trim().slice(0,16000);
        if ((!text && !images.length) || images.some(img => !img.complete || !img.naturalWidth)) return null;
        return {account:account(), content:render([editor]), text};
    }
    const defaults = chrome(document, '[role=dialog] button[role=combobox]').find(el =>
        /^(default (?:signature )?for new messages|standard för nya meddelanden)$/i.test(namedBy(el)));
    if (!defaults) return null;
    const firstLine = el => el.innerText.trim().split(/[\n\t]/, 1)[0].trim();
    const name = firstLine(defaults);
    const dialog = defaults.closest('[role=dialog]');
    const rows = chrome(dialog, '[role=grid] tr,[role=grid] [role=row]').filter(el => firstLine(el) === name);
    if (!rows.length && /^(none|no signature|ingen|ingen signatur)$/i.test(name)) {
        // The default can briefly read "None" while the signature list loads.
        if (dialog.querySelector('[aria-busy=true],[role=progressbar]')) return null;
        const since = defaults.rustyEmptySince ??= performance.now();
        if (performance.now() - since < 1000) return null;
        return {account:account(), content:[], text:""};
    }
    if (!name || rows.length !== 1) return null;
    const edit = chrome(rows[0], "button").find(el => /^(edit signature|redigera signatur)$/i.test(label(el)));
    if (!edit) return null;
    document.rustyOutlookSignature = name;
    edit.click();
    return null;
}
