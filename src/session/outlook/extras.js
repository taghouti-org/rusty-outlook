(pane, bodies, {chrome, textLines, bodySelector}) => {
    // Outlook gives these parts no stable name, so find them by what a reader would see.
    const outermost = list => list.filter(el => !list.some(other => other !== el && other.contains(el)));
    const start = s => s.replace(/[\p{Co}\u200B-\u200F\uFEFF]/gu, "").trimStart();
    const replyHeader = /^(?:from|de|från|von|da)\s*:[^]{1,1500}?\b(?:sent|date|envoyé|skickat|gesendet|inviato)\s*:/i;
    const wrote = /^(?:on|le|den|am|il)\s[^\n]{5,250}(?:wrote|a écrit|skrev|schrieb|ha scritto)\s*:/i;
    const quotes = () => {
        const first = bodies[0];
        if (!first) return [];
        return outermost(chrome(pane, "div,blockquote,section,article,table").filter(el =>
            first.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING
            && !el.closest('button,[role=button],[role=toolbar],[role=menu]')
            && !el.querySelector(bodySelector)
            && (replyHeader.test(start(el.innerText)) || wrote.test(start(el.innerText)))));
    };
    const size = /^(\d+(?:[.,]\d+)?)\s*(B|bytes|octets|KB|Ko|MB|Mo)$/i;
    const named = /^[^\n]{1,250}\.[a-z0-9]{1,10}$/i;
    const cards = () => {
        const card = el => {
            const lines = textLines(el);
            return lines.length <= 5 && lines.filter(s => size.test(s)).length === 1 && lines.filter(s => named.test(s)).length === 1;
        };
        const quoted = quotes();
        return outermost(chrome(pane, "div,li,button,[role]").filter(el => !el.querySelector(bodySelector)
            && !quoted.some(q => q.contains(el)) && card(el)));
    };
    return {quotes, cards};
}
