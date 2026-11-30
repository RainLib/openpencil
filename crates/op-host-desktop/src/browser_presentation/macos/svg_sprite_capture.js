// Read an external sprite only where the current WebKit guest has already
// resolved a visible use instance. Keep the XML out of the page and out of
// the snapshot. Its caller walks supported geometry just like a local use.
async function collectBrowserSvgSprites(scope, allowRefetch) {
    if (!scope?.isConnected || !allowRefetch) return null;
    const reader = captureSvgReader(allowRefetch);
    const owners = new WeakMap();
    const ready = new WeakMap();
    const sources = new Map();
    const instances = [];
    try {
        if (!reader.canRead) return null;
        const walker = document.createTreeWalker(scope, NodeFilter.SHOW_ELEMENT);
        for (let el = scope, seen = 0; el && ++seen <= 48_000 && instances.length < 128; el = walker.nextNode()) {
            if (el.namespaceURI !== CAPTURE_SVG_NAMESPACE || el.localName !== "use") continue;
            const resource = externalUseAddress(el);
            if (!resource || !hasPaintedInstance(el)) continue;
            const {url} = resource;
            if (!sources.has(url)) {
                if (sources.size >= 24) continue;
                sources.set(url, reader.read(url).then(detachedCaptureSvg).then(parsed => {
                    if (!parsed || parsed.getElementsByTagName("*").length > 2048 ||
                        parsed.getElementsByTagNameNS(CAPTURE_SVG_NAMESPACE, "style").length) return null;
                    // Stylesheet scoping in external use differs between
                    // engines. Do not copy styling that the guest may ignore.
                    for (const node of parsed.getElementsByTagName("*")) {
                        if (node.hasAttributeNS("http://www.w3.org/XML/1998/namespace", "base")) return null;
                    }
                    owners.set(parsed, url);
                    return parsed;
                }).catch(() => null));
            }
            instances.push({el, resource, source: sources.get(url)});
        }
        if (!instances.length) return null;
        for (const {el, resource, source} of instances) {
            const parsed = await source;
            if (!parsed) continue;
            const target = resource.id ? parsed.getElementById(resource.id) : parsed.documentElement;
            if (target?.namespaceURI === CAPTURE_SVG_NAMESPACE) ready.set(el, {resource, target});
        }
        return {
            owners,
            lookup(el) {
                const item = ready.get(el);
                const now = item && externalUseAddress(el);
                return now && now.url === item.resource.url && now.id === item.resource.id &&
                    el.isConnected && hasPaintedInstance(el) ? item.target : null;
            }
        };
    } finally {
        reader.close();
    }

    function externalUseAddress(el) {
        const raw = el.getAttribute("href") ?? el.getAttributeNS("http://www.w3.org/1999/xlink", "href");
        if (!raw || raw[0] === "#" || el.href?.animVal !== el.href?.baseVal) return null;
        try {
            const url = new URL(raw, el.baseURI);
            const page = new URL(el.ownerDocument.URL);
            const id = url.hash.slice(1);
            if (url.origin !== page.origin || !/^https?:$/.test(url.protocol) ||
                url.username || url.password || (id && !/^[\w.:-]{1,256}$/.test(id))) return null;
            url.hash = page.hash = "";
            return url.href !== page.href ? {url: url.href, id} : null;
        } catch (_) { return null; }
    }

    function hasPaintedInstance(el) {
        if (el.closest("defs, symbol, clipPath, mask, pattern, marker")) return false;
        const css = getComputedStyle(el);
        if (css.display === "none" || css.visibility !== "visible" || css.opacity === "0") return false;
        try {
            const box = el.getBBox();
            const rect = el.getBoundingClientRect();
            return (box.width > 0 || box.height > 0) &&
                (rect.width > 0 || rect.height > 0) && !!el.getScreenCTM();
        } catch (_) { return false; }
    }
}
