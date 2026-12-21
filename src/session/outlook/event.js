async (_, id, workOrigin, args) => {
    if (![workOrigin,"https://outlook.office365.com","https://outlook.cloud.microsoft","https://outlook.live.com"].includes(location.origin)
        || !/^\/calendar(?:\/|$)/i.test(location.pathname) || !document.body) return null;
    const wait = (ms=100) => new Promise(resolve=>setTimeout(resolve,ms));
    const label = el => (el.ariaLabel || el.title || el.placeholder || "").replace(/\s+/g," ").trim();
    const visible = el => el.getClientRects().length && !el.closest('[aria-hidden=true],[contenteditable=true] *')
        && getComputedStyle(el).visibility!=="hidden";
    const find = (root,selector) => [...root.querySelectorAll(selector)].filter(visible);
    const button = (root,re) => find(root,'button,[role=button],[role=menuitem],[role=option],[role=tab],[role=switch],[role=checkbox],input[type=checkbox]')
        .find(el=>!el.matches(':disabled,[aria-disabled=true]') && re.test(label(el) || el.innerText.trim()));
    if (id) {
        const grid=find(document,'[data-app-section=CalendarGrid],[data-app-section=CalendarView],[role=grid]');
        const matches=find(document,'[aria-label],[title]').filter(el=>label(el)===id
            && (!grid.length || grid.some(g=>g.contains(el))));
        const cards=matches.filter(el=>!matches.some(other=>other!==el && el.contains(other)));
        if (cards.length!==1) return null;
        const before=new Set(find(document,'button,[role=button]'));
        cards[0].click();
        if (args.edit || args.remove) {
            for(let attempt=0;attempt<14;attempt++) {
                await wait();
                const name=args.edit ? /^(edit|edit event|redigera|redigera händelse)(?:$| \()/i
                    : /^(delete|remove|cancel event|ta bort|avbryt händelse|ställ in händelse)(?:$| \()/i;
                const action=find(document,'button,[role=button]').find(el=>!before.has(el) && name.test(label(el)||el.innerText.trim()));
                if (!action) continue;
                // Delete can take effect immediately. Leave that click to the user.
                if (args.edit) action.click();
                else action.focus();
                break;
            }
        }
        return {state:"opened"};
    }
    if (!args.fill) return null;
    const title=find(document,'input').find(el=>/^(add a title|add title|title|subject|lägg till (?:en )?(?:rubrik|titel)|rubrik|titel|ämne)/i.test(label(el)));
    if (!title) return null;
    const root=title.closest('[role=dialog],form,[data-app-section=CalendarCompose]') || document;
    const inputs=find(root,'input,textarea,[contenteditable=true]');
    const field = re => inputs.find(el=>re.test(label(el)));
    const write = (target,value) => {
        if (!target || target.disabled || target.readOnly || !value) return;
        target.focus();
        if (target.isContentEditable) {
            document.execCommand("insertText",false,value);
        } else {
            const type=target.matches("textarea") ? HTMLTextAreaElement : HTMLInputElement;
            Object.getOwnPropertyDescriptor(type.prototype,"value").set.call(target,value);
            target.dispatchEvent(new Event("input",{bubbles:true}));
            target.dispatchEvent(new Event("change",{bubbles:true}));
        }
        target.blur();
    };
    if (args.editing) {
        const date=(re,value)=>{
            const target=field(re);
            if (!target) return;
            if (target.type!=="date" && !/^\d{4}-\d\d-\d\d$/.test(target.value)) {
                const [y,m,d]=value.split("-").map(Number);
                value=new Date(y,m-1,d).toLocaleDateString(document.documentElement.lang || undefined);
            }
            write(target,value);
        };
        date(/^(start date|startdatum)/i,args.day);
        date(/^(end date|slutdatum)/i,args.until);
        write(field(/^(start time|starttid)/i),args.start);
        write(field(/^(end time|sluttid)/i),args.end);
    } else {
        if (!title.value) write(title,args.title);
        write(field(/^(location|search for (?:a )?(?:room|location)|add (?:a )?location|plats|sök efter (?:ett )?(?:rum|plats)|lägg till (?:en )?plats)/i),args.location);
        write(field(/^(description|event body|message body|notes|add (?:a )?description|beskrivning|anteckningar|meddelandetext|lägg till (?:en )?beskrivning)/i),args.notes);
        const attendees=field(/^(invite attendees|required attendees|attendees|bjud in deltagare|obligatoriska deltagare|deltagare)/i);
        if (attendees) {
            for (const address of args.attendees) {
                attendees.focus();
                if (!document.execCommand("insertText",false,address)) break;
                attendees.dispatchEvent(new KeyboardEvent("keydown",{key:";",code:"Semicolon",keyCode:186,which:186,bubbles:true,cancelable:true}));
                await wait();
            }
        }
        if (args.teams) {
            const teams=button(root,/^(microsoft )?teams( meeting|-möte| möte)/i);
            if (teams && (teams.matches('[aria-checked=false],[aria-pressed=false]') || (teams.type==="checkbox" && !teams.checked))) {
                teams.click();
                await wait();
            }
        }
        const repeats={daily:/^(daily|every day|dagligen|varje dag)$/i,weekly:/^(weekly|every week|varje vecka|veckovis)$/i,
            monthly:/^(monthly|every month|varje månad|månadsvis)$/i, yearly:/^(yearly|annually|every year|varje år|årsvis)$/i};
        if (repeats[args.repeat]) {
            const repeat=button(root,/^(repeat|doesn.t repeat|does not repeat|make recurring|upprepa|upprepas inte|återkommande)/i);
            if (repeat) {
                repeat.click();
                await wait(180);
                const menu=find(document,'[role=menu],[role=listbox]').at(-1);
                if (menu) button(menu,repeats[args.repeat])?.click();
            }
        }
    }
    if (args.scheduling) button(root,/^(scheduling assistant|schemaläggningsassistent(?:en)?)/i)?.click();
    // Event saving, attendee invitations and series scope are always explicit.
    return {state:"review"};
}
