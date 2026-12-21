async ({action, id, args, list, pane, row, chrome, visible, button, label, bodySelector, wait, until, account}) => {
    const bodyField = () => chrome(document, '[contenteditable=true]')
        .find(el => /^(message body|message content|meddelandetext|meddelandets brödtext|meddelande|brödtext)\b/i.test(label(el))
            || el.matches('[aria-multiline=true]:not([aria-label])'));
    const subjectIn = root => chrome(root,'input').find(el => /subject|ämne/i.test(label(el)+" "+el.placeholder));
    const sender = () => {
        const from = chrome(document, 'button[id^="MSG_"][id$="_FROM"]')
            .find(el => /^(from|från):\s*\S+@/i.test(label(el)));
        return from ? label(from).replace(/^[^:]+:\s*/, "").trim() : "";
    };
    // Only read the picker linked to this field, never an address from the message body.
    const exactOption = (input, email) => {
        const box = document.getElementById(input.getAttribute("aria-controls"));
        if (!box?.matches('[role=listbox]') || !visible(box) || box.closest(bodySelector + ',[contenteditable=true]')) return;
        const matches = chrome(box, '[role=option]').filter(el => {
            if (el.matches(':disabled,[aria-disabled=true]')) return false;
            const text = (el.ariaLabel || el.innerText).trim();
            const addresses = new Set((text + "\n" + el.innerText).toLowerCase()
                .match(/[^\s,;()<>"'[\]\u200b]+@[^\s,;()<>"'[\]\u200b]+/g) || []);
            return addresses.size === 1 && addresses.has(email);
        });
        if (matches.length === 1) return matches[0];
    };
    const signature = body => {
        const quote = body.querySelector('blockquote,[id*="divRplyFwdMsg" i]');
        return [...body.querySelectorAll('[id="Signature" i],[data-signature],[data-smartmail="signature"]')]
            .find(el => visible(el) && (!quote || (el.compareDocumentPosition(quote) & Node.DOCUMENT_POSITION_FOLLOWING)));
    };
    // Only the explicit second click in Rusty Outlook may submit this exact draft.
    const pending = document.rustyOutlookPending;
    delete document.rustyOutlookPending;
    if (action === "send") {
        if (!pending || pending.snapshot() !== pending.before) return {state:"changed"};
        pending.send.click();
        const closed = await until(() => !visible(pending.body), 70);
        if (!closed) return null;
        await wait(400);
        const error = chrome(document, '[role=alert],[role=alertdialog]').some(el =>
            /couldn.t send|not sent|failed|kunde inte skicka|misslyckades/i.test(el.innerText));
        return error ? null : {state:"sent"};
    }

    const {kind, text, subject, files, rich, mode} = args;
    const incoming = document.rustyOutlookUploads;
    delete document.rustyOutlookUploads;
    if (!files.every((f,i)=>incoming?.[i]?.length === f.size)) return null;
    if (bodyField()) return {state:"existing"};
    const start = {
        new: /^(new mail|new message|new email|ny e-post|nytt e-postmeddelande|nytt meddelande|nytt)(?:$| \()/i,
        reply: /^(reply|svara)(?:$| \()/i,
        replyAll: /^(reply all|svara alla)(?:$| \()/i,
        forward: /^(forward|vidarebefordra)(?:$| \()/i
    }[kind];
    if (id && (!row() || list.rustyOutlookOpened?.id !== id
        || !list.rustyOutlookOpened.body.isConnected || row().matches('[aria-selected=false]'))) return null;
    const command = id ? button(pane(),start) || (row().matches('[aria-selected=true]') && button(document,start))
        : button(document,start);
    if (!command) return {state:"command"};
    command.click();
    const body = await until(bodyField,50);
    if (!body) return {state:"editor"};
    const sendPattern = /^(send|skicka)(?:$| \()/i;
    // Send can stay disabled until Outlook resolves the first address.
    const root = await until(() => {
        for (let el=body.parentElement; el && el!==document.body; el=el.parentElement) {
            if (chrome(el,'button,[role=button]').some(b => sendPattern.test(label(b)))
                && (kind!=="new" || subjectIn(el))) return el;
        }
    }, 20);
    if (!root) return {state:"editor"};
    const subjectField = subjectIn(root);
    if (kind === "new") {
        if (!subjectField || subjectField.value) return {state:"existing"};
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(subjectField,subject);
        subjectField.dispatchEvent(new Event("input",{bubbles:true}));
    }

    const names = {to:/^(to|till|mottagare)(?:$|[: ,])/i, cc:/^(cc|kopia)(?:$|[: ,])/i, bcc:/^(bcc|hemlig kopia)(?:$|[: ,])/i};
    const well = el => el?.closest('[data-app-section=RecipientWell], [role=group]:is([aria-label],[aria-labelledby])') || el?.parentElement;
    const linked = el => el?.getAttribute("aria-labelledby")?.split(/\s+/)
        .map(id => document.getElementById(id)?.innerText).join(" ");
    const field = name => chrome(root,'[contenteditable=true],input').find(el => {
        if (el === body || el === subjectField || el.matches('[type=file],[type=checkbox],[type=search]')) return false;
        const group = well(el);
        const title = [el.ariaLabel, linked(el), el.placeholder, el.title, group?.ariaLabel, linked(group)].find(value =>
            value && Object.values(names).some(re => re.test(value.trim())));
        return title && names[name].test(title.trim());
    });
    const split = value => value.split(/[,;]/).map(s => s.trim().toLowerCase()).filter(Boolean);
    const reply = kind === "reply" || kind === "replyAll";
    if (!field("to")) {
        button(root,/^(show recipients|expand recipients|visa mottagare|expandera mottagare)/i)?.click();
        await wait();
    }
    const recipients = () => {
        const result = {};
        for (const name of Object.keys(names)) {
            const input = field(name);
            const group = well(input);
            const chips = [...(group?.querySelectorAll('[data-email],[data-email-address],[data-address],[role=listitem],[contenteditable=false],[title*="@"],[aria-label*="@"]') || [])]
                .filter(el => visible(el) && !el.closest(bodySelector + ', [role=listbox],[role=option],[role=menu]') &&
                    !body.contains(el) && !el.contains(body) && el !== input);
            const emails = new Set(input?.matches("input[type=email]") ? split(input.value) : []);
            const resolved = chips.filter(el => {
                const text = [el.getAttribute("data-email"), el.getAttribute("data-address"),
                    el.getAttribute("data-email-address"), el.title, label(el), el.innerText].join(" ");
                const found = text.match(/[^\s,;()<>"'[\]]+@[^\s,;()<>"'[\]]+/g) || [];
                for (const address of found) emails.add(address.toLowerCase());
                return found.length;
            });
            // A second, unresolved recipient must not disappear from the review.
            const unknown = chips.some(el => el.matches('[role=listitem],[contenteditable=false]') &&
                !resolved.some(other => el.contains(other) || other.contains(el)));
            const typing = input && !input.matches("input[type=email]") &&
                (input.value?.trim() || [...input.childNodes].some(n =>
                    n.nodeType === Node.TEXT_NODE && n.data.replace(/[\s\u200b]/g, "")));
            result[name] = unknown || typing ? null : [...emails];
        }
        return result;
    };
    let unresolved = false;
    if (!reply) {
        addresses:
        for (const name of Object.keys(names)) {
            const addresses = split(args[name]);
            if (!addresses.length) continue;
            if (!field(name)) button(root,names[name])?.click();
            let input = await until(() => field(name),15);
            if (!input) { unresolved = true; break; }
            input.focus();
            if (input.matches('input[type=email]')) {
                document.execCommand("insertText",false,addresses.join(","));
            } else {
                for (const email of addresses) {
                    if (!document.execCommand("insertText",false,email)) { unresolved = true; break addresses; }
                    input.dispatchEvent(new KeyboardEvent("keydown",{key:";",code:"Semicolon",keyCode:186,which:186,bubbles:true,cancelable:true}));
                    const resolved = () => recipients()[name]?.includes(email);
                    const match = await until(() => resolved() || exactOption(input, email), 25);
                    if (match && match !== true) match.click();
                    input.blur();
                    if (!resolved() && !await until(resolved, 12)) { unresolved = true; break addresses; }
                    input = field(name);
                    if (!input) { unresolved = true; break addresses; }
                    input.focus();
                }
            }
        }
    }

    if (args.omitSignature) {
        const block = await until(() => signature(body), 10);
        if (block) {
            block.remove();
            body.dispatchEvent(new InputEvent("input",{bubbles:true,inputType:"deleteContentBackward"}));
        }
    }
    body.focus();
    window.getSelection().collapse(body,0);
    if (rich.length) {
        const container = document.createElement("div");
        for (const [value,bits] of rich) {
            let node = document.createTextNode(value);
            for (const [flag,tag] of [[1,"strong"],[2,"em"],[4,"u"]]) {
                if (bits & flag) {
                    const wrapper=document.createElement(tag);
                    wrapper.append(node);
                    node=wrapper;
                }
            }
            container.append(node);
        }
        // Only locally chosen formatting is markup. The entire message is text nodes.
        const html=container.innerHTML.replace(/\r?\n/g,"<br>")+"<br><br>";
        if (!document.execCommand("insertHTML",false,html)) return {state:"editor"};
    } else if (text && !document.execCommand("insertText",false,text+"\n\n")) return {state:"editor"};
    if (files.length) {
        const transfer = new DataTransfer();
        for (const [i,file] of files.entries()) transfer.items.add(new File(incoming[i].parts, file.name));
        const picker = [...root.querySelectorAll('input[type=file]')].find(el =>
            !el.closest(bodySelector + ', [contenteditable=true]') && !el.accept.startsWith("image/"));
        if (picker) {
            picker.files = transfer.files;
            picker.dispatchEvent(new Event("change",{bubbles:true}));
        } else {
            for (const type of ["dragenter","dragover","drop"])
                body.dispatchEvent(new DragEvent(type,{bubbles:true,cancelable:true,dataTransfer:transfer}));
        }
    }
    const attachment = '[data-attachment-id],[data-attachmentid],[data-app-section*="attachment" i]';
    const uploaded = () => chrome(root, attachment + ',[role=listitem],[title],[aria-label]')
        .filter(el => !el.contains(body) && !body.contains(el) && !el.matches('[role=progressbar],input,[contenteditable=true]'))
        .flatMap(el => {
            const text = [el.dataset.attachmentId, el.dataset.attachmentid, el.title, label(el), el.innerText].join(" ");
            return el.matches(attachment) || files.some(f => text.includes(f.name)) ? [text] : [];
        }).join("\n");
    let receipt=false;
    if (args.receipt) {
        const receiptOption=()=>chrome(document,'input[type=checkbox],[role=checkbox],[role=menuitemcheckbox],[aria-pressed]')
            .find(el=>!body.contains(el) && /^(request (?:a )?read receipt|begär läskvitto|begär ett läskvitto)$/i.test(label(el)));
        const checked = el => el && (el.checked || el.matches('[aria-checked=true],[aria-pressed=true]'));
        if (!receiptOption()) {
            const options=chrome(document,'[role=tab],button,[role=button]').find(el=>/^(options|alternativ)$/i.test(label(el)) && !body.contains(el));
            options?.click();
            await wait(180);
        }
        const control=receiptOption();
        if (control && !checked(control)) control.click();
        if (control) receipt=!!(await until(()=>checked(receiptOption()),10));
    }
    // Chromium inserts paragraph breaks for plain text and line breaks for HTML.
    const normalized = value => value.replaceAll("\u00a0"," ").replace(/(?:\r?\n)+/g,"\n").trim();
    const ready = () => {
        if (!visible(body) || !normalized(body.innerText).startsWith(normalized(text)) ||
            (kind === "new" && (!subjectField.isConnected || subjectField.value !== subject)) ||
            chrome(root,'[role=progressbar],[aria-invalid=true]').length) return false;
        if (args.omitSignature && (signature(body) || (kind==="new" && normalized(body.innerText)!==normalized(text)))) return false;
        const actual = recipients();
        if (Object.values(actual).includes(null)) return false;
        if (mode!=="draft" && !Object.values(actual).flat().length) return false;
        if (!reply && !Object.keys(names).every(k => actual[k].sort().join() === split(args[k]).sort().join())) return false;
        if (reply && (!actual.to.length || actual.bcc.length)) return false;
        return files.every(f => uploaded().includes(f.name)) && (mode==="draft" || button(root,sendPattern));
    };
    if (unresolved) return {state:"recipients"};
    const send = await until(ready, files.length ? 300 : 35);
    if (!send || !await until(() => visible(body), 3)) return {state:"check"};
    await wait(450);
    if (!ready()) return {state:"check"};
    if (mode==="draft") return {state:"draft"};
    if (args.receipt && !receipt) return {state:"receipt"};
    if (mode==="schedule") {
        const schedule = /^(schedule send|send later|schedule delivery|schemalägg sändning|skicka senare|schemalägg utskick)$/i;
        const dropdown=button(root,/^(send options|more send options|more options for send|alternativ för skicka|sändningsalternativ|fler sändningsalternativ)$/i);
        let item=button(root,schedule);
        if (!item && dropdown) {
            const existing = new Set(chrome(document,'[role=menu]'));
            dropdown.click();
            item=await until(()=>chrome(document,'[role=menu]').filter(el=>!existing.has(el))
                .map(el=>button(el,schedule)).find(Boolean),15);
        }
        if (!item || item===send || body.contains(item)) return {state:"menu"};
        item.click();
        return {state:"schedule"};
    }
    const snapshot = () => ready() === send && JSON.stringify([account(),sender(),recipients(),subjectField?.value,
        body.innerHTML,uploaded()]);
    const before = snapshot();
    if (!before) return {state:"check"};
    const actual = recipients();
    const review = Object.keys(names).filter(k => actual[k].length)
        .map(k => ({to:"To",cc:"Cc",bcc:"Bcc"})[k]+"   "+actual[k].join(", "));
    review.push("Subject   "+(subjectField?.value || subject || "(No subject)"));
    if (files.length) review.push("Files   "+files.map(f => f.name).join(", "));
    if (receipt) review.push("Read receipt requested");
    if (kind === "forward") review.push("Includes the original conversation and its attachments.");
    review.push("", kind === "new" ? body.innerText.trimEnd() : text);
    if (kind !== "new" && signature(body)) review.push("", signature(body).innerText.trim());
    document.rustyOutlookPending = {snapshot, before, send, body};
    return {review:review.join("\n")};
}
