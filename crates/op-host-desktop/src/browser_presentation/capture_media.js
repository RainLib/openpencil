// Keep resource addresses in the private guest. Only an indexed, already
// displayed resource can be resolved; the snapshot wire contains PNG only.
const browserMedia = (globalThis.__openPencilBrowserMedia = new Map());
function rememberBrowserMedia(node, candidate) {
    if (browserMedia.size >= 240 || node.rect.w <= 0 || node.rect.h <= 0) return;
    const key = browserMedia.size + 1;
    browserMedia.set(key, candidate);
    node.mediaCapture = key;
}

function guestMediaUrl(source) {
    try {
        const url = new URL(source, document.baseURI);
        if (/^https?:$/.test(url.protocol) && !url.username && !url.password && !url.hash) return url;
    } catch (_) { /* Invalid or unsupported source. */ }
    return null;
}

const buildBrowserMediaImage = buildImage;
buildImage = function (element, computed, box) {
    const node = buildBrowserMediaImage(element, computed, box);
    if (node?.tag === "img" && node.tainted && element.complete && element.naturalWidth > 0 &&
        element.naturalHeight > 0 && element.naturalWidth * element.naturalHeight <= 16_000_000) {
        const url = guestMediaUrl(element.currentSrc);
        if (url) rememberBrowserMedia(node, {kind: "image", source: url.href,
            w: element.naturalWidth, h: element.naturalHeight});
    }
    return node;
};

const buildWithoutCssImage = buildElement;
buildElement = function (element) {
    const node = buildWithoutCssImage(element);
    if (node?.kind !== "element" || node.children?.length || !node.styles?.["background-image"]) return node;
    // A leaf with exactly one no-repeat image has a self-contained paint
    // area. Cropping a CSS sprite to its used box keeps all adjacent tiles
    // out of the layer, even when its image is hundreds of percent wide.
    const style = getComputedStyle(element);
    const value = /^url\("([^"\\\n]+)"\)$/.exec(style.backgroundImage)?.[1];
    if (!value || !/^no-repeat(?: no-repeat)?$/.test(style.backgroundRepeat) ||
        style.backgroundAttachment !== "scroll" || style.backgroundColor !== "rgba(0, 0, 0, 0)" ||
        style.boxShadow !== "none" || style.clipPath !== "none" ||
        (style.maskImage || style.webkitMaskImage || "none") !== "none" ||
        ["top", "right", "bottom", "left"].some(side =>
            parseFloat(style.getPropertyValue(`padding-${side}`)) > 0 ||
            parseFloat(style.getPropertyValue(`border-${side}-width`)) > 0)) return node;
    const url = guestMediaUrl(value);
    if (url?.origin !== location.origin ||
        !performance.getEntriesByName(url.href, "resource").some(entry => entry.initiatorType === "css")) return node;
    const filters = style.filter === "none" ? [] : [...style.filter.matchAll(/(grayscale|brightness)\(([\d.]+)(%)?\)/g)];
    if (style.filter !== "none" && filters.map(match => match[0]).join(" ") !== style.filter) return node;
    const size = style.backgroundSize.split(/\s+/);
    const position = [style.backgroundPositionX, style.backgroundPositionY];
    const scale = browserUniformScale(element);
    if (scale === null) return node;
    rememberBrowserMedia(node, {kind: "background", source: url.href, size, position, scale,
        filters: filters.map(([, name, amount, percent]) => [name, Number(amount) / (percent ? 100 : 1)])});
    return node;
};
