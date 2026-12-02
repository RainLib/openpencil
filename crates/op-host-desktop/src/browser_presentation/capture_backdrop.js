// Recognize bounded, decorative canvas groups whose visible pixels come
// from the browser compositor, not the canvas's cleared backing buffer.
const backdropCandidates = new Map();
const sameArea = (a, b) => ["left", "top", "width", "height"].every(key => Math.abs(a[key] - b[key]) <= 1);
const backdropDocumentBox = element => {
    const box = element.getBoundingClientRect();
    return {left: box.left + scrollX, top: box.top + scrollY, width: box.width, height: box.height};
};
const backdropSizeAllowed = box => box.width >= 80 && box.height >= 80 &&
    box.width <= 16000 && box.height <= 16000 && Math.ceil(box.width) * Math.ceil(box.height) <= 16_000_000;
function prepareBrowserBackdrops(scope) {
    let checkedCanvases = 0;
    for (const canvas of (scope?.querySelectorAll("canvas") || [])) {
        if (++checkedCanvases > 128 || backdropCandidates.size >= 8) break;
        const box = canvas.getBoundingClientRect();
        if (!backdropSizeAllowed(box) || getComputedStyle(canvas).pointerEvents !== "none") continue;
        let best = null, current = canvas.parentElement;
        for (let depth = 0; current && depth < 4; depth++, current = current.parentElement) {
            if (requestedRoot && !requestedRoot.contains(current)) break;
            const style = getComputedStyle(current);
            if (style.position !== "absolute" || style.pointerEvents !== "none" ||
                style.opacity !== "1" || style.transform !== "none" ||
                !sameArea(box, current.getBoundingClientRect()) ||
                current.textContent.trim() || current.querySelector("a,button,input,video,iframe,[contenteditable]") ||
                current.querySelectorAll("canvas").length !== 1) break;
            best = current;
        }
        if (best?.parentElement) backdropCandidates.set(best, backdropCandidates.size + 1);
    }
}

const originalBuildElement = buildElement;
buildElement = function (element) {
    const node = originalBuildElement(element);
    const slot = backdropCandidates.get(element);
    if (node && slot) node.backdropCapture = slot;
    return node;
};

let backdropLease = null;
globalThis.__openPencilBackdrop = {
    prepare(slot) {
        const target = [...backdropCandidates].find(([, key]) => key === slot)?.[0];
        if (backdropLease || !target?.isConnected) return null;
        const box = backdropDocumentBox(target);
        if (!backdropSizeAllowed(box) || box.left < -0.5 || box.top < -0.5) return null;
        const width = Math.round(box.width), height = Math.round(box.height);
        const viewWidth = innerWidth, viewHeight = innerHeight;
        const stepX = Math.min(width, viewWidth), stepY = Math.min(height, viewHeight);
        if (stepX < 1 || stepY < 1 || Math.ceil(width / stepX) * Math.ceil(height / stepY) > 16) return null;

        const isolated = [];
        // A sticky header outside the hero still occludes a tile after a
        // scroll. Isolate the backdrop's branch, not just its direct peers.
        for (let branch = target; branch && branch !== document.body; branch = branch.parentElement) {
            if (!branch.parentElement || branch === document.documentElement) return null;
            for (const sibling of branch.parentElement.children) {
                if (sibling === branch || !sibling.style || /^(STYLE|SCRIPT|LINK|META|TEMPLATE)$/.test(sibling.tagName)) continue;
                if (isolated.length >= 256) return null;
                isolated.push(sibling);
            }
        }
        const page = location.href;
        const origin = {left: scrollX, top: scrollY, behavior: "instant"};
        const overrides = [], inline = new Map();
        const set = (element, key, temporary) => {
            const style = element.style;
            if (!inline.has(element)) inline.set(element, [element.getAttribute("style"), style.cssText]);
            overrides.push({style, key, temporary, value: style.getPropertyValue(key),
                priority: style.getPropertyPriority(key)});
            style.setProperty(key, temporary, "important");
        };
        const restore = () => {
            if (location.href === page && (scrollX !== origin.left || scrollY !== origin.top)) window.scrollTo(origin);
            for (const {style, key, temporary, value, priority} of overrides.reverse()) {
                if (style.getPropertyValue(key) !== temporary || style.getPropertyPriority(key) !== "important") continue;
                if (value) style.setProperty(key, value, priority);
                else style.removeProperty(key);
            }
            for (const [element, [raw, serialized]] of inline) {
                if (element.style.cssText !== serialized || element.getAttribute("style") === raw) continue;
                if (raw === null) element.removeAttribute("style");
                else element.setAttribute("style", raw);
            }
            return location.href === page &&
                Math.abs(scrollX - origin.left) <= 0.5 && Math.abs(scrollY - origin.top) <= 0.5;
        };
        try {
            for (const element of [document.documentElement, document.body]) {
                for (const [key, value] of [["scroll-behavior","auto"], ["scroll-snap-type","none"], ["overflow-anchor","none"]]) {
                    set(element, key, value);
                }
            }
            for (const element of isolated) {
                set(element, "transition-property", "none");
                set(element, "opacity", "0");
            }
        } catch (_) {
            restore();
            return null;
        }
        const deadline = setTimeout(() => this.release(slot), 8000);
        backdropLease = {slot, target, box, page, width, height, stepX, stepY, viewWidth, viewHeight, restore, deadline};
        return JSON.stringify([width, height, stepX, stepY]);
    },
    async tile(slot, index) {
        const lease = backdropLease;
        if (!lease || lease.slot !== slot || !lease.target.isConnected || lease.page !== location.href) return null;
        const {target, box, width, height, stepX, stepY, viewWidth, viewHeight} = lease;
        const columns = Math.ceil(width / stepX);
        if (!Number.isInteger(index) || index < 0 || index >= columns * Math.ceil(height / stepY)) return null;
        const dx = (index % columns) * stepX, dy = Math.floor(index / columns) * stepY;
        const w = Math.min(stepX, width - dx), h = Math.min(stepY, height - dy);
        const x = box.left + dx, y = box.top + dy;
        const fit = (origin, start, length, view) => Math.max(0, start + length - view, Math.min(origin, start));
        const left = fit(scrollX, x, w, viewWidth), top = fit(scrollY, y, h, viewHeight);
        if (left !== scrollX || top !== scrollY) window.scrollTo({left, top, behavior: "instant"});
        // Give compositor updates a frame. A background WebView may not
        // dispatch RAF; its paint capture can still produce a valid surface.
        await new Promise(resolve => {
            const timeout = setTimeout(resolve, 90);
            requestAnimationFrame(() => requestAnimationFrame(() => {
                clearTimeout(timeout);
                resolve();
            }));
        });
        if (backdropLease !== lease || !target.isConnected || lease.page !== location.href ||
            innerWidth !== viewWidth || innerHeight !== viewHeight || !sameArea(box, backdropDocumentBox(target))) return null;
        const vx = x - scrollX, vy = y - scrollY;
        if (vx < -0.5 || vy < -0.5 || vx + w > viewWidth + 0.5 || vy + h > viewHeight + 0.5) return null;
        return JSON.stringify([vx, vy, w, h]);
    },
    release(slot) {
        if (!backdropLease || backdropLease.slot !== slot) return "expired";
        const {restore, deadline} = backdropLease;
        backdropLease = null;
        clearTimeout(deadline);
        return restore() ? "restored" : "moved";
    },
};
