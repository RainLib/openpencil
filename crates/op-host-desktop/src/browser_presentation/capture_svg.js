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

function captureInlineSvg(root, computed, box, raster = false) {
    const unsupported = () => { throw new Error("SVG paint requires a browser crop"); };
    // WebKit can return the legacy SVGMatrix without DOMMatrix.is2D.
    const screenMatrix = el => {
        const screen = el.getScreenCTM();
        if (!screen || screen.is2D === false) unsupported();
        return new DOMMatrix([screen.a, screen.b, screen.c, screen.d, screen.e, screen.f]);
    };
    const viewport = screenMatrix(root);
    const animations = root.getAnimations?.({subtree: true}) || [];
    // Static image import can freeze compatible stroke animations at the
    // current computed paint. Geometry, custom properties and external
    // effects still belong to the guest compositor.
    const strokeAnimationKeys = new Set(["offset", "computedOffset", "easing", "composite",
        "strokeDasharray", "strokeDashoffset", "opacity", "strokeOpacity"]);
    if (!viewport || viewport.a <= 0 || viewport.d <= 0 ||
        Math.abs(viewport.b) > 1e-6 || Math.abs(viewport.c) > 1e-6 ||
        computed.transform !== "none" || box.width > 16000 || box.height > 16000 ||
        animations.length > 128 || animations.some(animation => animation.playState !== "idle" &&
            (!raster || !animation.effect || animation.effect.target === root || animation.effect.pseudoElement ||
             !animation.effect.getKeyframes().every(frame => Object.keys(frame).every(key => strokeAnimationKeys.has(key)))))) {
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
    const viewBox = svgViewBox(root, unsupported);
    const userSize = viewBox ? {w: viewBox.width, h: viewBox.height} :
        {w: box.width / viewport.a, h: box.height / viewport.d};
    const gradients = new Map();
    const usedGradients = new Set();
    const activeUses = new Set();
    let visited = 0;
    let colorContext;

    const entry = (parent, tag) => {
        const child = doc.createElementNS(svgNamespace, tag);
        parent.append(child);
        return child;
    };
    // Whole-SVG CSS Gaussian filters are preserved on the authored outer
    // layer, not in the normalized artwork. Filters inside the SVG, paint
    // URLs, and other filter functions still require a compositor crop.
    const rootFilter = value => {
        if (!value || value === "none" || value.length > 512) return false;
        const parts = [...value.matchAll(/([a-z-]+)\(((?:[^()]|\([^()]*\))*)\)/g)];
        return parts.length > 0 && parts.length <= 8 &&
            parts.map(match => match[0]).join(" ") === value &&
            parts.every(match => match[1] === "blur" || match[1] === "drop-shadow");
    };
    const flag = (el, style, allowEffect) => {
        const active = key => el.hasAttribute(key) && el.getAttribute(key) !== "none" ||
            style.getPropertyValue(key) && style.getPropertyValue(key) !== "none";
        if ((active("filter") && !(el === root && rootFilter(style.getPropertyValue("filter")))) ||
            ["marker-start", "marker-mid", "marker-end"].some(active) ||
            ["backdrop-filter", "translate", "rotate", "scale"].some(key => {
                const value = style.getPropertyValue(key);
                return value && value !== "none";
            }) || !["", "normal"].includes(style.getPropertyValue("mix-blend-mode")) ||
            style.getPropertyValue("isolation") === "isolate" || (!allowEffect && effectOf(el, style))) {
            unsupported();
        }
    };
    const color = value => {
        if (/^(none|transparent|#[\da-f]+|rgba?\([\d.% ,/+-]+\))$/i.test(value)) return value;
        const wide = /^(?:oklab|oklch|lab|lch|color)\([a-z\d.% ,/+-]+\)$/i.test(value);
        if ((!wide && !/^[a-z]+$/i.test(value)) || /^currentcolor$/i.test(value) ||
            value.length > 256 || !CSS.supports("color", value)) unsupported();
        if (!colorContext) {
            const pixel = document.createElement("canvas");
            pixel.width = pixel.height = 1;
            colorContext = pixel.getContext("2d");
        }
        if (!colorContext) unsupported();
        colorContext.fillStyle = value;
        if (wide) {
            // Color 4 only. Resolve the browser's sRGB paint into ordinary
            // SVG attributes; sample a color, not the DOM or its artwork.
            colorContext.clearRect(0, 0, 1, 1);
            colorContext.fillRect(0, 0, 1, 1);
            const [r, g, b, a] = colorContext.getImageData(0, 0, 1, 1).data;
            return `rgba(${r},${g},${b},${a / 255})`;
        }
        return colorContext.fillStyle;
    };
    const paint = (value, el, allowGradient) => {
        if (!value.startsWith("url(")) return color(value);
        // WebKit may resolve fragment paint from a remote use against the
        // outer page rather than the sprite. Preserve the actual guest paint.
        if (el.ownerDocument !== document) unsupported();
        const id = localSvgPaintReference(value, el);
        if (!allowGradient || !id) unsupported();
        usedGradients.add(id);
        return `url(#${id})`;
    };
    const copyGradient = (el, parent) => {
        if (!el || !["linearGradient", "radialGradient"].includes(el.localName) ||
            !el.id || gradients.has(el.id) || svgReferenceTarget(root, el.id) !== el ||
            !/^[\w.:-]+$/.test(el.id) || el.getAnimations?.().some(a => a.playState !== "idle")) unsupported();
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
        const href = el.getAttribute("href") ?? el.getAttributeNS(svgRefXlink, "href");
        if (href) {
            const id = localSvgReference(href, el);
            if (!id) unsupported();
            copy.setAttribute("href", `#${id}`);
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
    const localMatrix = el => inverse.multiply(screenMatrix(el));
    const matrixAttribute = (node, matrix) => {
        const numbers = [matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f];
        if (!matrix.is2D || !numbers.every(n => Number.isFinite(n) && Math.abs(n) <= 1e8)) unsupported();
        node.setAttribute("transform", `matrix(${numbers.join(" ")})`);
    };
    const group = (parent, style) => {
        const g = entry(parent, "g");
        const opacity = style.getPropertyValue("opacity");
        if (opacity && opacity !== "1") g.setAttribute("opacity", opacity);
        return g;
    };
    const scope = (parent, mode) => {
        const container = entry(parent, "g");
        container.setAttribute("data-op-svg-mask", mode);
        return {ink: entry(container, "g"), stencil: entry(container, "g")};
    };
    const clipRegion = (parent, region, matrix) => {
        const {ink, stencil} = scope(parent, "clip");
        const mask = entry(stencil, "rect");
        matrixAttribute(mask, matrix);
        mask.setAttribute("fill", "#fff");
        for (const [key, value] of [["x", region.x], ["y", region.y], ["width", region.w], ["height", region.h]]) {
            if (!Number.isFinite(value)) unsupported();
            mask.setAttribute(key, value);
        }
        return ink;
    };
    const instanceStroke = (key, value, size) => {
        const basis = Math.hypot(size.w, size.h) / Math.SQRT2;
        if (key === "stroke-width" || key === "stroke-dashoffset") {
            // Percent strokes belong to the instance viewport, not the
            // outer SVG viewport that will hold the rebuilt path.
            return svgRefLength(value, basis, key === "stroke-width" ? 1 : 0, unsupported);
        }
        if (key === "stroke-dasharray" && value !== "none") {
            const lengths = value.trim().split(/\s*,\s*|\s+/);
            if (lengths.length > 128 || lengths.some(length => !length)) unsupported();
            return lengths.map(length => svgRefLength(length, basis, 0, unsupported)).join(" ");
        }
        return value;
    };
    const emit = (el, parent, style, matrix, reference, clipPaint, size) => {
        const tag = el.localName;
        const read = key => style.getPropertyValue(key);
        const keys = Object.prototype.hasOwnProperty.call(svgLengths, tag) && svgLengths[tag];
        if (!keys || el.children.length) unsupported();
        if (read("visibility") !== "visible") return;
        const fill = clipPaint ? "#fff" : paint(read("fill"), el, true);
        const stroke = clipPaint ? "none" : paint(read("stroke"), el, raster);
        if (fill === "none" && stroke === "none") return;
        if (stroke !== "none") {
            const screen = viewport.multiply(matrix);
            // Editable stroke width is uniform. Non-uniform scaling and
            // vector-effect need a browser paint capture.
            const sx = Math.hypot(screen.a, screen.b);
            const sy = Math.hypot(screen.c, screen.d);
            if ((!raster && (Math.abs(sx - sy) > 1e-6 ||
                Math.abs(screen.a * screen.c + screen.b * screen.d) > 1e-6)) ||
                !["", "none", ...(raster ? ["non-scaling-stroke"] : [])].includes(read("vector-effect")) ||
                !["", "normal"].includes(read("paint-order")) ||
                !["miter", "round", "bevel"].includes(read("stroke-linejoin"))) unsupported();
        }
        const copy = entry(parent, tag);
        matrixAttribute(copy, matrix);
        copy.setAttribute("fill", fill);
        if (stroke !== "none") {
            copy.setAttribute("stroke", stroke);
            if (raster && read("vector-effect") === "non-scaling-stroke") copy.setAttribute("vector-effect", "non-scaling-stroke");
            if (el.hasAttribute("pathLength")) {
                const length = el.getAttribute("pathLength");
                if (!raster || !/^(?:\d+\.?\d*|\.\d+)$/.test(length) || !(Number(length) > 0)) unsupported();
                copy.setAttribute("pathLength", length);
            }
            for (const key of svgStrokeKeys) {
                copy.setAttribute(key, reference ? instanceStroke(key, read(key), size) : read(key));
            }
        }
        if (clipPaint) {
            copy.setAttribute("fill-rule", read("clip-rule"));
        } else {
            for (const key of ["fill-opacity", "fill-rule", "opacity"]) copy.setAttribute(key, read(key));
        }
        for (const key of keys) {
            const css = read(key);
            if ((key === "rx" || key === "ry") && tag === "rect" &&
                !el.hasAttribute(key) && (!css || css === "auto")) continue;
            const horizontal = /^(?:[cx]*x[12]?|width|rx)$/.test(key);
            const basis = key === "r" ? Math.hypot(size.w, size.h) / Math.SQRT2 : horizontal ? size.w : size.h;
            const value = reference ? svgRefLength(css || el.getAttribute(key), basis, 0, unsupported) :
                css.endsWith("px") ? parseFloat(css) : el[key]?.animVal?.value;
            if (!Number.isFinite(value)) unsupported();
            copy.setAttribute(key, value);
        }
        if (tag === "path") {
            const d = /^path\("([^"\\]+)"\)$/.exec(read("d"))?.[1] || el.getAttribute("d");
            if (!d) unsupported();
            copy.setAttribute("d", d);
        } else if (tag === "polyline" || tag === "polygon") {
            const points = el.getAttribute("points");
            if (!points) unsupported();
            copy.setAttribute("points", points);
        }
    };
    const effectOf = (el, style) => {
        const raw = key => style.getPropertyValue(key) || el.getAttribute(key) || "none";
        const clip = raw("clip-path");
        const mask = raw("mask-image") === "none" ? raw("mask") : raw("mask-image");
        if (clip === "none" && mask === "none") return null;
        if (clip !== "none" && mask !== "none") unsupported();
        const clipping = clip !== "none";
        const target = svgReferenceTarget(el, localSvgPaintReference(clipping ? clip : mask, el));
        if (!target || target.localName !== (clipping ? "clipPath" : "mask") ||
            target.getAnimations?.({subtree: true}).some(a => a.playState !== "idle")) unsupported();
        if (clipping) return {target, mode: "clip"};
        const defaults = {"mask-position": ["0% 0%", "0px 0px"], "mask-size": ["auto", "auto auto"],
            "mask-repeat": ["repeat"], "mask-origin": ["border-box"], "mask-clip": ["border-box"],
            "mask-composite": ["add"]};
        if (Object.entries(defaults).some(([key, allowed]) => {
            const value = style.getPropertyValue(key);
            return value && !allowed.includes(value);
        })) unsupported();
        const mode = raw("mask-mode");
        const resolved = ["none", "match-source"].includes(mode) ?
            getComputedStyle(target).getPropertyValue("mask-type") || "luminance" : mode;
        if (!["alpha", "luminance"].includes(resolved)) unsupported();
        return {target, mode: resolved};
    };
    const effectScope = (el, parent, effect, matrix, depth) => {
        if (!effect) return parent;
        // The editable path uses internal stencil tags. Those are not
        // browser SVG; leave masked artwork to the existing guest crop.
        if (raster) unsupported();
        const {target, mode} = effect;
        const bbox = el.getBBox();
        const {x, y, width: w, height: h} = bbox;
        if (![x, y, w, h].every(Number.isFinite)) unsupported();
        const objectBox = new DOMMatrix().translate(x, y).scale(w, h);
        const modeUnits = target.getAttribute(mode === "clip" ? "clipPathUnits" : "maskContentUnits") || "userSpaceOnUse";
        if (!["userSpaceOnUse", "objectBoundingBox"].includes(modeUnits)) unsupported();
        const contentMatrix = modeUnits === "objectBoundingBox" ? matrix.multiply(objectBox) : matrix;
        const size = modeUnits === "objectBoundingBox" ? {w: 1, h: 1} : userSize;
        const slots = scope(parent, mode);
        let stencil = slots.stencil;
        if (mode !== "clip") {
            const units = target.getAttribute("maskUnits") || "objectBoundingBox";
            if (!["userSpaceOnUse", "objectBoundingBox"].includes(units)) unsupported();
            const fromBox = units === "objectBoundingBox";
            if ((fromBox || modeUnits === "objectBoundingBox") && (w <= 0 || h <= 0)) unsupported();
            const basis = fromBox ? {w: 1, h: 1} : userSize;
            const length = (key, axis, fallback) => svgRefLength(target.getAttribute(key) || fallback, basis[axis], 0, unsupported);
            const rect = {x: length("x", "w", "-10%"), y: length("y", "h", "-10%"),
                w: length("width", "w", "120%"), h: length("height", "h", "120%")};
            if (rect.w <= 0 || rect.h <= 0) unsupported();
            stencil = clipRegion(stencil, rect, fromBox ? matrix.multiply(objectBox) : matrix);
        } else if (modeUnits === "objectBoundingBox" && (w <= 0 || h <= 0)) unsupported();
        const style = getComputedStyle(target);
        flag(target, style, false);
        if (mode === "luminance" && !["", "auto", "srgb"].includes(
            style.getPropertyValue("color-interpolation").toLowerCase())) unsupported();
        const world = contentMatrix.multiply(svgReferenceTransform(target, style, unsupported));
        for (const child of target.children) walkRef(child, stencil, world, size, depth + 1, null, mode === "clip");
        return slots.ink;
    };
    const skip = tag => ["title", "desc", "metadata", "style", "defs", "symbol", "linearGradient", "radialGradient"].includes(tag);
    const validate = (el, depth) => {
        if (++visited > 2048 || depth > 32 || el.namespaceURI !== svgNamespace) unsupported();
    };
    const expandUse = (el, parent, matrix, size, depth, style, clipPaint) => {
        const target = svgUseTarget(el);
        if (!target || activeUses.has(target) || !["g", "svg", "symbol", "use", ...Object.keys(svgLengths)].includes(target.localName) ||
            activeUses.size >= 12 || el.children.length) unsupported();
        activeUses.add(target);
        try {
            const styleOfTarget = svgInstanceStyle(target, style, unsupported);
            let destination = clipPaint ? parent : group(parent, style);
            if (["svg", "symbol"].includes(target.localName)) {
                validate(target, depth + 1);
                const projected = svgUseViewport(target, style, styleOfTarget, size, unsupported);
                if (projected.box.w <= 0 || projected.box.h <= 0 || styleOfTarget.getPropertyValue("display") === "none") return;
                flag(target, styleOfTarget, false);
                const world = matrix.multiply(svgReferenceTransform(target, styleOfTarget, unsupported));
                if (styleOfTarget.getPropertyValue("overflow") !== "visible") {
                    destination = clipRegion(destination, projected.box, world);
                }
                if (!clipPaint) destination = group(destination, styleOfTarget);
                for (const child of target.children) walkRef(child, destination, world.multiply(projected.viewport),
                    projected.size, depth + 2, styleOfTarget, clipPaint);
            } else {
                walkRef(target, destination, matrix, size, depth + 1, style, clipPaint, styleOfTarget);
            }
        } finally { activeUses.delete(target); }
    };
    const walkRef = (el, parent, world, size, depth, inherited, clipPaint, resolved) => {
        validate(el, depth);
        const tag = el.localName;
        if (skip(tag)) return;
        const style = resolved || (inherited ? svgInstanceStyle(el, inherited, unsupported) : getComputedStyle(el));
        if (style.getPropertyValue("display") === "none") return;
        flag(el, style, false);
        let matrix = world.multiply(svgReferenceTransform(el, style, unsupported));
        if (tag === "use") {
            matrix = matrix.translate(...svgUseLocation(style, size, unsupported));
            expandUse(el, parent, matrix, size, depth, style, clipPaint);
        } else if (tag === "g" && !clipPaint) {
            const dest = group(parent, style);
            for (const child of el.children) walkRef(child, dest, matrix, size, depth + 1, inherited ? style : null, false);
        } else emit(el, parent, style, matrix, true, clipPaint, size);
    };
    const walk = (el, parent, depth) => {
        validate(el, depth);
        const tag = el.localName;
        if (skip(tag)) return;
        const style = getComputedStyle(el);
        if (style.display === "none") return;
        flag(el, style, true);
        const effect = effectOf(el, style);
        // WebKit's use CTM omits the SVG-specific x/y translation.
        if (tag === "use") {
            // The used box already includes x/y. Effects on the instance
            // host need a separate coordinate space from its copied artwork.
            if (effect) unsupported();
            const matrix = localMatrix(el).translate(...svgUseLocation(style, userSize, unsupported));
            expandUse(el, parent, matrix, userSize, depth, style, false);
        } else if (tag === "g") {
            const destination = effect ? effectScope(el, parent, effect, localMatrix(el), depth) : parent;
            const transformed = group(destination, style);
            for (const child of el.children) walk(child, transformed, depth + 1);
        } else {
            const matrix = localMatrix(el);
            emit(el, effectScope(el, parent, effect, matrix, depth), style, matrix, false, false, userSize);
        }
    };
    flag(root, computed, true);
    const output = effectScope(root, svg, effectOf(root, computed), new DOMMatrix(), 0);
    for (const child of root.children) walk(child, output, 0);
    // If either lane has no geometry (for example a hidden clip's only
    // shape), use the browser's paint rather than sending a broken scope.
    const hasGeometry = node => Object.hasOwn(svgLengths, node.localName) ||
        Array.from(node.children).some(hasGeometry);
    for (const container of svg.querySelectorAll("[data-op-svg-mask]")) {
        if (!Array.from(container.children).every(hasGeometry)) unsupported();
    }
    const defs = usedGradients.size ? entry(svg, "defs") : null;
    for (const id of usedGradients) {
        let next = id, depth = 0;
        while (next) {
            if (!gradients.has(next)) copyGradient(svgReferenceTarget(root, next), defs);
            const gradient = gradients.get(next);
            if (!gradient || ++depth > 16) unsupported();
            const href = gradient.getAttribute("href");
            if (!href && !gradient.children.length) unsupported();
            next = href && href.slice(1);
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
        // Prefer a transparent image of the SVG itself. Native PDF
        // flattening can include the page behind the SVG and mispaint
        // animated gradient strokes; keep the PDF as last resort.
        try {
            const markup = captureInlineSvg(element, computed, box, true);
            rememberBrowserMedia(node, {kind: "svg", markup});
        } catch (_) { /* Arbitrary SVG effects require the guest crop. */ }
    }
    return node;
};
