async () => {
    const images = [...document.images].filter(img => img.src && !img.complete)
        .map(img => new Promise(done => { img.onload = img.onerror = done; }));
    await Promise.race([Promise.all(images), new Promise(done => setTimeout(done, 4000))]);
    const links = [...document.links].filter(a => /^(https?|mailto):/i.test(a.href)).slice(0, 2000).flatMap(a =>
        [...a.getClientRects()].filter(r => r.width && r.height)
            .map(r => ({area:[r.left + scrollX, r.top + scrollY, r.width, r.height], url:a.href.slice(0, 4096)})));
    return {width:document.documentElement.scrollWidth, height:Math.ceil(document.body.getBoundingClientRect().height), links};
}
