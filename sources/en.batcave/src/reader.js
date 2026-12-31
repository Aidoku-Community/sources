// Observe the normal reader after the site's own scripts finish loading it.
// This script only reads data; it makes no requests or changes to site code.
(() => {
    const data = window.__DATA__;
    const images = Array.isArray(data?.images) ? data.images : [];
    const pages = Number(data?.pages) || images.length;
    const selected = images.slice(0, pages);
    const valid = pages > 0 && selected.length === pages && selected.every(url =>
        typeof url === "string" && url.length > 0 &&
        !/^(data|javascript):|placeholder|\/gr[ae]y/i.test(url)
    );
    // The site's Vue reader exposes its loading state on the mounted app.
    const root = document.querySelector(".reader-root");
    const app = root?.__vue_app__;
    const state = (app?._instance ?? root?._vnode?.component)?.proxy;
    const ready = state ? !state.hydrating && !state.hydrErr : false;
    return valid && ready ? JSON.stringify({images: selected, pages}) : "";
})()
