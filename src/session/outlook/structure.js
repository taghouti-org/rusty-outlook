extras => {
    // Structure only: every word that isn't plain Outlook interface vocabulary is masked.
    const known = new Set(("show hide message messages history expand collapse expanded collapsed conversation more previous earlier trimmed content "
        + "items to cc bcc from sent subject unread read mark as reply all forward actions options reading pane body header list mail folder folders "
        + "inbox archive drafts deleted junk email external sender caution has attachments attachment attachments flag flagged pin unpin delete "
        + "favorites selected item of the this and in tree navigation button menu open close summarize summary by copilot loading today yesterday "
        + "afficher masquer historique des les messages développer réduire plus précédents objet envoyé non lu lus répondre tous transférer "
        + "boîte de réception brouillons éléments envoyés supprimés courrier indésirable others other image picture photo profile card for").split(" "));
    const mask = s => s.replace(/\s+/g, " ").trim().slice(0, 160)
        .replace(/[\p{L}\p{M}]+/gu, w => known.has(w.toLowerCase()) ? w : w[0] === w[0].toUpperCase() ? "Xx" : "x")
        .replace(/\d/g, "9").replace(/[\uE000-\uF8FF]/g, c => "{" + c.codePointAt(0).toString(16) + "}");
    const keep = ["role","data-app-section","aria-expanded","aria-level","aria-selected","aria-hidden","aria-busy","data-icon-name","type","hidden","data-is-read","tabindex"];
    const bodySelector = '[id^="UniqueMessageBody"],[data-app-section="MessageBody"],.allowTextSelection[role="document"]';
    const describe = (el, depth, budget, lines) => {
        if (lines.length >= budget || el.matches?.("script,style")) return;
        const names = [...el.attributes].map(a => a.name).filter(n => !["class","style","src","href"].includes(n));
        const parts = [el.tagName.toLowerCase()];
        if (el.id) parts.push("#" + el.id.replace(/\d/g, "9").replace(/[A-Za-z0-9+/=_-]{24,}/g, "LONG"));
        for (const n of names) {
            if (n === "id") continue;
            const v = el.getAttribute(n);
            parts.push(keep.includes(n) ? `${n}=${v}` : /^(aria-label|title|alt|placeholder)$/.test(n) ? `${n}="${mask(v)}"` : n);
        }
        const own = [...el.childNodes].filter(n => n.nodeType === 3).map(n => n.data).join(" ").trim();
        if (!el.getClientRects().length) parts.push("[not shown]");
        if (own) parts.push(`text="${mask(own).slice(0, 60)}"`);
        const plain = parts.length === 1 && el.children.length === 1;
        if (!plain) lines.push(" ".repeat(depth) + parts.join(" "));
        // The words of a message don't matter here, only where it starts.
        const children = el.matches(bodySelector) ? [...el.children].slice(0, 6) : el.children;
        for (const child of children) describe(child, plain ? depth : depth + 1, budget, lines);
    };
    const outline = (el, budget) => { const lines = []; if (el) describe(el, 0, budget, lines); return lines.join("\n"); };
    const rows = [...document.querySelectorAll("[data-convid]")].filter(r => !r.parentElement.closest("[data-convid]"));
    const pane = document.querySelector('[data-app-section="MailReadCompose"],[data-app-section="ReadingPane"],#ReadingPaneContainerId');
    const bodies = [...document.querySelectorAll(bodySelector)];
    const chrome = (root, selector) => [...(root?.querySelectorAll(selector) || [])].filter(el => el.getClientRects().length && !el.closest(bodySelector));
    const textLines = el => el.innerText.split(/\n+/).map(s => s.replace(/[\p{Co}\u200B-\u200F\uFEFF]/gu, "").trim()).filter(Boolean);
    const found = extras(pane, bodies.filter(b => b.getClientRects().length), {chrome, textLines, bodySelector});
    return [
        "ROWS " + rows.length, ...rows.slice(0, 5).map(r => outline(r, 60) + "\nLINES " + JSON.stringify(r.innerText.split(/\n+/).map(mask))),
        "FOLDERS", [...document.querySelectorAll("[role=treeitem]")].slice(0, 14).map(e => outline(e, 14)).join("\n--\n"),
        "BODIES " + bodies.length, bodies.map(b => `${b.id.replace(/\d/g,"9")} shown=${!!b.getClientRects().length} chars=${b.innerText.length}`).join("\n"),
        "FILES " + found.cards().length, "QUOTES " + found.quotes().length,
        "PANE", outline(pane, 600)
    ].join("\n");
}
