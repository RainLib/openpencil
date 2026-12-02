// Keep semantic and painted boxes. Geometry is already measured in document
// coordinates, so a neutral, equal-rect wrapper need not be another layer.
const keepBrowserBoxes = new WeakSet();
const quietBrowserDecorations = new WeakSet();
const buildUncompactedBrowserBox = buildElement;
const wrapperTags = new Set(["div", "span"]);
buildElement = function (element) {
    let node;
    const computed = getComputedStyle(element);
    // Whole-page import records the resting layout of sticky elements.
    // Otherwise importing from halfway down pins the header over the hero.
    // A picked element still measures the actual on-screen instance.
    if (!requestedRoot && element.style && computed.position === "sticky") {
        const inline = element.getAttribute("style");
        try {
            element.style.setProperty("position", "relative", "important");
            element.style.setProperty("inset", "auto", "important");
            element.style.setProperty("transition-property", "none", "important");
            node = buildUncompactedBrowserBox(element);
            if (node) node.styles = {...node.styles, position:"sticky"};
        } finally {
            if (inline === null) element.removeAttribute("style");
            else element.setAttribute("style", inline);
        }
    } else {
        node = buildUncompactedBrowserBox(element);
    }
    if (node && browserSettledFades.has(element)) delete node.styles?.opacity;
    if (node && (node.tag === "body" || wrapperTags.has(node.tag))) {
        // Some visual boundaries are not represented by the current mapper.
        // Do not discard the user's layer for them while reducing wrappers.
        const meaningful = (key, initial) => {
            const value = computed.getPropertyValue(key);
            return value !== "" && value !== initial;
        };
        if (element.id || element.hasAttribute("data-pencil-id") || element.hasAttribute("data-pencil-name") ||
            element.hasAttribute("role") || element.hasAttribute("aria-label") || element.hasAttribute("tabindex") ||
            meaningful("clip-path", "none") ||
            meaningful("mask-image", "none") || meaningful("-webkit-mask-image", "none") ||
            meaningful("contain", "none") || meaningful("isolation", "auto") ||
            meaningful("perspective", "none") || meaningful("outline-style", "none")) {
            keepBrowserBoxes.add(node);
        }
        if (wrapperTags.has(node.tag) && !node.children?.length) {
            const pseudo = name => {
                const content = getComputedStyle(element, name).content;
                return content && content !== "none" && content !== "normal";
            };
            if (pseudo("::before") || pseudo("::after")) keepBrowserBoxes.add(node);
            if (computed.pointerEvents === "none" || element.getAttribute("aria-hidden") === "true") {
                quietBrowserDecorations.add(node);
            }
        }
    }
    return node;
};

function compactBrowserSnapshot(snapshot, wholePage, host) {
    const rectEqual = (left, right, tolerance) =>
        left && right && right.w > 0 && right.h > 0 &&
        ["x", "y", "w", "h"].every(key => Math.abs(left[key] - right[key]) <= tolerance);
    const neutral = node => node.kind === "element" && !node.rasterize && !node.backdropCapture &&
        !node.href && !node.text && !keepBrowserBoxes.has(node) &&
        Object.keys(node.styles || {}).every(key => ["display", "flex-direction", "position"].includes(key));
    const positioned = style => ["absolute", "fixed"].includes(style.position);
    const emptyWrapper = node => wrapperTags.has(node.tag) && !node.children?.length && neutral(node);
    const faintGlow = node => {
        if (!wrapperTags.has(node.tag) || node.children?.length || keepBrowserBoxes.has(node) ||
            !quietBrowserDecorations.has(node) || node.rasterize || node.backdropCapture) return false;
        const s = node.styles || {};
        const blur = /^blur\(([\d.]+)px\)$/.exec(s.filter || "");
        const allowed = /^(position|display|flex-direction|opacity|background-color|filter|z-index|border-(top|bottom)-(left|right)-radius)$/;
        return s.position === "absolute" && Number(s.opacity) > 0 && Number(s.opacity) <= 0.025 &&
            !!s["background-color"] && blur && Number(blur[1]) >= 48 &&
            Object.keys(s).every(key => allowed.test(key));
    };

    function compact(node, canReplace) {
        if (node.children?.length) {
            node.children = node.children.map(child => compact(child, true))
                .filter(child => !emptyWrapper(child) && !(wholePage && faintGlow(child)));
        }
        const child = node.children?.length === 1 ? node.children[0] : null;
        if (!canReplace || !child || !wrapperTags.has(node.tag) || !neutral(node) ||
            child.kind === "text" || !rectEqual(node.rect, child.rect, 0.05)) return node;
        const outer = node.styles || {}, inner = child.styles || {};
        if (outer.position === "sticky" || inner.position === "sticky" || inner["z-index"] ||
            positioned(outer) !== positioned(inner) ||
            (inner.position === "relative" && outer.position !== "relative") ||
            (positioned(outer) && outer.position !== inner.position)) return node;
        // Carry the already-measured wrapper's paint tier when it changes the
        // relative rank of this branch among the original siblings.
        if (outer.position === "relative" && !inner.position) child.styles = {...inner, position:"relative"};
        return child;
    }

    const root = snapshot.root;
    if (!root) return;
    compact(root, false);
    if (!wholePage) return;
    const child = root.children?.length === 1 ? root.children[0] : null;
    if (root.tag === "body" && neutral(root) && child?.kind === "element" && child.tag === "div" &&
        !positioned(child.styles || {}) && rectEqual(root.rect, child.rect, 0.5)) {
        snapshot.root = {...child, rect:root.rect};
    }
    // Capture provenance stays private. Use only the visible host label
    // for a whole-page board, never the address path or query.
    if (host && host.length <= 253) snapshot.title = host;
}
