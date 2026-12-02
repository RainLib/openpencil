// The snapshot already records visual (transformed) boxes. Match the
// typographic lengths to those boxes now, so the authoring renderer never
// paints 24px text into a demoware label the browser visually scaled to 10px.
// Rotations, shears and non-uniform scales still use the existing fallback.
const browserScales = new WeakMap();
const unscaledTextPaint = textPaintStyles;
const visibleBrowserBox = visibleElement;
const browserSettledFades = new WeakSet();
const buildBrowserBoxWithActualVisibility = buildElement;
const browserTextOutsideFlow = segmentTextHidden;

segmentTextHidden = function (owner, stop) {
    // The shared inline walker folds text before visiting each child as a
    // box. Keep hidden inline siblings out of a revealed row's editable text.
    const visibility = getComputedStyle(owner).visibility;
    if (visibility === "hidden" || visibility === "collapse") return true;
    for (let element = owner; element && element !== stop; element = element.parentElement) {
        if (Number(getComputedStyle(element).opacity) === 0) return true;
    }
    return browserTextOutsideFlow(owner, stop);
};

buildElement = function (element) {
    if (!requestedRoot && getComputedStyle(element).visibility === "hidden") {
        for (const transition of element.getAnimations?.() || []) {
            if (transition.transitionProperty !== "visibility" || transition.playState !== "running" ||
                transition.effect?.target !== element || transition.effect.pseudoElement) continue;
            const timing = transition.effect.getComputedTiming();
            const frames = transition.effect.getKeyframes();
            const prior = transition.currentTime;
            if (typeof prior !== "number" || prior > Math.max(0, timing.delay) + 0.01 ||
                timing.endTime > 2000 || !(timing.activeDuration > 0) || frames.length !== 2 ||
                frames[0].visibility !== "hidden" || frames[1].visibility !== "visible") continue;
            const midpoint = timing.delay + timing.activeDuration / 2;
            if (!(midpoint > prior && midpoint < timing.endTime)) continue;
            // CSS visibility jumps to visible *inside* the active interval.
            // Sample there synchronously without finishing the transition or
            // overriding authored rules on children. Restore before yielding.
            transition.currentTime = midpoint;
            try {
                return buildBrowserBoxWithActualVisibility(element);
            } finally {
                transition.currentTime = prior;
            }
        }
    }
    return buildBrowserBoxWithActualVisibility(element);
};

visibleElement = function (element, computed, rect) {
    if (visibleBrowserBox(element, computed, rect)) return true;
    // WKWebView can hold a running CSS transition at time zero while its
    // preview is out of view. A whole-page import should still contain a
    // section the page has already chosen to reveal. Do not touch the
    // document's state or invent visibility for an explicitly hidden box.
    if (requestedRoot || computed.display === "none" || computed.visibility === "hidden" ||
        Number(computed.opacity) !== 0 || rect.width < 0.5 || rect.height < 0.5) return false;
    for (const transition of element.getAnimations?.() || []) {
        if (transition.transitionProperty !== "opacity" || transition.playState !== "running" ||
            transition.effect?.target !== element || transition.effect.pseudoElement) continue;
        const timing = transition.effect.getComputedTiming();
        if (!(timing.endTime > 0 && timing.endTime <= 2000)) continue;
        const frames = transition.effect.getKeyframes();
        if (frames.length !== 2 || Number(frames[0].opacity) !== 0 || Number(frames[1].opacity) !== 1) continue;
        browserSettledFades.add(element);
        return true;
    }
    return false;
};

function browserUniformScale(element) {
    const chain = [];
    let node = element;
    while (node && !browserScales.has(node)) {
        if (chain.length === 256) return null;
        chain.push(node);
        node = node.parentElement;
    }
    let scale = node ? browserScales.get(node) : 1;
    while (chain.length) {
        const child = chain.pop();
        if (scale !== null) {
            const local = browserLocalScale(getComputedStyle(child));
            scale = local === null ? null : scale * local;
            if (scale !== null && (!Number.isFinite(scale) || scale < 0.015 || scale > 64)) scale = null;
        }
        browserScales.set(child, scale);
    }
    return scale;
}

function browserLocalScale(style) {
    // `zoom` is a layout magnification, not a `transform` matrix. An
    // individual CSS `scale` property also composes outside that matrix.
    const numericScale = value => {
        if (!/^(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?%?$/i.test(value)) return NaN;
        return value.endsWith("%") ? parseFloat(value) / 100 : Number(value);
    };
    const equal = (a, b) => Math.abs(a - b) <= 1e-5 * Math.max(a, b, 1);
    const zoom = style.getPropertyValue("zoom").trim();
    const rotate = style.getPropertyValue("rotate").trim();
    const perspective = style.getPropertyValue("perspective").trim();
    if (rotate && rotate !== "none" && rotate !== "0deg" || perspective && perspective !== "none") return null;
    let value = zoom && zoom !== "normal" ? numericScale(zoom) : 1;
    const scale = style.getPropertyValue("scale").trim();
    if (scale && scale !== "none") {
        const [x, y = x, z = 1, ...extra] = scale.split(/\s+/).map(numericScale);
        if (extra.length || !(x > 0 && y > 0) || !equal(x, y) || z !== 1) return null;
        value *= y;
    }
    if (style.transform && style.transform !== "none") {
        let matrix;
        try { matrix = new DOMMatrixReadOnly(style.transform); }
        catch (_) { return null; }
        if (!matrix.is2D || !(matrix.a > 0 && matrix.d > 0) ||
            Math.abs(matrix.b) > 1e-6 || Math.abs(matrix.c) > 1e-6 || !equal(matrix.a, matrix.d)) return null;
        value *= matrix.d;
    }
    return Number.isFinite(value) && value > 0 ? value : null;
}

textPaintStyles = function (computed, keys, element) {
    const styles = unscaledTextPaint(computed, keys);
    // The native importer represents weight, not arbitrary CSS feature or
    // variation overrides. Do not misidentify such a run as an exact face.
    const stretch = computed.getPropertyValue("font-stretch");
    const variation = computed.getPropertyValue("font-variation-settings");
    const features = computed.getPropertyValue("font-feature-settings");
    if ((stretch && stretch !== "normal" && !/^100(?:\.0+)?%$/.test(stretch)) ||
        (variation && variation !== "normal")) {
        styles["--op-font-override"] = "true";
    }
    if (features && features !== "normal") styles["--op-font-features-partial"] = "true";
    const scale = browserUniformScale(element);
    if (scale === null || Math.abs(scale - 1) < 1e-6) return styles;
    for (const key of ["font-size", "line-height", "letter-spacing"]) {
        const value = styles[key];
        if (value && /^-?[\d.]+px$/.test(value)) {
            styles[key] = `${Math.round(parseFloat(value) * scale * 1000) / 1000}px`;
        }
    }
    return styles;
};
