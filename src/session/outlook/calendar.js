(_, direction, workOrigin) => {
    if (location.href === "about:blank") return null;
    if (![workOrigin, "https://outlook.office365.com", "https://outlook.cloud.microsoft",
        "https://outlook.live.com"].includes(location.origin)) return {state: "login"};
    if (!/^\/calendar(?:\/|$)/i.test(location.pathname)) return {state: "redirect"};
    if (!document.body) return null;

    const visible = el => el.getClientRects().length > 0 && !el.closest('[aria-hidden=true]')
        && getComputedStyle(el).visibility !== "hidden";
    const label = el => (el.getAttribute("aria-label") || el.title || "").replace(/\s+/g, " ").trim();
    const arrow = forward => [...document.querySelectorAll('button, [role=button]')].find(el => (forward
        ? /^(?:(?:go to )?(?:the )?next week|(?:gå till )?nästa vecka)\b/i
        : /^(?:(?:go to )?(?:the )?previous week|(?:gå till )?föregående vecka)\b/i).test(label(el)) && visible(el));
    // The calendar and the app shell can be separate main regions. Only a
    // visible loader in the calendar itself should delay an empty result.
    const grid = [...document.querySelectorAll('[data-app-section="CalendarGrid"], [data-app-section="CalendarView"], [role=grid]')].find(visible);
    if (grid && (grid.getAttribute("aria-busy") === "true"
        || [...grid.querySelectorAll('[role=grid][aria-busy=true], [role=progressbar]')].some(visible))) return {state:"busy"};
    const cards = new Set();
    const rangePattern = /\b(all[- ]day(?: event)?|hela dagen|heldag|\d\d?(?:[:.]\d\d\s*(?:am|pm)?|\s*[ap]m)\s*(?:to|till|[-–—])\s*\d\d?(?:[:.]\d\d)?\s*(?:am|pm)?)\b/i;
    for (const el of document.querySelectorAll('[aria-label], [title]')) {
        const text = label(el);
        if (text.includes(",") && rangePattern.test(text) && visible(el))
            cards.add(text);
    }
    if (!cards.size && !grid && !arrow(true)) return {state: "layout"};
    if (Number(direction)) {
        const button = arrow(Number(direction) > 0);
        if (!button || button.matches(':disabled, [aria-disabled=true]')) return {state: "navigation"};
        button.click();
        return {state: "moved"};
    }

    const months = ["jan","feb","mar","apr","may","jun","jul","aug","sep","oct","nov","dec"];
    const dateOf = text => {
        const iso = text.match(/\b(\d{4})-(\d\d)-(\d\d)\b/);
        if (iso) return [Number(iso[1]), Number(iso[2])-1, Number(iso[3])];
        const match = text.match(/\b(?:(\d{1,2})\s+([a-z]+)\.?|([a-z]+)\.?\s+(\d{1,2})),?\s+(\d{4})\b/i);
        if (!match) return null;
        const month = (match[2] || match[3]).toLowerCase().slice(0,3).replace("maj","may").replace("okt","oct");
        const index = months.indexOf(month);
        return index < 0 ? null : [Number(match[5]), index, Number(match[1] || match[4])];
    };
    const clock = value => {
        const match = value.match(/^(\d\d?)(?:[:.](\d\d))?\s*([ap]m)?$/i);
        if (!match) return null;
        let h = Number(match[1]);
        const m = Number(match[2] || 0);
        if (match[3] && (h < 1 || h > 12)) return null;
        if (match[3]) h = h % 12 + (/pm/i.test(match[3]) ? 12 : 0);
        return h < 24 && m < 60 ? [h,m] : null;
    };
    const events = [];
    let unreadable = 0;
    for (const text of cards) {
        const match = text.match(rangePattern);
        const range = match[1].trim();
        const prefix = text.slice(0,match.index).replace(/[, ]*(?:from|från)?[, ]*$/i,"");
        const suffix = text.slice(match.index+range.length).replace(/^[, ]+/,"");
        const date = dateOf(suffix) || dateOf(prefix);
        const title = dateOf(prefix) ? prefix.split(",")[0] : prefix || suffix.split(",")[0];
        const rest = dateOf(prefix) ? prefix.slice(title.length+1) + ", " + suffix : suffix;
        if (!date) { unreadable++; continue; }
        const all_day = !/^\d/.test(range);
        const times = range.split(/\s*(?:to|till|[-–—])\s*/i);
        const from = all_day ? [0,0] : clock(times[0]);
        const to = all_day ? [0,0] : clock(times[1]);
        if (!from || !to) { unreadable++; continue; }
        const start = new Date(...date, ...from);
        const secondDate = dateOf(rest.replace(/.*?\b\d{4}(?:-\d\d-\d\d)?\b/,""));
        const end = new Date(...(secondDate || date), ...to);
        if (secondDate && all_day) end.setDate(end.getDate()+1);
        if (end <= start) end.setDate(end.getDate() + 1);
        const location = rest.split(/\b\d{4}(?:-\d\d-\d\d)?,\s*/).slice(1).at(-1)?.split(",")[0] || "";
        events.push({id: text, title, start: start.toISOString(), end: end.toISOString(), all_day,
            location: /^(busy|free|ledig|upptagen)$/i.test(location) ? "" : location, notes: rest});
    }
    if (!events.length && unreadable) return {state: "unsupported"};
    return {state: "week", events};
}
