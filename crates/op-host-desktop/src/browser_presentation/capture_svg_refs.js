// Read local SVG references without cloning into the live page. A use
// instance inherits its paint from the use host, not the sprite's ancestors.
const svgRefXlink = "http://www.w3.org/1999/xlink";
const svgSpriteSources = () => typeof browserSvgSprites === "undefined" ? null : browserSvgSprites;
let svgReferenceRules;
const svgInstanceDefaults = {
    color: "rgb(0, 0, 0)", fill: "rgb(0, 0, 0)", "fill-opacity": "1", "fill-rule": "nonzero",
    "clip-rule": "nonzero", stroke: "none", "stroke-width": "1", "stroke-opacity": "1",
    "stroke-linecap": "butt", "stroke-linejoin": "miter", "stroke-miterlimit": "4",
    "stroke-dasharray": "none", "stroke-dashoffset": "0", visibility: "visible",
    "paint-order": "normal",
};

function localSvgReference(value, el) {
    if (!value) return null;
    try {
        const sprite = svgSpriteSources()?.owners.get(el.ownerDocument);
        const address = new URL(value.trim(), sprite || el.baseURI);
        const page = new URL(sprite || el.ownerDocument.URL);
        const match = /^#([\w.:-]+)$/.exec(address.hash);
        address.hash = page.hash = "";
        return match && address.href === page.href ? match[1] : null;
    } catch (_) { return null; }
}

function localSvgPaintReference(value, el) {
    const match = /^url\(\s*(?:"([^"]+)"|'([^']+)'|([^\s()"']+))\s*\)$/.exec(value);
    return match ? localSvgReference(match[1] || match[2] || match[3], el) : null;
}

function svgReferenceTarget(el, id) {
    const scope = el.getRootNode();
    const target = id && scope.getElementById?.(id);
    return target?.namespaceURI === svgNamespace ? target : null;
}

function svgUseTarget(el) {
    const href = el.getAttribute("href") ?? el.getAttributeNS(svgRefXlink, "href");
    return svgReferenceTarget(el, localSvgReference(href, el)) || svgSpriteSources()?.lookup(el);
}

function svgRefLength(raw, basis, defaultValue, unsupported) {
    const value = raw?.trim();
    if (!value || value === "auto") return defaultValue;
    if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?:px|%)?$/i.test(value)) unsupported();
    const number = parseFloat(value) * (value.endsWith("%") ? basis / 100 : 1);
    if (!Number.isFinite(number) || Math.abs(number) > 1e6) unsupported();
    return number;
}

function svgReferenceTransform(el, style, unsupported) {
    let matrix = new DOMMatrix();
    const css = style.getPropertyValue("transform");
    if (css === "none") return matrix;
    if (css) {
        // SVG uses its own user-space origin. CSS transforms are accepted
        // only when the browser resolved an ordinary 2D origin and matrix.
        const origin = style.getPropertyValue("transform-origin");
        if (origin && !/^0(?:px)? 0(?:px)?(?: 0(?:px)?)?$/.test(origin)) unsupported();
        matrix = new DOMMatrix(css);
        if (!matrix.is2D) unsupported();
        return matrix;
    }
    const list = el.transform?.baseVal;
    if (!list && el.hasAttribute("transform") || list?.numberOfItems > 24) unsupported();
    for (let i = 0; i < (list?.numberOfItems || 0); ++i) {
        const {a, b, c, d, e, f} = list.getItem(i).matrix;
        matrix = matrix.multiply(new DOMMatrix([a, b, c, d, e, f]));
    }
    return matrix;
}

function svgViewBox(target, unsupported) {
    if (!target.hasAttribute("viewBox")) return null;
    const value = target.viewBox?.baseVal;
    if (!value || value.width <= 0 || value.height <= 0 ||
        ![value.x, value.y, value.width, value.height].every(Number.isFinite)) unsupported();
    return value;
}

function svgUseViewport(target, style, targetStyle, size, unsupported) {
    const width = svgRefLength(style.getPropertyValue("width"), size.w,
        svgRefLength(targetStyle.getPropertyValue("width"), size.w, size.w, unsupported), unsupported);
    const height = svgRefLength(style.getPropertyValue("height"), size.h,
        svgRefLength(targetStyle.getPropertyValue("height"), size.h, size.h, unsupported), unsupported);
    const view = svgViewBox(target, unsupported);
    const box = {x: svgRefLength(targetStyle.getPropertyValue("x"), size.w, 0, unsupported),
        y: svgRefLength(targetStyle.getPropertyValue("y"), size.h, 0, unsupported), w: width, h: height};
    const viewport = new DOMMatrix().translate(box.x, box.y);
    if (!view || width <= 0 || height <= 0) return {box, viewport, size: {w: width, h: height}};
    const [align, mode, extra] = (target.getAttribute("preserveAspectRatio") || "xMidYMid meet").trim().split(/\s+/);
    if (!/^(?:none|x(?:Min|Mid|Max)Y(?:Min|Mid|Max))$/.test(align) ||
        (mode && !["meet", "slice"].includes(mode)) || extra || target.hasAttribute("refX") ||
        target.hasAttribute("refY")) unsupported();
    let sx = width / view.width, sy = height / view.height, dx = 0, dy = 0;
    if (align !== "none") {
        sx = sy = mode === "slice" ? Math.max(sx, sy) : Math.min(sx, sy);
        const anchor = key => key === "Min" ? 0 : key === "Mid" ? 0.5 : 1;
        dx = (width - view.width * sx) * anchor(align.slice(1, 4));
        dy = (height - view.height * sy) * anchor(align.slice(5));
    }
    return {box, viewport: viewport.translate(dx, dy).scale(sx, sy).translate(-view.x, -view.y),
        size: {w: view.width, h: view.height}};
}

function svgUseLocation(style, size, unsupported) {
    return [svgRefLength(style.getPropertyValue("x"), size.w, 0, unsupported),
        svgRefLength(style.getPropertyValue("y"), size.h, 0, unsupported)];
}

// Browser shadow-tree selectors can match differently from getComputedStyle
// on the hidden source element. Only project presentation/inline values when
// no relevant stylesheet rule can also style those referenced graphics.
function referenceStylesheets() {
    if (svgReferenceRules !== undefined) return svgReferenceRules;
    svgReferenceRules = null;
    try {
        const sheets = [...document.styleSheets, ...(document.adoptedStyleSheets || [])];
        const selectors = [], visited = new Set();
        let count = 0;
        const relevant = /(?:^|;|\s)(?:all|display|visibility|color|fill[\w-]*|stroke[\w-]*|opacity|clip[\w-]*|mask[\w-]*|filter|transform[\w-]*|translate|rotate|scale|isolation|mix-blend-mode|vector-effect|marker[\w-]*|paint-order|overflow[\w-]*|animation[\w-]*|d|x|y|width|height|[cr][xy]|[xy][12]|r)\s*:/i;
        function visit(rules, depth) {
            if (depth > 20) throw new Error("stylesheet nesting");
            for (const rule of rules) {
                if (++count > 4096) throw new Error("stylesheet size");
                if (rule.selectorText && relevant.test(rule.style.cssText)) {
                    selectors.push(rule.selectorText);
                } else if (rule.styleSheet && !visited.has(rule.styleSheet)) {
                    visited.add(rule.styleSheet);
                    visit(rule.styleSheet.cssRules, depth + 1);
                } else if (rule.cssRules) visit(rule.cssRules, depth + 1);
            }
        }
        if (sheets.length > 128) return null;
        for (const sheet of sheets) {
            if (!sheet.disabled && !visited.has(sheet)) {
                visited.add(sheet);
                visit(sheet.cssRules, 0);
            }
        }
        svgReferenceRules = selectors;
    } catch (_) { /* Cannot prove the referenced styles are static. */ }
    return svgReferenceRules;
}

function svgInstanceStyle(el, inherited, unsupported) {
    const fromSprite = svgSpriteSources?.owners.has(el.ownerDocument);
    const selectors = fromSprite ? [] : referenceStylesheets();
    if (!selectors || (!fromSprite && el.getRootNode() !== document) ||
        el.getAnimations?.().some(a => a.playState !== "idle") || el.style.getPropertyValue("all")) unsupported();
    for (const selector of selectors) {
        if (el.matches(selector)) unsupported();
        // The copied subtree can have a different parent. A simple final
        // compound selector that could match it is deliberately ambiguous.
        for (const piece of selector.split(",")) {
            const parts = piece.trim().split(/[\s>+~]+/);
            const last = parts[parts.length - 1];
            if (parts.length > 1 && /^[\w.*#-]+$/.test(last) && el.matches(last)) unsupported();
        }
    }
    const read = key => {
        // An SVG attribute uses SVG transform syntax (for example,
        // translate(2 3)). Let the native transform list interpret it.
        const inline = el.style.getPropertyValue(key);
        const value = (inline || (key === "transform" ? "" : el.getAttribute(key)) || "").trim();
        const initial = svgInstanceDefaults[key] || ({opacity: "1", display: "inline",
            overflow: "hidden", "vector-effect": "none", "mix-blend-mode": "normal",
            isolation: "auto"})[key] || "";
        const inherits = Object.hasOwn(svgInstanceDefaults, key);
        const parent = () => inherited.getPropertyValue(key) || initial;
        if (value === "inherit" || (!value || value === "unset") && inherits) return parent();
        if (!value || value === "initial" || value === "unset") return initial;
        if (/^(?:revert(?:-layer)?|(?:var|env|calc)\()/i.test(value)) unsupported();
        if (value.toLowerCase() === "currentcolor") return key === "color" ? parent() : read("color");
        return value;
    };
    return {getPropertyValue: read};
}
