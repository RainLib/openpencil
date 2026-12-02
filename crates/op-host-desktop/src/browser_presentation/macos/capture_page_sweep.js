// Warm the current document before a whole-page import. This runs in the
// private WKWebView world and lets the page load its own visible resources.
// It does not navigate, open a new guest, or issue any application fetches.
async function warmWholeBrowserPage(sample, observeReveals, scroller, scope) {
    const html = document.documentElement;
    const body = document.body;
    const documentPort = document.scrollingElement || html;
    const embedded = scroller !== documentPort;
    const viewport = embedded ? scroller.clientHeight : innerHeight;
    const initial = scroller.scrollHeight;
    if (!body || viewport < 1 || initial - viewport <= 1) return {};
    const origin = {left: scroller.scrollLeft, top: scroller.scrollTop};
    const portTop = embedded ? scroller.getBoundingClientRect().top + scroller.clientTop : 0;
    const scoped = scope && !scope.contains(scroller) && scope !== body;
    const scopeBox = scoped && scope.getBoundingClientRect();
    if (scopeBox && scopeBox.height <= viewport + 1) return {};
    const start = scopeBox ? Math.max(0, scopeBox.top - portTop + origin.top) : 0;
    const end = scopeBox ? start + scopeBox.height : Infinity;
    const url = location.href;
    const previous = globalThis.__openPencilLastBoundedSweep;
    // Do not double the retained extent on every repeated import of an
    // endless feed. Reset the baseline after a real navigation or resize.
    const baseline = previous?.url === url && previous?.port === scroller &&
        previous?.height === initial && previous?.width === innerWidth && previous?.viewport === viewport
        ? previous.baseline : initial;
    const furthest = baseline * 2;
    const bottom = () => Math.max(0, Math.min(scroller.scrollHeight, furthest, end) - viewport);
    const maxSteps = 32;
    const deadline = performance.now() + 12000;
    const overrides = [];
    const scrollAncestors = [...new Set([html, body, scroller])];
    const inlineStyles = scrollAncestors.map(element => ({
        element, raw: element.getAttribute("style"), serialized: element.style.cssText
    }));
    const controller = new AbortController();
    let interrupted = false;
    let complete = false;
    const mounts = sample && observeBrowserMounts(scope || body, sample);
    const recordReveals = observeReveals?.(scope || body);
    const lazyImages = warmPageImages(scope || body, Math.min(baseline, end), scroller, portTop);
    let mountsIncomplete = false;
    const whileHere = () => !interrupted && location.href === url;
    const go = (top) => scroller.scrollTo({left: origin.left, top, behavior: "instant"});
    const delay = (ms) => new Promise(resolve => setTimeout(resolve, ms));
    const wait = (ms) => delay(Math.max(0, Math.min(ms, deadline - performance.now())));
    window.addEventListener("pagehide", () => { interrupted = true; }, {
        once: true, signal: controller.signal
    });

    try {
        for (const element of scrollAncestors) {
            for (const [key, temporary] of [
                ["scroll-behavior", "auto"], ["scroll-snap-type", "none"], ["overflow-anchor", "none"],
            ]) {
                const style = element.style;
                const value = style.getPropertyValue(key);
                if (value === temporary && style.getPropertyPriority(key) === "important") continue;
                overrides.push({style, key, temporary, value, priority: style.getPropertyPriority(key)});
                style.setProperty(key, temporary, "important");
            }
        }
        // A tiny overlap between neighboring views catches observers at
        // their boundaries. Very tall pages use a proportional stride.
        const stride = Math.max(1, viewport * 0.8, (bottom() - start) / maxSteps);
        go(Math.min(start, bottom()));
        let last = -1;
        for (let step = 0; step <= maxSteps + 2 && whileHere() && performance.now() < deadline; step++) {
            await wait(200);
            if (!whileHere()) break;
            mounts?.collect();
            recordReveals?.();
            if (scroller.scrollTop >= bottom() - 1) {
                // Feed and lazy-image observers may run after the scroll
                // event. Recheck against the new document height.
                await wait(500);
                if (!whileHere()) break;
                mounts?.collect();
                recordReveals?.();
                if (scroller.scrollTop >= bottom() - 1) {
                    complete = true;
                    break;
                }
            }
            const position = scroller.scrollTop;
            if (position <= last + 0.5) break;
            last = position;
            go(Math.min(bottom(), position + stride));
        }
    } finally {
        mountsIncomplete = mounts?.stop() || false;
        try {
            if (whileHere()) {
                go(origin.top);
                await delay(150);
            }
        } finally {
            for (const [image, original] of lazyImages) {
                if (image.getAttribute("loading") === "eager") image.setAttribute("loading", original);
            }
            for (const {style, key, temporary, value, priority} of overrides.reverse()) {
                // Do not replace a concurrent change made by the page itself.
                if (style.getPropertyValue(key) !== temporary ||
                    style.getPropertyPriority(key) !== "important") continue;
                if (value) style.setProperty(key, value, priority);
                else style.removeProperty(key);
            }
            for (const {element, raw, serialized} of inlineStyles) {
                if (element.style.cssText !== serialized || element.getAttribute("style") === raw) continue;
                if (raw === null) element.removeAttribute("style");
                else element.setAttribute("style", raw);
            }
            controller.abort();
        }
    }
    if (!whileHere()) return {abandoned: true};
    const grewPastBound = Math.min(scroller.scrollHeight, end) > furthest;
    if (grewPastBound) {
        globalThis.__openPencilLastBoundedSweep = {
            url, port: scroller, height: scroller.scrollHeight, width: innerWidth, viewport, baseline
        };
    } else {
        delete globalThis.__openPencilLastBoundedSweep;
    }
    return {heightLimit: grewPastBound ? portTop + scrollY + baseline : null, incomplete: grewPastBound || !complete || mountsIncomplete};
}

function warmPageImages(body, initialHeight, scroller, portTop) {
    const pending = [];
    let scanned = 0;
    for (const image of body.querySelectorAll('img[loading="lazy" i]')) {
        if (++scanned > 384 || pending.length >= 64) break;
        if (image.complete || image.closest('[hidden], [inert], dialog, [role="dialog"], [popover]')) continue;
        const rect = image.getBoundingClientRect();
        if (rect.width < 1 || rect.height < 1 || rect.top - portTop + scroller.scrollTop >= initialHeight ||
            getComputedStyle(image).visibility !== "visible") continue;
        // Let the original HTML image load itself, with its authored srcset
        // and policy. Background browsers may otherwise defer network for
        // a lazy image until after the bounded sweep has reached its limit.
        pending.push([image, image.getAttribute("loading")]);
        image.setAttribute("loading", "eager");
    }
    return pending;
}

function boundSweptImport(snapshotJSON, sweep) {
    if (!sweep.incomplete) return snapshotJSON;
    const snapshot = JSON.parse(snapshotJSON);
    snapshot.truncated = true;
    if (sweep.heightLimit) {
        const root = snapshot.root;
        root.rect.h = Math.max(0, Math.min(root.rect.h, sweep.heightLimit - root.rect.y));
        root.styles = {...root.styles, overflow: "hidden"};
        const keepBranch = node => {
            if (node.children) node.children = node.children.filter(keepBranch);
            return node.rect.y < sweep.heightLimit || Boolean(node.children?.length);
        };
        root.children = root.children?.filter(keepBranch);
    }
    return JSON.stringify(snapshot);
}
