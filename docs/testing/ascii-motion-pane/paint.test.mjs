import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import test, {after} from 'node:test';
import * as bridge from '../../../crates/op-host-web/src/op_ck_bridge.js';
import {createTexturePipeline} from '../../../crates/op-host-web/src/op_ck_texture_pipeline.js';
import {webImageCacheFactory} from '../../../crates/op-host-web/src/op_ck_image_cache.js';

// Use the shipped CanvasKit, the actual SkSL and the production texture
// pipeline. Only the backing HTML canvas is replaced with a raster surface.
const assets = new URL('../../../crates/op-host-web/assets/canvaskit/', import.meta.url);
const init = createRequire(import.meta.url)(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({wasmBinary: await readFile(new URL('canvaskit.wasm', assets))});
const program = await readFile(new URL('../../../crates/op-pen-loader/src/ascii_motion.sksl', import.meta.url), 'utf8');
const width = 672, height = 552, zoom = 2;
const box = [16, 14, 286, 240], alpha = 0.78;
const surface = CK.MakeSurface(width, height);
after(() => surface.delete());
const canvasElement = {getContext: () => null};
globalThis.document = {getElementById: () => canvasElement, createElement: () => canvasElement};
globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
  MakeWebGLCanvasSurface: () => surface,
});
globalThis.window = {CanvasKitInit: globalThis.CanvasKitInit};
bridge.setImageCacheFactory(webImageCacheFactory());
bridge.setTexturePipelineFactory(createTexturePipeline);
const ck = await bridge.opCkInit('ascii-motion-test');

const object = Uint32Array.from([0, 0, 0]); // Production Object / Source, zero image ID.
const swap = 'uniform shader object; half4 main(float2 p) { half4 c = object.eval(p); return half4(c.bgr, c.a); }';
const names = ['size', 'time', 'rows', 'keyLevel', 'speed'];
const lengths = Uint32Array.from([2, 1, 1, 1, 1]);
const paintPixels = (params = {}, stack = ['motion']) => {
  const {time = 0, rows = 68.08, key = 1, speed = 1} = params;
  ck.beginFrame();
  ck.clear(0, 0, 0, 0);
  ck.scale(zoom, zoom);
  ck.fillRect(5, 25, 10, 60, 0.18, 0.40, 0.85, 1); // Independent sibling.
  assert.ok(ck.beginTextureLayer(true, ...box, false)); // Never requests backdrop.
  ck.fillRect(30, 28, 260, 211, 0.12, 0.39, 0.77, 0.46); // Parent.
  ck.fillRect(50, 50, 85, 146, 0.95, 0.60, 0.1, 1); // Vector child.
  // Produce a contrasting glyph-like child from thin painted strokes.
  ck.fillRect(190, 50, 8, 76, 0.1, 0.85, 0.57, 1);
  ck.fillRect(198, 82, 42, 8, 0.1, 0.85, 0.57, 1);
  ck.fillRect(240, 50, 8, 76, 0.1, 0.85, 0.57, 1);
  for (const stage of stack) {
    const motion = stage === 'motion';
    assert.ok(ck.drawTextureShader(
      ...box, zoom, motion ? program : swap, motion ? names : [],
      motion ? Float32Array.from([...box.slice(2), time, rows, key, speed]) : new Float32Array(),
      motion ? lengths : new Uint32Array(), object, 1, -1, // Replace, not Fill.
    ), stage);
  }
  ck.finishTextureLayer(alpha, 0, 0);
  ck.endFrame();
  const pixels = surface.getCanvas().readPixels(0, 0, {
    width, height, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB,
  });
  assert.ok(pixels);
  return pixels;
};

function compare(a, b) {
  const count = {parent: 0, vector: 0, glyph: 0, outside: 0, alpha: 0};
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const i = 4 * (width * y + x);
    if (a[i + 3] !== b[i + 3]) count.alpha++;
    if (a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2]) continue;
    const [lx, ly] = [x / zoom, y / zoom];
    const [bx, by, w, h] = box;
    if (lx < bx || lx >= bx + w || ly < by || ly >= by + h) count.outside++;
    else if (lx >= 50 && lx < 135 && ly >= 50 && ly < 196) count.vector++;
    else if (lx >= 190 && lx < 248 && ly >= 50 && ly < 126) count.glyph++;
    else count.parent++;
  }
  return count;
}

test('ASCII Motion compiles and filters post-composited child pixels without altering coverage or siblings', (t) => {
  const plain = paintPixels({}, []);
  const painted = paintPixels();
  const delta = compare(plain, painted);
  t.diagnostic(JSON.stringify(delta));
  assert.ok(delta.parent > 1000 && delta.vector > 1000 && delta.glyph > 400, JSON.stringify(delta));
  assert.equal(delta.outside, 0);
  assert.equal(delta.alpha, 0, 'transparent and partially opaque pixels and group opacity are preserved');
  assert.equal(painted[4 * (width * 36 + 40) + 3], 0, 'transparent area inside capture');
  assert.ok(painted[4 * (width * 106 + 70) + 3] > 0);
  assert.ok(painted[4 * (width * 106 + 70) + 3] < 128, 'real fractional parent alpha');

  const ordered = compare(paintPixels({}, ['swap', 'motion']), paintPixels({}, ['motion', 'swap']));
  t.diagnostic(`authored stack order ${JSON.stringify(ordered)}`);
  assert.ok(ordered.parent + ordered.vector + ordered.glyph > 1000);
  assert.equal(ordered.outside, 0);
  assert.equal(ordered.alpha, 0);
});

test('explicit clock samples are reproducible, Speed controls motion, Rows and Key are real inputs', (t) => {
  const at = (params = {}) => paintPixels({time: 0.25, ...params});
  const base = at();
  assert.deepEqual(base, at(), 'cold deterministic export sample');
  for (const [name, a, b] of [
    ['time', base, at({time: 1.0})],
    ['speed', base, at({speed: 2.0})],
    ['rows', at({rows: 24}), at({rows: 112})],
    ['key', base, at({key: 0.25})],
  ]) {
    const delta = compare(a, b);
    t.diagnostic(`${name} ${JSON.stringify(delta)}`);
    assert.ok(delta.parent + delta.vector + delta.glyph > 1500, JSON.stringify(delta));
    assert.equal(delta.outside, 0);
    assert.equal(delta.alpha, 0);
  }
  assert.deepEqual(at({speed: 0}), at({time: 2, speed: 0}), 'local Speed 0 freezes the program');
});
