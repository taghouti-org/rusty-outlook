async ({action, args, account, id: query, list, rows, key, chrome, button, label, until, wait}) => {
    const input = chrome(document, '#topSearchInput, input[role=searchbox], input[aria-label^="Search" i], input[aria-label^="Sök" i], input[placeholder^="Search" i], input[placeholder^="Sök" i]')[0];
    if (!input || !query.trim()) return null;
    const setQuery = value => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input, value);
        input.dispatchEvent(new InputEvent("input", {bubbles:true, data:value, inputType:value ? "insertText" : "deleteContentBackward"}));
    };
    if (action === "suggest") {
        // Use the people section of Outlook search. Typing into a composer can autosave a blank draft.
        if (input.value || input.id !== "topSearchInput" || !account() || !document.hasFocus()) return null;
        if (account().toLowerCase() !== args.account.toLowerCase()) return {account:account()};
        input.focus();
        try {
            setQuery(query);
            const people = await until(() => {
                // Outlook can clear the first keystrokes while its inbox finishes mounting.
                if (!input.isConnected || input.value !== query) return "reset";
                const menu = document.getElementById(input.getAttribute("aria-controls"));
                if (!menu || list.contains(menu)) return;
                const hits = [];
                for (const option of chrome(menu, '[role=option]')) {
                    const match = option.ariaLabel?.match(/^(?:förslag på personer|people suggestions?|person suggestions?|suggested people|suggestions for people)\s+[-–]\s+(.+?)\s+(?:från|from):"([^"\s,;<>]+@[^"\s,;<>]+)"$/i);
                    if (!match || !(match[1]+" "+match[2]).toLowerCase().includes(query.toLowerCase())) continue;
                    hits.push({emailAddress:{name:match[1].slice(0,160), address:match[2]}});
                }
                if (hits.length) return hits.slice(0, 5);
            }, 15);
            if (people === "reset") return null;
            return {account:account(),people:people || []};
        } finally {
            if (input.isConnected && input.value === query) setQuery("");
            input.blur();
        }
    }
    input.focus();
    await wait();
    const root = input.closest('[role=search], [data-app-section=Search], #searchBox, #topSearchBox') || input.parentElement.parentElement;
    const all = /^(all folders|alla mappar|all mailboxes|alla postlådor|all outlook items|alla outlook-objekt)\b/i;
    const scope = button(root, /^(search in|search scope|sök i|sökomfång|current folder|aktuell mapp|den här mappen|inbox|inkorg|archive|arkiv|sent items|skickat)\b/i);
    if (scope && !all.test(scope.innerText) && !all.test(label(scope))) {
        scope.click();
        const option = await until(() => chrome(document, '[role=option],[role=menuitem],[role=menuitemradio]')
            .find(el => all.test(label(el))));
        if (!option) return null;
        option.click();
        await wait();
    }
    const before = rows().map(key).join("\n");
    const previous = location.href;
    input.focus();
    setQuery(query);
    await wait(180);
    for (const type of ["keydown","keyup"]) {
        input.dispatchEvent(new KeyboardEvent(type, {key:"Enter",code:"Enter",keyCode:13,which:13,bubbles:true,cancelable:true}));
    }
    let busy = false;
    const results = await until(() => {
        if (list.matches('[aria-busy=true]') || chrome(list, '[role=progressbar]').length) {
            busy = true;
            return false;
        }
        return busy || !list.isConnected || before !== rows().map(key).join("\n")
            || (location.href !== previous && /\/search(?:\/|\?|$)/i.test(location.href))
            || list.rustyOutlookSearch === query;
    }, 75);
    if (!results) return null;
    await wait(350);
    const resultsList = chrome(document, '[data-app-section=MessageList]')[0];
    if (resultsList) resultsList.rustyOutlookSearch = query;
    return {state:"results"};
}
