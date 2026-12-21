async ({row, pane, button, chrome, until}) => {
    const target = row();
    if (!target || (!target.matches('[data-convid],[data-itemid]') &&
        !target.querySelector('[data-convid],[data-itemid]'))) return null;
    const editing = () => chrome(document,'[contenteditable=true]')
        .some(el => /message body|message content|meddelandetext|meddelandets brödtext|brödtext/i.test(el.ariaLabel || ""));
    if (!target.matches('[aria-selected=true]') || !editing()) target.click();
    const edit = await until(() => editing() || button(pane(),/^(edit draft|continue editing|redigera utkast|fortsätt redigera)$/i));
    if (edit && edit !== true) edit.click();
    return editing() || await until(editing,10) ? {state:"editing"} : null;
}
