// Inspector-only validation. Use the shipped CanvasKit compiler without
// touching the renderer bridge or its cache. Load the compiler copy only
// when someone edits embedded SkSL, not on page load or in preset playback.
let compiler = null;
let pending = null;
let unavailable = false;

export function prepareShaderCompiler() {
  if (compiler || pending || unavailable) return pending;
  pending = Promise.resolve()
    .then(() => globalThis.CanvasKitInit({ locateFile: (file) => "/canvaskit/" + file }))
    .then((canvasKit) => { compiler = canvasKit; })
    .catch(() => { unavailable = true; })
    .finally(() => { pending = null; });
  return pending;
}

export function validateShaderSource(source) {
  if (unavailable) return "unavailable";
  if (!compiler) {
    prepareShaderCompiler();
    return "pending";
  }
  let effect = null;
  let error = "";
  try {
    effect = compiler.RuntimeEffect.Make(source, (diagnostic) => { error = String(diagnostic); });
    if (!effect) return error || "The program did not compile.";
    // Compilation is independent of the child textures currently resolved
    // for this document. The compositor owns missing-input fallback.
    return "";
  } catch (exception) {
    return error || String(exception) || "The program did not compile.";
  } finally {
    effect?.delete();
  }
}

// The same pinned, lazy compiler is used by both fill and effect authoring.
export async function awaitShaderCompiler() {
  await prepareShaderCompiler();
}

// Explicit user URL or checked built-in sample. Never send editor
// credentials or follow a cross-origin redirect with a shader request.
export async function fetchShaderSource(url, limit) {
  if (new URL(url).protocol !== "https:") throw new Error("A shader URL must use HTTPS.");
  return fetchShaderText(url, limit, "Shader exceeds 32 KiB.");
}

// Only Rust's validated tile plan reaches this entry point. Also reject
// other hosts, paths, query strings and fragments before entering fetch.
export async function fetchShaderCatalogAsset(url, limit) {
  const asset = /^https:\/\/app\.pen\.dev\/goodies\/shader-library\/(?:assets\/[a-z0-9][a-z0-9_-]{0,95}\.glsl|examples\/[a-z0-9][a-z0-9_-]{0,95}\.pen\.json)$/i;
  if (asset.exec(url)?.[0] !== url) throw new Error("Invalid Shader catalogue asset.");
  return fetchShaderText(url, limit, "Shader catalogue resource is too large.");
}

async function fetchShaderText(url, limit, tooLarge) {
  const response = await fetch(url, {
    method: "GET", credentials: "omit", redirect: "error", referrerPolicy: "no-referrer",
    signal: AbortSignal.timeout(12000),
  });
  if (!response.ok) throw new Error("Shader source could not be loaded.");
  if (Number(response.headers.get("content-length")) > limit) throw new Error(tooLarge);
  const reader = response.body.getReader();
  const decoder = new TextDecoder("utf-8", {fatal: true, ignoreBOM: true});
  let remaining = limit;
  let text = "";
  try {
    for (;;) {
      const {value, done} = await reader.read();
      if (done) return text + decoder.decode();
      remaining -= value.byteLength;
      if (remaining < 0) throw new Error(tooLarge);
      text += decoder.decode(value, {stream: true});
    }
  } finally {
    await reader.cancel().catch(() => {});
  }
}

export function mintShaderClipboardScope() {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

// Submit synchronously in the trusted click/key handler. Some hosts deny
// rich clipboard access altogether. Do not substitute a plain-text copy.
export function writeShaderCatalogFill(html) {
  const clipboard = globalThis.navigator?.clipboard;
  if (!globalThis.isSecureContext || !globalThis.navigator?.userActivation?.isActive
      || typeof clipboard?.write !== "function" || typeof globalThis.ClipboardItem !== "function") {
    throw new Error("Clipboard HTML requires an active trusted gesture and rich clipboard access.");
  }
  const type = "text/html";
  return clipboard.write([new globalThis.ClipboardItem({[type]: new Blob([html], {type})})]);
}
