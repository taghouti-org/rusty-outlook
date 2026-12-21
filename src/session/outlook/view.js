(workOrigin, area, original, copy) => {
    const outlook = [workOrigin, "https://outlook.office365.com",
        "https://outlook.cloud.microsoft", "https://outlook.live.com"].includes(location.origin);
    const tasks = area === "tasks" && (/^https:\/\/(to-do\.office\.com|to-do\.live\.com|to-do\.cloud\.microsoft)$/i.test(location.origin)
        || (outlook && /^\/(tasks|to-do|todo)(\/|$)/i.test(location.pathname)));
    if (!tasks && (!outlook || location.pathname.split("/")[1]?.toLowerCase() !== area)) return null;
    if (!document.body || document.readyState === "loading"
        || document.querySelector('input[type=password],input[autocomplete=one-time-code],input[autocomplete=current-password],input[autocomplete=new-password]')) return null;
    if (copy) {
        const input = document.activeElement;
        if (input?.matches("iframe")) return null;
        return (input?.matches('input,textarea') && input.selectionStart != null
            ? input.value.slice(input.selectionStart,input.selectionEnd) : String(getSelection())).slice(0,100000);
    }
    let x = 0, y = 0, width = innerWidth, height = innerHeight;
    if (original) {
        const pane = document.querySelector('[data-app-section="MailReadCompose"], [data-app-section="ReadingPane"], #ReadingPaneContainerId');
        const selected = document.querySelector('[data-app-section=MessageList], [role=listbox]:has([data-convid], [data-itemid])')?.rustyOutlookOpened;
        if (!pane || selected?.id !== original || !selected.body.isConnected || !pane.contains(selected.body)) return null;
        const rect = pane.getBoundingClientRect();
        x = Math.max(0, Math.ceil(rect.left));
        y = Math.max(0, Math.ceil(rect.top));
        width = Math.min(innerWidth, Math.floor(rect.right)) - x;
        height = Math.min(innerHeight, Math.floor(rect.bottom)) - y;
        if (width <= 0 || height <= 0) return null;
    }
    return {document:performance.timeOrigin, x, y, width, height};
}
