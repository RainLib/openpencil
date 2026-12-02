// A background guest can run IntersectionObserver but not the animation
// frames that JS uses to start a card's scroll reveal. Record only repeated,
// in-flow reveal cards that the page sweep actually brings into view.
const sweptBrowserReveals = new WeakSet();
const hiddenRevealBranch = '[hidden], [inert], [aria-hidden="true"], [aria-expanded="false"], ' +
    '[aria-modal="true"], [data-state="closed"], dialog, [popover], ' +
    '[role="dialog"], [role="menu"], [role="tabpanel"], [role="tooltip"]';
const revealShift = element => {
    const match = /^translateY\(([\d.]+)px\)$/.exec(element.style.transform);
    const shift = Number(match?.[1]);
    return element.style.opacity === "0" && shift >= 1 && shift <= 64 ? shift : 0;
};

function observeBrowserReveals(body) {
    const pending = [];
    // Ordinary foreground animation should remain authoritative.
    if (!document.hidden) return () => {};
    const groups = new Map();
    let scanned = 0;
    for (const element of body.querySelectorAll('[style*="translateY("][style*="opacity"]')) {
        if (++scanned > 512) break;
        if (!(element instanceof HTMLElement) || !revealShift(element) ||
            element.closest(hiddenRevealBranch) || element.hasAttribute("aria-controls") ||
            !element.querySelector("h2,h3,h4,h5,h6")) continue;
        const parent = element.parentElement;
        let group = groups.get(parent);
        if (!group) {
            if (!/^(inline-)?(grid|flex)$/.test(getComputedStyle(parent).display)) continue;
            groups.set(parent, group = []);
        }
        group.push(element);
    }
    for (const group of groups.values()) {
        if (group.length >= 2) pending.push(...group);
    }
    return () => {
        for (let i = pending.length - 1; i >= 0; --i) {
            const element = pending[i];
            const shift = revealShift(element);
            if (!shift || !element.isConnected || element.closest(hiddenRevealBranch)) {
                pending.splice(i, 1);
                continue;
            }
            const box = element.getBoundingClientRect();
            const visible = Math.min(box.bottom, innerHeight) - Math.max(box.top, 0);
            if (box.width < 96 || box.height < 64 || box.left >= innerWidth || box.right <= 0 ||
                visible < Math.min(box.height, innerHeight) * 0.55) continue;
            if (stillAtRevealStart(element, shift)) sweptBrowserReveals.add(element);
            pending.splice(i, 1);
        }
    };
}

function stillAtRevealStart(element, shift) {
    if (!shift || element.closest(hiddenRevealBranch) || element.getAnimations().length) return false;
    const style = getComputedStyle(element);
    if (!["static", "relative"].includes(style.position) || style.visibility !== "visible" ||
        style.opacity !== "0" || style.transform === "none") return false;
    const matrix = new DOMMatrixReadOnly(style.transform);
    return matrix.is2D && matrix.a === 1 && matrix.b === 0 && matrix.c === 0 && matrix.d === 1 &&
        matrix.e === 0 && Math.abs(matrix.f - shift) < 0.01;
}

const buildWithUnsettledReveals = buildElement;
buildElement = function (element) {
    if (!sweptBrowserReveals.has(element) || !stillAtRevealStart(element, revealShift(element))) {
        return buildWithUnsettledReveals(element);
    }
    const inline = element.getAttribute("style");
    try {
        element.style.setProperty("transition-property", "none", "important");
        element.style.setProperty("transform", "none", "important");
        element.style.setProperty("opacity", "1", "important");
        return buildWithUnsettledReveals(element);
    } finally {
        element.setAttribute("style", inline);
    }
};
