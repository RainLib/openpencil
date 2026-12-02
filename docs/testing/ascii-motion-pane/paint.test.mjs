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

const object = [0, 0, 0]; // Production Object / Source, zero image ID.
const backdrop = [1, 0, 0];
const image = [2, 153, 0];
const crop = [32.25, 32.75, 235, 177];
const swap = 'uniform shader object; half4 main(float2 p) { half4 c = object.eval(p); return half4(c.bgr, c.a); }';
const names = ['size', 'time', 'rows', 'keyLevel', 'speed'];
const lengths = Uint32Array.from([2, 1, 1, 1, 1]);
const pink = [0.85, 0.14, 0.53], cyan = [0.12, 0.86, 0.77];
const layer = (bounds, backdrop, draw, opacity = 1) => {
  assert.ok(ck.beginTextureLayer(!!bounds, ...(bounds ?? [0, 0, 0, 0]), backdrop));
  try { draw(); } finally { ck.finishTextureLayer(opacity, 0, 0); }
};

function installReferenceImage() {
  const surface = CK.MakeSurface(8, 8);
  const paint = new CK.Paint();
  paint.setColor(CK.Color4f(...pink, 1));
  surface.getCanvas().drawRect(CK.LTRBRect(0, 0, 4, 8), paint);
  paint.setColor(CK.Color4f(...cyan, 1));
  surface.getCanvas().drawRect(CK.LTRBRect(4, 0, 8, 8), paint);
  surface.flush();
  const snapshot = surface.makeImageSnapshot();
  try {
    assert.ok(ck.decodeImage(image[1], image[2], snapshot.encodeToBytes(CK.ImageFormat.PNG, 100), 8));
    assert.ok(ck.imageDecoded(image[1], image[2], 8));
  } finally {
    snapshot.delete(); paint.delete(); surface.delete();
  }
}

const paintPixels = (params = {}, stack = ['motion']) => {
  const {time = 0, rows = 68.08, key = 1, speed = 1, source = object,
    lower = null, cropped = false, opacity = alpha, white = false} = params;
  ck.beginFrame();
  ck.clear(0, 0, 0, 0);
  ck.scale(zoom, zoom);
  ck.fillRect(5, 25, 10, 60, 0.18, 0.40, 0.85, 1); // Independent sibling.
  const content = () => {
    if (lower) {
      ck.fillRect(32, 24, 116, 219, ...lower[0], 0.69);
      ck.fillRect(148, 24, 142, 219, ...lower[1], 0.69);
      // Actual lower paint through a hole in the object's alpha coverage.
      ck.fillRect(20, 17, 20, 9, ...lower[0], 0.43);
    }
    layer(box, source === backdrop, () => {
      ck.fillRect(30, 28, 260, 211, ...(white ? [1,1,1] : [0.12,0.39,0.77]), 0.46);
      ck.fillRect(50, 50, 85, 146, 0.95, 0.60, 0.1, 1);
      // Contrasting glyph-like child made from thin painted strokes.
      ck.fillRect(190, 50, 8, 76, 0.1, 0.85, 0.57, 1);
      ck.fillRect(198, 82, 42, 8, 0.1, 0.85, 0.57, 1);
      ck.fillRect(240, 50, 8, 76, 0.1, 0.85, 0.57, 1);
      for (const stage of stack) {
        const motion = stage === 'motion';
        assert.ok(ck.drawTextureShader(
          ...box, zoom, motion ? program : swap, motion ? names : [],
          motion ? Float32Array.from([...box.slice(2), time, rows, key, speed]) : new Float32Array(),
          motion ? lengths : new Uint32Array(), Uint32Array.from(motion ? [...object, ...source] : object),
          1, -1, // Replace, not Fill.
        ), stage);
      }
    }, opacity);
  };
  const scene = () => {
    if (!cropped) return content();
    // Nonzero capture origin, inherited device clip and AA rounded crop.
    layer([26, 28, 248, 185], false, () => {
      ck.save();
      ck.clipRoundRect(...crop, 19);
      content();
      ck.restore();
    }, 0.83);
  };
  // The loader retains this scope for every ASCII Motion source. Changing
  // only the child binding must not switch the ancestor compositing graph.
  layer(null, false, scene);
  ck.endFrame();
  const pixels = surface.getCanvas().readPixels(0, 0, {
    width, height, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB,
  });
  assert.ok(pixels);
  return pixels;
};

function compare(a, b, bounds = box) {
  const count = {parent: 0, vector: 0, glyph: 0, outside: 0, alpha: 0, energy: 0};
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const i = 4 * (width * y + x);
    if (a[i + 3] !== b[i + 3]) count.alpha++;
    if (a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2]) continue;
    const [lx, ly] = [(x + 0.5) / zoom, (y + 0.5) / zoom];
    const [bx, by, w, h] = bounds;
    count.energy += Math.abs(a[i] - b[i]) + Math.abs(a[i+1] - b[i+1]) + Math.abs(a[i+2] - b[i+2]);
    if (lx < bx || lx >= bx + w || ly < by || ly >= by + h) count.outside++;
    else if (lx >= 50 && lx < 135 && ly >= 50 && ly < 196) count.vector++;
    else if (lx >= 190 && lx < 248 && ly >= 50 && ly < 126) count.glyph++;
    else count.parent++;
  }
  return count;
}

const atPixel = (a, x, y) => {
  const i = 4 * (width * (y * zoom) + x * zoom);
  return Array.from(a.subarray(i, i + 4));
};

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
  const at = (params = {}) => paintPixels({time: 0.25, source: backdrop, lower: [pink, cyan], ...params});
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
  const residual = compare(at({speed: 0}), at({time: 1.0, speed: 0}));
  const running = compare(base, at({time: 1.0}));
  t.diagnostic(`Speed 0 ${JSON.stringify(residual)} versus Speed 1 energy ${running.energy}`);
  assert.ok(residual.energy > 1000, 'Speed 0 keeps a measurable base component');
  assert.ok(running.energy > 2 * residual.energy, 'rate-controlled component contributes visibly');
  assert.equal(residual.outside, 0);
  assert.equal(residual.alpha, 0);
  assert.deepEqual(at({speed: 0}), at({speed: 0}), 'equal explicit samples at Speed 0');
  const whiteZero = compare(paintPixels({white: true, speed: 0}),
    paintPixels({white: true, speed: 0, time: 0.75}));
  assert.ok(whiteZero.parent > 1000, 'shimmer is visible on white Object, too');
});

test('real Background samples the lower scene under the correct ancestor crop', (t) => {
  const args = {time: 0.4, source: backdrop, cropped: true, lower: [pink, cyan], opacity: 1};
  const lowerA = paintPixels(args);
  const lowerB = paintPixels({...args, lower: [cyan, pink]});
  const underA = paintPixels({...args, source: object});
  const underB = paintPixels({...args, source: object, lower: [cyan, pink]});
  const opaqueA = atPixel(lowerA, 90, 100);
  const opaqueB = atPixel(lowerB, 90, 100);
  assert.notDeepEqual(opaqueA, opaqueB, 'real lower scene change alters effect through opaque vector');
  assert.deepEqual(atPixel(underA, 90, 100), atPixel(underB, 90, 100), 'Object does not read lower paint');
  assert.ok(opaqueA[0] > opaqueA[1], 'left uses the lower pink sample, not the right cyan sample');
  assert.ok(opaqueB[1] > opaqueB[0], 'same device coordinate now uses cyan');
  const plain = paintPixels(args, []);
  // Include the AA fringe in the tested interior. Beyond it all RGBA bytes match.
  const within = [crop[0]-1, crop[1]-1, crop[2]+2, crop[3]+2];
  for (const [name, a, b] of [['source', lowerA, underA], ['plain', lowerA, plain]]) {
    const delta = compare(a, b, within);
    t.diagnostic(`cropped ${name} ${JSON.stringify(delta)}`);
    assert.ok(delta.vector > 1000 && delta.glyph > 400);
    assert.equal(delta.outside, 0);
    assert.equal(delta.alpha, 0, 'fractional/cropped coverage is identical');
  }
  assert.deepEqual(atPixel(lowerA, 38, 36), atPixel(plain, 38, 36), 'outside rounded corner unchanged');
  const flat = {source: backdrop, lower: [pink,cyan]};
  assert.deepEqual(atPixel(paintPixels(flat), 26, 20), atPixel(paintPixels(flat, []), 26, 20),
    'lower paint remains unmodified through a hole in the object coverage');
  assert.deepEqual(paintPixels({source: backdrop}), paintPixels({source: object}),
    'fully transparent lower scene falls back to actual Object, not chrome');
});

test('a decoded project Image uses the same coverage input and real image child slot', (t) => {
  installReferenceImage();
  const params = {time: 0.4, source: image, cropped: true};
  const raster = paintPixels(params), original = paintPixels(params, []);
  const pinkPixel = atPixel(raster, 92, 100), cyanPixel = atPixel(raster, 189, 91);
  assert.ok(pinkPixel[0] > pinkPixel[1] && cyanPixel[1] > cyanPixel[0], 'bitmap halves registered');
  const delta = compare(original, raster, [crop[0]-1,crop[1]-1,crop[2]+2,crop[3]+2]);
  t.diagnostic(`project Image ${JSON.stringify(delta)}`);
  assert.ok(delta.vector > 1000 && delta.glyph > 400);
  assert.equal(delta.outside, 0);
  assert.equal(delta.alpha, 0);
});
