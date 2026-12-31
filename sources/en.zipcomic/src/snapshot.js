(() => {
    // Read only the normal website DOM. Aidoku evaluates this as an expression.
    const base = "https://www.zipcomic.com/";
    const text = node => (node?.textContent || "").replace(/\s+/g, " ").trim();
    const absolute = value => {
        try {
            if (!value?.trim()) return null;
            const url = new URL(value.trim(), base);
            return ["http:", "https:"].includes(url.protocol) ? url.href : null;
        } catch { return null; }
    };
    const key = value => {
        const resolved = absolute(value);
        if (!resolved) return null;
        const url = new URL(resolved);
        if (!["www.zipcomic.com", "zipcomic.com"].includes(url.hostname)) return null;
        const slug = url.pathname.replace(/^\/+|\/+$/g, "");
        return /^[a-z0-9_-]+$/i.test(slug) ? slug : null;
    };
    const title = document.title || "";
    if (/just a moment|attention required/i.test(title) ||
        document.querySelector('#challenge-running, #challenge-stage, iframe[src*="challenges.cloudflare.com"]')) {
        return JSON.stringify({state: "verification"});
    }
    if (/404|not found/i.test(title)) return JSON.stringify({state: "missing"});
    if (!document.querySelector('#main-container') || document.readyState === "loading") {
        return JSON.stringify({state: "loading"});
    }

    const seen = new Set();
    const cards = [];
    for (const image of document.querySelectorAll('img.img-responsive')) {
        const src = image.getAttribute('src') || "";
        const slug = key(image.closest('a')?.getAttribute('href'));
        if (!src.includes('/img/') || !slug || slug.includes('-issue-') || seen.has(slug)) continue;
        seen.add(slug);
        cards.push({key: slug, title: image.getAttribute('alt')?.trim() || slug,
            cover: absolute(src)});
    }
    const next = Array.from(document.querySelectorAll('.pagination a')).some(a => {
        const href = a.getAttribute('href');
        const url = absolute(href);
        if (!url) return false;
        return Number(new URL(url).searchParams.get('p')) ===
            Number(new URL(location.href).searchParams.get('p') || 1) + 1;
    });
    const genres = [];
    const genreKeys = new Set();
    for (const anchor of document.querySelectorAll('.nav-stacked a[href]')) {
        const resolved = absolute(anchor.getAttribute('href'));
        if (!resolved) continue;
        const url = new URL(resolved);
        const match = url.pathname.match(/^\/genre\/([a-z0-9_-]+)\/?$/i);
        if (!["www.zipcomic.com", "zipcomic.com"].includes(url.hostname) ||
            !match || genreKeys.has(match[1])) continue;
        const label = anchor.cloneNode(true);
        label.querySelectorAll('.badge').forEach(badge => badge.remove());
        const name = text(label);
        if (!name) continue;
        genreKeys.add(match[1]);
        genres.push({key: match[1], title: name});
    }
    const info = {};
    for (const label of document.querySelectorAll('strong.text-success')) {
        const name = text(label).replace(/:$/, '').toLowerCase();
        const parent = label.parentElement;
        info[name] = {text: text(parent).slice(text(label).length).trim(),
            links: Array.from(parent.querySelectorAll('a')).map(text).filter(Boolean)};
    }
    const description = Array.from(document.querySelectorAll(
        'h1 ~ div.push-10-t:not(:has(strong.text-success))'
    )).map(element => {
        const copy = element.cloneNode(true);
        copy.querySelectorAll('br').forEach(node => node.replaceWith(' '));
        copy.querySelectorAll('p').forEach(node => node.append(' '));
        return text(copy);
    }).filter(Boolean).join('\n\n') || null;
    const chapters = [];
    const issues = new Set();
    for (const row of document.querySelectorAll('table tr')) {
        const anchor = row.querySelector('a[href*="-issue-"]');
        const slug = key(anchor?.getAttribute('href'));
        if (!slug || issues.has(slug)) continue;
        issues.add(slug);
        const name = text(anchor);
        // Keep annuals/TPBs/Full as named issues, without inventing a number.
        const match = name.match(/^Issue\s*#\s*(\d+(?:\.\d+)?)\s*$/i);
        chapters.push({key: slug, title: name, number: match ? Number(match[1]) : null});
    }
    const imageNodes = Array.from(document.querySelectorAll('#images img'));
    const images = imageNodes.map(image => absolute(image.getAttribute('src')));
    const pagesReady = images.length > 0 && images.every(url => url &&
        !/placeholder|\/(grey|gray)\./i.test(url));
    return JSON.stringify({state: "ready", cards, genres, next,
        title: text(document.querySelector('h1')),
        cover: absolute(document.querySelector('img[src*="cover"]')?.getAttribute('src')),
        description, info, chapters, images: pagesReady ? images : [],
        hasDetails: !!document.querySelector('h1') && Object.keys(info).length > 0,
        hasChapters: !!document.querySelector('table'),
        hasReader: !!document.querySelector('#images')});
})()
