// Prefer native geometry to the regular PNG sampling of a static SVG <img>.
// This runs in the same private world as the DOM and font capture.
async function promoteLinkedSvg(snapshotJSON, allowRefetch, maxSnapshotBytes) {
    const candidates = globalThis.__openPencilLinkedSvg;
    delete globalThis.__openPencilLinkedSvg;
    if (!candidates?.size) return snapshotJSON;
    const snapshot = JSON.parse(snapshotJSON);
    const MAX_SOURCE = CAPTURE_SVG_MAX_BYTES;
    const MAX_URLS = 24;
    const MAX_MARKUP = 2 * 1024 * 1024;
    const ns = CAPTURE_SVG_NAMESPACE;
    const shapes = new Set(["path", "rect", "ellipse", "circle", "line", "polyline", "polygon"]);
    const geometry = new Set(["d", "points", "x", "y", "width", "height", "rx", "ry", "cx", "cy", "r",
        "x1", "y1", "x2", "y2", "transform", "viewBox", "preserveAspectRatio", "version"]);
    const paints = new Set(["fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity",
        "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray", "stroke-dashoffset",
        "opacity", "stop-color", "stop-opacity"]);
    const gradientAttrs = new Set(["offset", "gradientUnits", "gradientTransform"]);
    const local = /^url\(#[\w.:-]+\)$/;
    const color = /^(?:#[\da-f]{3,8}|rgba?\([\d.% ,/+-]+\)|[a-z]+)$/i;
    // One shared deadline bounds the whole batch. The page is not reloaded;
    // only an already-rendered, same-origin image may be read again.
    const reader = captureSvgReader(allowRefetch);
    const sources = new Map();
    const work = [];
    const pending = [snapshot.root];
    try {
        while (pending.length) {
            const node = pending.pop();
            const candidate = candidates.get(node.linkedSvg);
            delete node.linkedSvg;
            if (candidate) {
                const {w, h} = node.rect;
                if (w > 0 && h > 0 && w <= 16000 && h <= 16000 &&
                    !Object.keys(node.styles || {}).some(key =>
                        /^(?:padding|border-(?:top|bottom|left|right)-width)/.test(key))) {
                    const key = candidate.source;
                    if (!sources.has(key) && sources.size < MAX_URLS) {
                        sources.set(key, reader.read(key).then(parse).catch(() => null));
                    }
                    if (sources.has(key)) work.push({node, w, h, candidate, source: sources.get(key)});
                }
            }
            if (node.children) for (const child of node.children) pending.push(child);
        }

        let remaining = MAX_MARKUP;
        for (const {node, w, h, candidate, source} of work) {
            const documentSvg = await source;
            if (!documentSvg) continue;
            // HTMLImageElement's natural dimensions can be rounded TO the
            // small <img> size by WebKit. The SVG still has a fractional
            // aspect ratio. Use the validated source before deciding that
            // the layer is cropped or nonuniformly stretched.
            const aspect = intrinsicAspect(documentSvg) || (candidate.w / candidate.h);
            if (Math.abs((w / h) / aspect - 1) > 0.005) continue;
            const svg = documentSvg.cloneNode(true);
            if (!svg.hasAttribute("viewBox")) svg.setAttribute("viewBox", `0 0 ${candidate.w} ${candidate.h}`);
            svg.setAttribute("width", w);
            svg.setAttribute("height", h);
            const markup = new XMLSerializer().serializeToString(svg);
            if (markup.length > MAX_SOURCE || markup.length > remaining) continue;
            remaining -= markup.length;
            node.svgCapture = "vector";
            node.svgMarkup = markup;
            node.svgClip = true;
            delete node.src;
            delete node.tainted;
        }
        const wire = JSON.stringify(snapshot);
        return wire.length <= maxSnapshotBytes ? wire : "too large";
    } finally {
        reader.close();
    }

    function intrinsicAspect(svg) {
        const length = key => {
            const text = svg.getAttribute(key)?.trim() || "";
            return /^(?:\d+\.?\d*|\.\d+)(?:px)?$/.test(text) ? parseFloat(text) : 0;
        };
        const width = length("width"), height = length("height");
        if (width > 0 && height > 0) return width / height;
        const box = (svg.getAttribute("viewBox") || "").trim().split(/[\s,]+/).map(Number);
        return box.length === 4 && box.every(Number.isFinite) && box[2] > 0 && box[3] > 0 ? box[2] / box[3] : 0;
    }

    function parse(source) {
        const root = detachedCaptureSvg(source)?.documentElement;
        if (!root) return null;
        const rules = [];
        for (const style of root.children) {
            if (style.namespaceURI !== ns || style.localName !== "style") continue;
            if (style.hasAttribute("media") || style.children.length ||
                !["", "text/css"].includes(style.getAttribute("type") || "")) return null;
            let css = style.textContent.replace(/\/\*[\s\S]*?\*\//g, "").trim();
            if (css.length > 8192) return null;
            // Exported logos often use flat .st0/.st1 fill classes. Resolve
            // only these simple class selectors. No cascade engine, external
            // stylesheet, nested selector, resource or executable markup.
            while (css) {
                const match = /^\.([\w-]{1,64})\s*\{([^{}]*)\}\s*/.exec(css);
                if (!match || rules.length === 64) return null;
                const values = declarations(match[2], false);
                if (!values) return null;
                rules.push([match[1], values]);
                css = css.slice(match[0].length);
            }
        }
        const safeDoc = document.implementation.createDocument(ns, "svg");
        const used = new Set(), defs = new Set();
        let count = 0, artwork = 0;
        if (!copy(root, safeDoc.documentElement, 0) || !artwork ||
            [...used].some(id => !defs.has(id))) return null;
        return safeDoc.documentElement;

        function declarations(text, isRoot) {
            if (text.length > 2048 || /[@!\\{}&]/.test(text)) return null;
            const values = [];
            for (const entry of text.split(";")) {
                if (!entry.trim()) continue;
                const colon = entry.indexOf(":");
                if (colon < 1 || values.length >= 32) return null;
                const name = entry.slice(0, colon).trim().toLowerCase();
                const value = entry.slice(colon + 1).trim();
                if (name === "display" && ["inline", "block"].includes(value)) continue;
                // This legacy export hint has no effect without a filter.
                if (isRoot && name === "enable-background" && /^(?:accumulate|new(?:\s+-?[\d.]+){0,4})$/.test(value)) continue;
                if (!paints.has(name) || !value ||
                    (name === "fill" && local.test(value) ? false : /url\s*\(/i.test(value))) return null;
                values.push([name, value]);
            }
            return values;
        }

        function copy(src, dest, depth) {
            if (src.namespaceURI !== ns || ++count > 512 || depth > 24) return false;
            const tag = src.localName;
            const gradient = tag === "linearGradient" || tag === "radialGradient";
            for (const a of src.attributes) {
                const {name, value} = a;
                if (a.namespaceURI === "http://www.w3.org/2000/xmlns/" || name.startsWith("aria-") ||
                    ["role", "class", "style"].includes(name) ||
                    (name === "xml:space" && a.namespaceURI === "http://www.w3.org/XML/1998/namespace")) continue;
                if (a.namespaceURI || value.length > MAX_SOURCE || value.includes("&")) return false;
                if (name === "id") {
                    if (gradient && /^[\w.:-]+$/.test(value) && !defs.has(value)) defs.add(value);
                    else if (gradient) return false;
                } else if (geometry.has(name) || (gradientAttrs.has(name) && (gradient || tag === "stop"))) {
                    // Geometric attributes are parsed by the bounded Rust SVG importer.
                } else if (paints.has(name)) {
                    if (name === "fill" && local.test(value)) used.add(value.slice(5, -1));
                    else if (["fill", "stroke", "stop-color"].includes(name) && !color.test(value)) return false;
                } else return false;
                dest.setAttribute(name, value);
            }
            const inline = declarations(src.getAttribute("style") || "", src === root);
            if (!inline) return false;
            const classes = (src.getAttribute("class") || "").trim().split(/\s+/);
            const paint = new Map();
            for (const [name, values] of rules) {
                if (classes.includes(name)) for (const [key, value] of values) paint.set(key, value);
            }
            for (const [key, value] of inline) paint.set(key, value);
            for (const [name, value] of paint) {
                if (name === "fill" && local.test(value)) used.add(value.slice(5, -1));
                else if (["fill", "stroke", "stop-color"].includes(name) && !color.test(value)) return false;
                dest.setAttribute(name, value);
            }
            if (shapes.has(tag)) artwork += 1;
            for (const child of src.children) {
                const childTag = child.localName;
                if (child.namespaceURI === ns && ["title", "desc", "metadata"].includes(childTag)) continue;
                if (src === root && child.namespaceURI === ns && childTag === "style") continue;
                const allowed = gradient ? childTag === "stop" : tag === "defs"
                    ? ["linearGradient", "radialGradient"].includes(childTag)
                    : ["svg", "g"].includes(tag) && (shapes.has(childTag) || ["defs", "g"].includes(childTag));
                if (!allowed || !copy(child, dest.appendChild(safeDoc.createElementNS(ns, childTag)), depth + 1)) {
                    return false;
                }
            }
            return true;
        }
    }
}
