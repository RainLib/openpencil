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
  const response = await fetch(url, {
    credentials: "omit", redirect: "error", signal: AbortSignal.timeout(12000),
  });
  if (!response.ok) throw new Error("Shader source could not be loaded.");
  if (Number(response.headers.get("content-length")) > limit) throw new Error("Shader exceeds 32 KiB.");
  const reader = response.body.getReader();
  const decoder = new TextDecoder("utf-8", {fatal: true, ignoreBOM: true});
  let remaining = limit;
  let text = "";
  try {
    for (;;) {
      const {value, done} = await reader.read();
      if (done) return text + decoder.decode();
      remaining -= value.byteLength;
      if (remaining < 0) throw new Error("Shader exceeds 32 KiB.");
      text += decoder.decode(value, {stream: true});
    }
  } finally {
    await reader.cancel().catch(() => {});
  }
}
