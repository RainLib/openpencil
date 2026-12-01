// In the extractor's closure, use the normal geometry, SVG and image paths
// while the scroll-activated subtree is mounted. A WeakMap keeps that paint
// attached to the original DOM anchor, not to a selector or an index that
// could name a different box after the page updates.
const sampledBrowserMounts = new WeakMap();
const buildBrowserBoxWithoutMounts = buildElement;
let sampledMountNodes = 0, sampledMountImages = 0, recordingBrowserMount = false;

function recordBrowserMount(anchor) {
    const nodes = nodeCount, imageBytes = embeddedImageBytes;
    const nodeLimit = MAX_NODES, imageLimit = MAX_IMAGE_DATA_BYTES;
    const alreadyTruncated = truncated;
    if (alreadyTruncated || sampledMountNodes >= 4000) return "limit";
    let sample;
    recordingBrowserMount = true;
    try {
        MAX_NODES = Math.min(nodeLimit, nodes + 4000 - sampledMountNodes);
        MAX_IMAGE_DATA_BYTES = Math.min(imageLimit, imageBytes + 4 * 1024 * 1024 - sampledMountImages);
        sample = buildBrowserBoxWithoutMounts(anchor);
        if (truncated) return "limit";
    } finally {
        MAX_NODES = nodeLimit;
        MAX_IMAGE_DATA_BYTES = imageLimit;
        truncated = alreadyTruncated;
        recordingBrowserMount = false;
        sampledMountNodes += nodeCount - nodes;
        sampledMountImages += embeddedImageBytes - imageBytes;
    }
    if (!sample?.children?.length) return "empty";
    sampledBrowserMounts.set(anchor, sample);
    return "saved";
}

buildElement = function (element) {
    const node = buildBrowserBoxWithoutMounts(element);
    const sample = !recordingBrowserMount && sampledBrowserMounts.get(element);
    // The live page is authoritative when it still has children, including
    // when it replaced this branch with a new screen or deliberately hid it.
    if (!sample || element.firstElementChild || element.textContent.trim()) return node;
    if (!node || Math.abs(node.rect.w - sample.rect.w) > 1 ||
        Math.abs(node.rect.h - sample.rect.h) > 1) {
        // Without a stable layout box the old children could overlap other
        // sections. Report a partial import rather than inventing geometry.
        browserMountPaintIncomplete = true;
        return node;
    }
    const dx = node.rect.x - sample.rect.x, dy = node.rect.y - sample.rect.y;
    const pending = [sample];
    let incomplete = false;
    while (pending.length) {
        const part = pending.pop();
        part.rect.x += dx;
        part.rect.y += dy;
        if (part.svgCapture === "raster") {
            // A live crop cannot paint a box that no longer exists. Do not
            // mistake the pixels behind the unmounted SVG for that SVG.
            delete part.svgCapture;
            part.src = GRAY_PLACEHOLDER;
            part.tainted = true;
            incomplete = true;
        }
        // Fixed UI belongs to the browser viewport, not the saved section.
        if (part.children) {
            part.children = part.children.filter(child => child.styles?.position !== "fixed");
            pending.push(...part.children);
        }
    }
    if (incomplete) browserMountPaintIncomplete = true;
    return sample;
};

let browserMountPaintIncomplete = false;
