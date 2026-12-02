// Bounded re-reads of SVG assets that have already painted in the guest.
// Both sprite references and SVG image promotion use the same policy.
const CAPTURE_SVG_MAX_BYTES = 96 * 1024;
const CAPTURE_SVG_NAMESPACE = "http://www.w3.org/2000/svg";

function captureRefetchAllowed(allowRefetch) {
    const meta = document.querySelectorAll('meta[http-equiv="content-security-policy" i]');
    return allowRefetch && meta.length <= 64 && ![...meta].some(node =>
        /(?:^|[;,])\s*(?:connect-src|default-src)(?:\s|[;,]|$)/i.test(node.content));
}

function captureSvgReader(allowRefetch) {
    const canRead = captureRefetchAllowed(allowRefetch);
    const abort = new AbortController();
    const timer = setTimeout(() => abort.abort(), 950);
    return {canRead, read, close};

    function close() {
        clearTimeout(timer);
        abort.abort();
    }

    async function read(source) {
        if (/^data:/i.test(source)) {
            const header = /^data:image\/svg\+xml(?:;charset=utf-8)?(;base64)?,/i.exec(source);
            if (!header || source.length > CAPTURE_SVG_MAX_BYTES * 3) return null;
            const body = source.slice(header[0].length);
            const text = header[1]
                ? new TextDecoder("utf-8", {fatal: true}).decode(Uint8Array.from(atob(body), c => c.charCodeAt(0)))
                : decodeURIComponent(body);
            return text.length <= CAPTURE_SVG_MAX_BYTES ? text : null;
        }
        const url = new URL(source, document.baseURI);
        if (!canRead || !/^https?:$/.test(url.protocol) || url.origin !== location.origin ||
            url.username || url.password || url.hash) return null;
        const response = await fetch(url.href, {credentials: "omit", mode: "same-origin",
            redirect: "error", referrerPolicy: "no-referrer", cache: "force-cache", signal: abort.signal});
        if (!response.ok || !response.body ||
            !/^image\/svg\+xml(?:\s*;|$)/i.test(response.headers.get("content-type") || "") ||
            Number(response.headers.get("content-length")) > CAPTURE_SVG_MAX_BYTES) {
            response.body?.cancel().catch(() => {});
            return null;
        }
        const reader = response.body.getReader();
        const decoder = new TextDecoder("utf-8", {fatal: true});
        let size = 0, text = "";
        try {
            for (;;) {
                const {value, done} = await reader.read();
                if (done) return text + decoder.decode();
                size += value.byteLength;
                if (size > CAPTURE_SVG_MAX_BYTES) return null;
                text += decoder.decode(value, {stream: true});
            }
        } finally {
            reader.cancel().catch(() => {});
            reader.releaseLock();
        }
    }
}

function detachedCaptureSvg(source) {
    if (!source) return null;
    // Remove a legacy external DTD declaration without resolving it.
    source = source.replace(/^\s*(?:<\?xml[^?]*\?>\s*)?<!DOCTYPE\s+svg\s+(?:PUBLIC\s+"[^"\[<>]*"\s+"[^"\[<>]*"|SYSTEM\s+"[^"\[<>]*")\s*>/i, "");
    if (/<!DOCTYPE|<!ENTITY|<\?xml-stylesheet/i.test(source)) return null;
    const parsed = new DOMParser().parseFromString(source, "image/svg+xml");
    const root = parsed.documentElement;
    return root?.namespaceURI === CAPTURE_SVG_NAMESPACE && root.localName === "svg" ? parsed : null;
}
