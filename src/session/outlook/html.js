async (parts, header) => {
    // Copy the message as Outlook already shows it. Anything active or not on screen stays behind.
    const drop = "script,iframe,frame,object,embed,link,meta,base,template,noscript,button,input,select,textarea,video,audio,[role=button]";
    const escape = s => s.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
    let budget = 8000000;
    const picture = img => {
        if (!img.complete || !img.naturalWidth) return "";
        try {
            const canvas = document.createElement("canvas");
            const scale = Math.min(1, 1600/img.naturalWidth, 1600/img.naturalHeight);
            canvas.width = Math.max(1, Math.round(img.naturalWidth*scale));
            canvas.height = Math.max(1, Math.round(img.naturalHeight*scale));
            canvas.getContext("2d").drawImage(img, 0, 0, canvas.width, canvas.height);
            const data = canvas.toDataURL("image/png");
            budget -= data.length;
            return budget > 0 ? data : "";
        } catch {
            // Outlook has already loaded this remote image under its own privacy settings.
            return /^https:\/\//i.test(img.currentSrc) ? img.currentSrc : "";
        }
    };
    const sections = parts.map(part => {
        const copy = part.cloneNode(true);
        const live = [...part.querySelectorAll("*")];
        const copies = [...copy.querySelectorAll("*")];
        live.forEach((el, i) => {
            const out = copies[i];
            if (el.matches(drop) || (!el.matches("style") && getComputedStyle(el).display === "none")) return out.remove();
            for (const {name} of [...out.attributes])
                if (/^on|^(srcset|loading|contenteditable|autofocus)$/i.test(name)) out.removeAttribute(name);
            if (el.matches("img")) {
                const {width, height} = el.getBoundingClientRect();
                const source = picture(el);
                if (source) out.src = source; else out.removeAttribute("src");
                if (width && height) { out.style.width = width + "px"; out.style.aspectRatio = `${width}/${height}`; }
            }
        });
        for (const {name} of [...copy.attributes]) if (/^on|^(hidden|contenteditable)$/i.test(name)) copy.removeAttribute(name);
        const {fontFamily, fontSize, lineHeight, color} = getComputedStyle(part);
        const style = escape(`font-family:${fontFamily};font-size:${fontSize};line-height:${lineHeight};color:${color}`);
        const title = parts.length > 1 ? header(part) : "";
        return `<section>${title ? `<h6>${escape(title)}</h6>` : ""}<div style="${style}">${copy.outerHTML}</div></section>`;
    });
    const page = `<!doctype html><html><head><meta charset="utf-8"><meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: https:; style-src 'unsafe-inline'">
<style>html,body{margin:0;background:#fff;color:#242424}body{padding:4px;font:15px sans-serif;overflow-wrap:break-word}
img{max-width:100%;height:auto!important}section+section{margin-top:18px;padding-top:14px;border-top:1px solid #d1d1d1}
h6{margin:0 0 10px;font:600 13px sans-serif;color:#616161}</style></head><body>${sections.join("")}</body></html>`;
    return page.length > 12000000 ? "" : page;
}
