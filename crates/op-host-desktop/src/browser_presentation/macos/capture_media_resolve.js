// Materialize passive media in the same guest. Re-reads use the browser's
// normal CORS and the navigation's CSP gate, never host networking.
async function resolveBrowserMedia(snapshotJSON, allowRefetch, maxSnapshotBytes) {
    const candidates = globalThis.__openPencilBrowserMedia;
    delete globalThis.__openPencilBrowserMedia;
    if (!candidates?.size) return snapshotJSON;
    const snapshot = JSON.parse(snapshotJSON);
    const queue = [], stack = [snapshot.root];
    while (stack.length) {
        const node = stack.pop();
        const source = candidates.get(node.mediaCapture);
        delete node.mediaCapture;
        if (source && node.svgCapture !== "vector") queue.push({node, source});
        if (node.children) for (let i = node.children.length - 1; i >= 0; --i) stack.push(node.children[i]);
    }
    const canRead = captureRefetchAllowed(allowRefetch) && typeof createImageBitmap === "function";
    const abort = new AbortController();
    const deadline = setTimeout(() => abort.abort(), 1800);
    const images = new Map();
    const limit = 1024 * 1024;
    let inputBytes = 8 * limit;
    let decodedPixels = 12_000_000;
    let outputBytes = Math.min(4 * limit, maxSnapshotBytes - snapshotJSON.length);
    let outputPixels = 4_000_000;
    let next = 0;
    try {
        await Promise.all(Array.from({length: 4}, async () => {
            while (next < queue.length && !abort.signal.aborted && outputBytes > 0) {
                const {node, source} = queue[next++];
                try { await install(node, source); } catch (_) { /* Preserve the original fallback. */ }
            }
        }));
        return JSON.stringify(snapshot);
    } finally {
        clearTimeout(deadline);
        abort.abort();
        for (const image of images.values()) image.then(bitmap => bitmap?.close());
    }

    async function read(source) {
        const raster = /^image\/(?:png|jpeg|webp|avif|gif)(?:\s*;|$)/i;
        const response = await fetch(source, {mode: "cors", credentials: "omit", redirect: "error",
            cache: "force-cache", referrerPolicy: "no-referrer", signal: abort.signal});
        const mime = response.headers.get("Content-Type") || "";
        if (!response.ok || !response.body || !raster.test(mime) ||
            Number(response.headers.get("Content-Length")) > limit) {
            response.body?.cancel().catch(() => {});
            return null;
        }
        const reader = response.body.getReader();
        try {
            const chunks = [];
            let size = 0;
            for (;;) {
                const {value, done} = await reader.read();
                if (done) break;
                size += value.byteLength;
                inputBytes -= value.byteLength;
                if (size > limit || inputBytes < 0) return null;
                chunks.push(value);
            }
            if (abort.signal.aborted) return null;
            const bitmap = await createImageBitmap(new Blob(chunks, {type: mime}));
            const pixels = bitmap.width * bitmap.height;
            if (bitmap.width > 4096 || bitmap.height > 4096 || pixels > decodedPixels) {
                bitmap.close();
                return null;
            }
            decodedPixels -= pixels;
            return bitmap;
        } finally {
            reader.cancel().catch(() => {});
            reader.releaseLock();
        }
    }

    async function svgBitmap(source) {
        const image = new Image();
        image.src = "data:image/svg+xml," + encodeURIComponent(source);
        // Only normalized, resource-free SVG gets here. Do not allow a UA
        // that cannot decode it to hold the real page import open.
        let timer;
        try {
            return await Promise.race([image.decode().then(() => image),
                new Promise(resolve => { timer = setTimeout(() => resolve(null), 350); })]);
        } finally { clearTimeout(timer); }
    }

    async function install(node, source) {
        let image;
        const isolatedSvg = source.kind === "svg";
        if (isolatedSvg) image = await svgBitmap(source.markup);
        else {
            if (!canRead) return;
            if (!images.has(source.source)) {
                if (images.size >= 48 || inputBytes <= 0) return;
                images.set(source.source, read(source.source).catch(() => null));
            }
            image = await images.get(source.source);
        }
        if (!image || abort.signal.aborted) return;
        const w = node.rect.w, h = node.rect.h;
        let width = w, height = h, dest = [0, 0, w, h];
        if (source.kind === "background") {
            dest = cssSpriteRect(source, image, w, h);
            if (!dest) return;
        } else if (!isolatedSvg) {
            if (image.width !== source.w || image.height !== source.h) return;
            const scale = Math.min(1, Math.max(2 * w / image.width, 2 * h / image.height));
            width = image.width * scale;
            height = image.height * scale;
            dest = [0, 0, width, height];
        }
        const scale = Math.min(source.kind === "image" ? 1 : 2, 2048 / Math.max(width, height));
        const pixels = Math.max(1, Math.ceil(width * scale)) * Math.max(1, Math.ceil(height * scale));
        if (!Number.isFinite(pixels) || pixels > outputPixels) return;
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.ceil(width * scale));
        canvas.height = Math.max(1, Math.ceil(height * scale));
        const context = canvas.getContext("2d");
        if (!context) return;
        context.scale(canvas.width / width, canvas.height / height);
        context.drawImage(image, ...dest);
        if (source.filters?.length) applyMediaColorFilters(context, canvas, source.filters);
        const png = canvas.toDataURL("image/png");
        if (!png.startsWith("data:image/png;base64,") || png.length + 128 > outputBytes) return;
        outputBytes -= png.length + 128;
        outputPixels -= pixels;
        node.src = png;
        delete node.tainted;
        if (isolatedSvg) node.svgCapture = "isolated-raster";
        if (source.kind === "background") {
            node.kind = "image";
            node.tag = "img";
            delete node.children;
            delete node.styles?.filter;
        }
    }
}

function cssSpriteRect(source, image, w, h) {
    const length = (raw, basis) => {
        const m = /^(-?(?:\d*\.)?\d+)(px|%)$/.exec(raw);
        if (!m) return NaN;
        return m[2] === "%" ? Number(m[1]) * basis / 100 : Number(m[1]) * source.scale;
    };
    let width, height;
    const [sx, sy = "auto", ...rest] = source.size;
    if (rest.length) return null;
    if (sx === "cover" || sx === "contain") {
        const scale = (sx === "cover" ? Math.max : Math.min)(w / image.width, h / image.height);
        width = image.width * scale;
        height = image.height * scale;
    } else if (sx === "auto" && sy === "auto") {
        width = image.width * source.scale;
        height = image.height * source.scale;
    } else {
        width = length(sx, w);
        height = length(sy, h);
        if (sx === "auto") width = height * image.width / image.height;
        if (sy === "auto") height = width * image.height / image.width;
    }
    const x = length(source.position[0], w - width);
    const y = length(source.position[1], h - height);
    return width > 0 && height > 0 && [x, y, width, height].every(v => Number.isFinite(v) && Math.abs(v) < 32768)
        ? [x, y, width, height] : null;
}

function applyMediaColorFilters(context, canvas, filters) {
    const image = context.getImageData(0, 0, canvas.width, canvas.height);
    const buffer = image.data;
    for (const [filter, value] of filters) {
        for (let i = 0; i < buffer.length; i += 4) {
            const luma = buffer[i] * 0.2126 + buffer[i+1] * 0.7152 + buffer[i+2] * 0.0722;
            for (let c = 0; c < 3; ++c) {
                const original = buffer[i+c];
                const amount = Math.min(1, value);
                buffer[i+c] = filter === "grayscale" ? original + (luma - original) * amount : original * value;
            }
        }
    }
    context.putImageData(image, 0, 0);
}
