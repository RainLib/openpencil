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
  let shader = null;
  let error = "";
  try {
    effect = compiler.RuntimeEffect.Make(source, (diagnostic) => { error = String(diagnostic); });
    if (!effect) return error || "The program did not compile.";
    // No texture inputs are connected to a fill. Even a syntactically
    // valid program must be constructible with zero child shaders.
    shader = effect.makeShader(new Float32Array(effect.getUniformFloatCount()));
    return shader ? "" : "children";
  } catch (exception) {
    return error || String(exception) || "The program did not compile.";
  } finally {
    shader?.delete();
    effect?.delete();
  }
}
