// Runs inside the isolated DOM extractor, before its first tree walk.
// Never inject an SVG into the page or fetch any of its dependencies.
const originalBuildImage = buildImage;
const svgNamespace = "http://www.w3.org/2000/svg";
const svgLengths = {
    rect: ["x", "y", "width", "height", "rx", "ry"],
    circle: ["cx", "cy", "r"],
    ellipse: ["cx", "cy", "rx", "ry"],
    line: ["x1", "x2", "y1", "y2"],
    path: [], polyline: [], polygon: [],
};
const svgStrokeKeys = ["stroke-width", "stroke-opacity", "stroke-linecap", "stroke-linejoin",
    "stroke-miterlimit", "stroke-dasharray", "stroke-dashoffset"];
const svgGradientKeys = ["gradientUnits", "gradientTransform", "x1", "y1", "x2", "y2",
    "cx", "cy", "r", "fx", "fy", "fr", "spreadMethod"];
let svgMarkupBytes = 0;
const linkedSvgCandidates = (globalThis.__openPencilLinkedSvg = new Map());

function captureInlineSvg(root, computed, box) {
    const unsupported = () => { throw new Error("SVG paint requires a browser crop"); };
    const viewport = root.getScreenCTM();
    if (!viewport || viewport.a <= 0 || viewport.d <= 0 ||
        Math.abs(viewport.b) > 1e-6 || Math.abs(viewport.c) > 1e-6 ||
        computed.transform !== "none" || box.width > 16000 || box.height > 16000 ||
        root.getAnimations?.({subtree: true}).some(animation => animation.playState !== "idle")) {
        unsupported();
    }
    for (const side of ["top", "right", "bottom", "left"]) {
        for (const key of [`border-${side}-width`, `padding-${side}`]) {
            if (parseFloat(computed.getPropertyValue(key)) > 0) unsupported();
        }
    }

    const doc = document.implementation.createDocument(svgNamespace, "svg");
    const svg = doc.documentElement;
    // Round as the snapshot's used box does, not as a file drop does.
    const bounds = pageRect(box);
    svg.setAttribute("width", bounds.w);
    svg.setAttribute("height", bounds.h);
    for (const key of ["viewBox", "preserveAspectRatio"]) {
        if (root.hasAttribute(key)) svg.setAttribute(key, root.getAttribute(key));
    }
    const inverse = viewport.inverse();
    const gradients = new Map();
    const usedGradients = new Set();
    let visited = 0;

    const entry = (parent, tag) => {
        const child = doc.createElementNS(svgNamespace, tag);
        parent.append(child);
        return child;
    };
    const flag = (el, style) => {
        if (["clip-path", "mask", "filter", "marker-start", "marker-mid", "marker-end"]
            .some(key => el.hasAttribute(key) && el.getAttribute(key) !== "none" ||
                style.getPropertyValue(key) && style.getPropertyValue(key) !== "none") ||
            ["mask-image", "-webkit-mask-image", "backdrop-filter"].some(key => {
                const value = style.getPropertyValue(key);
                return value && value !== "none";
            }) || style.mixBlendMode !== "normal" || style.isolation === "isolate") {
            unsupported();
        }
    };
    const color = value => {
        if (!/^(none|transparent|#[\da-f]+|rgba?\([\d.% ,/+-]+\))$/i.test(value)) unsupported();
        return value;
    };
    const idReference = value => /^#([\w.:-]+)$/.exec(value)?.[1];
    const paint = (value, allowGradient) => {
        if (!value.startsWith("url(")) return color(value);
        const url = /^url\(["']?(#[\w.:-]+)["']?\)$/.exec(value)?.[1];
        const id = url && idReference(url);
        if (!allowGradient || !id) unsupported();
        usedGradients.add(id);
        return `url(#${id})`;
    };
    const copyGradient = (el, parent) => {
        if (!["linearGradient", "radialGradient"].includes(el.localName) ||
            !el.id || gradients.has(el.id) || document.getElementById(el.id) !== el ||
            !/^[\w.:-]+$/.test(el.id)) unsupported();
        // The vector renderer does not reproduce repeat / reflect or an
        // off-centre radial focus. Keep that paint in the browser instead.
        if (el.hasAttribute("spreadMethod") && el.getAttribute("spreadMethod") !== "pad" ||
            ["fx", "fy", "fr"].some(key => el.hasAttribute(key))) unsupported();
        const copy = entry(parent, el.localName);
        gradients.set(el.id, copy);
        copy.setAttribute("id", el.id);
        for (const key of svgGradientKeys) {
            if (el.hasAttribute(key)) copy.setAttribute(key, el.getAttribute(key));
        }
        const href = el.getAttribute("href") || el.getAttributeNS("http://www.w3.org/1999/xlink", "href");
        if (href) {
            if (!idReference(href)) unsupported();
            copy.setAttribute("href", href);
        }
        for (const stop of el.children) {
            if (++visited > 2048 || stop.localName !== "stop" || stop.children.length) unsupported();
            const cloned = entry(copy, "stop");
            const style = getComputedStyle(stop);
            cloned.setAttribute("offset", stop.getAttribute("offset") || "0");
            cloned.setAttribute("stop-color", color(style.stopColor));
            cloned.setAttribute("stop-opacity", style.stopOpacity);
        }
    };
    const copyDefs = (el, parent) => {
        const defs = entry(parent, "defs");
        for (const child of el.children) {
            if (++visited > 2048) unsupported();
            if (["linearGradient", "radialGradient"].includes(child.localName)) {
                copyGradient(child, defs);
            }
        }
    };
    const walk = (el, parent, depth) => {
        if (++visited > 2048 || depth > 32 || el.namespaceURI !== svgNamespace) unsupported();
        const tag = el.localName;
        if (["title", "desc", "metadata", "style"].includes(tag)) return;
        if (tag === "defs") { copyDefs(el, parent); return; }
        if (["linearGradient", "radialGradient"].includes(tag)) {
            copyGradient(el, entry(parent, "defs"));
            return;
        }
        const style = getComputedStyle(el);
        if (style.display === "none") return;
        flag(el, style);
        if (tag === "g") {
            const group = entry(parent, tag);
            if (style.opacity !== "1") group.setAttribute("opacity", style.opacity);
            for (const child of el.children) walk(child, group, depth + 1);
            return;
        }
        const keys = Object.prototype.hasOwnProperty.call(svgLengths, tag) && svgLengths[tag];
        if (!keys || el.children.length) unsupported();
        if (style.visibility !== "visible") return;
        const fill = paint(style.fill, true);
        const stroke = paint(style.stroke, false);
        if (fill === "none" && stroke === "none") return;
        const screen = el.getScreenCTM();
        if (!screen) unsupported();
        const local = inverse.multiply(screen);
        const matrix = [local.a, local.b, local.c, local.d, local.e, local.f];
        if (!matrix.every(Number.isFinite)) unsupported();
        if (stroke !== "none") {
            // Editable stroke width is uniform. Non-uniform scaling and
            // vector-effect need a browser paint capture.
            const sx = Math.hypot(screen.a, screen.b);
            const sy = Math.hypot(screen.c, screen.d);
            if (Math.abs(sx - sy) > 1e-6 ||
                Math.abs(screen.a * screen.c + screen.b * screen.d) > 1e-6 ||
                style.getPropertyValue("vector-effect") !== "none" ||
                !["", "normal"].includes(style.getPropertyValue("paint-order")) ||
                !["miter", "round", "bevel"].includes(style.strokeLinejoin)) unsupported();
        }
        const copy = entry(parent, tag);
        copy.setAttribute("transform", `matrix(${matrix.join(" ")})`);
        copy.setAttribute("fill", fill);
        if (stroke !== "none") {
            copy.setAttribute("stroke", stroke);
            for (const key of svgStrokeKeys) copy.setAttribute(key, style.getPropertyValue(key));
        }
        for (const key of ["fill-opacity", "fill-rule", "opacity"]) {
            copy.setAttribute(key, style.getPropertyValue(key));
        }
        for (const key of keys) {
            const css = style.getPropertyValue(key);
            if ((key === "rx" || key === "ry") && tag === "rect" &&
                !el.hasAttribute(key) && (!css || css === "auto")) continue;
            const value = css.endsWith("px") ? parseFloat(css) : el[key]?.animVal?.value;
            if (!Number.isFinite(value)) unsupported();
            copy.setAttribute(key, value);
        }
        if (tag === "path") {
            const d = /^path\("([^"\\]+)"\)$/.exec(style.getPropertyValue("d"))?.[1] || el.getAttribute("d");
            if (!d) unsupported();
            copy.setAttribute("d", d);
        } else if (tag === "polyline" || tag === "polygon") {
            const points = el.getAttribute("points");
            if (!points) unsupported();
            copy.setAttribute("points", points);
        }
    };
    flag(root, computed);
    for (const child of root.children) walk(child, svg, 0);
    for (const id of usedGradients) {
        let next = id, depth = 0;
        while (next) {
            const gradient = gradients.get(next);
            if (!gradient || ++depth > 16) unsupported();
            const href = gradient.getAttribute("href");
            if (!href && !gradient.children.length) unsupported();
            next = href && idReference(href);
        }
    }
    const markup = new XMLSerializer().serializeToString(svg);
    if (markup.length > 96 * 1024 || svgMarkupBytes + markup.length > 4 * 1024 * 1024) unsupported();
    svgMarkupBytes += markup.length;
    return markup;
}

buildImage = function (element, computed, box) {
    const tag = tagOf(element);
    if (tag !== "svg") {
        const result = originalBuildImage(element, computed, box);
        const source = tag === "img" && element.currentSrc;
        if (result && source && element.complete && element.naturalWidth > 0 &&
            (/^data:image\/svg\+xml[;,]/i.test(source) || /\.svg(?:[?#]|$)/i.test(source)) &&
            linkedSvgCandidates.size < 96 && computed.transform === "none") {
            // The resource addresses stay with the live guest. Only the
            // inert, validated vector result can be sent to the editor.
            const key = linkedSvgCandidates.size + 1;
            linkedSvgCandidates.set(key, {
                source, w: element.naturalWidth, h: element.naturalHeight
            });
            result.linkedSvg = key;
        }
        return result;
    }
    if (!takeNode()) return null;
    const node = { kind: "image", tag: "svg", rect: pageRect(box), styles: elementStyles(computed) };
    try {
        node.svgMarkup = captureInlineSvg(element, computed, box);
        node.svgClip = computed.overflow !== "visible";
        node.svgCapture = "vector";
    } catch (_) {
        node.svgCapture = "raster";
    }
    return node;
};
