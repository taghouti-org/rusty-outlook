(parts, visible, chrome, label) => {
    // Copy formatting and already rendered pixels only. Never fetch an image or pass HTML to the client.
    const content = [];
    let budget = 3000000, pixels = 3000000, chars = 0;
    const newline = () => {
        if (content.length && content.at(-1).text !== "\n") content.push({text:"\n"});
    };
    const visit = node => {
        if (content.length >= 4000 || chars >= 500000) return;
        if (node.nodeType === Node.TEXT_NODE) {
            const parent = node.parentElement;
            const style = getComputedStyle(parent);
            const value = (/^pre/.test(style.whiteSpace) ? node.data : node.data.replace(/\s+/g," ")).slice(0,500000-chars);
            if (!value.trim() && (!content.length || content.at(-1).text === "\n")) return;
            chars += value.length;
            const url = parent.closest("a")?.href;
            content.push({text:value, bold:Number(style.fontWeight)>=600, italic:style.fontStyle==="italic", underline:style.textDecorationLine.includes("underline"),
                heading:!!parent.closest("h1,h2,h3"), link:/^https?:\/\//i.test(url) ? url.slice(0,2048) : ""});
            return;
        }
        if (!(node instanceof HTMLElement) || node.matches("script,style,iframe,object,form,template,noscript") || !visible(node)) return;
        if (node.matches("br")) return newline();
        if (node.matches("img")) {
            const entry = {text:node.alt || "[Image]"};
            if (node.naturalWidth && budget > 0 && pixels > 0) {
                try {
                    const canvas = document.createElement("canvas");
                    const scale = Math.min(1, 1200/node.naturalWidth, 1200/node.naturalHeight,
                        Math.sqrt(pixels / (node.naturalWidth*node.naturalHeight)));
                    canvas.width = Math.max(1, Math.floor(node.naturalWidth*scale));
                    canvas.height = Math.max(1, Math.floor(node.naturalHeight*scale));
                    pixels -= canvas.width*canvas.height;
                    canvas.getContext("2d").drawImage(node,0,0,canvas.width,canvas.height);
                    const png = canvas.toDataURL("image/png").split(",")[1];
                    if (png.length <= budget) { entry.image = png; budget -= png.length; }
                } catch { /* Cross-origin images retain their alternative text. */ }
            }
            content.push(entry);
            return;
        }
        const block = /^(block|list-item|table|table-row|flex|grid)$/.test(getComputedStyle(node).display);
        if (block) newline();
        if (node.matches("li")) content.push({text:"• "});
        for (const child of node.childNodes) visit(child);
        if (node.matches("td,th")) content.push({text:"    "});
        if (block) newline();
    };
    for (const part of parts) {
        if (parts.length > 1) {
            const item = part.closest('[data-app-section=ConversationItem],[data-app-section=MailReadComposeItem],article,[role=listitem]');
            const header = chrome(item, '[data-app-section=MessageHeader],[data-sender-email],header')[0];
            const title = header && label(header);
            content.push({section:true, text:(title || part.innerText || "[Image]").replace(/\s+/g," ").trim().slice(0,120)});
        }
        visit(part);
    }
    const overflow = content.length >= 4000 || new TextEncoder().encode(JSON.stringify(content)).length > 5000000;
    return overflow ? [] : content;
}
