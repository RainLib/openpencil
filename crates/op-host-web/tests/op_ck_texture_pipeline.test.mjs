import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test, { after } from 'node:test';
import { fileURLToPath } from 'node:url';
import * as bridge from '../src/op_ck_bridge.js';
import { createTexturePipeline } from '../src/op_ck_texture_pipeline.js';
import { webImageCacheFactory } from '../src/op_ck_image_cache.js';

const require = createRequire(import.meta.url);
const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = require(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });
const width = 240;
const height = 160;
const surface = CK.MakeSurface(width, height);
const canvas = surface.getCanvas();
after(() => surface.delete());
const canvasElement = { getContext: () => null };
globalThis.document = { getElementById: () => canvasElement, createElement: () => canvasElement };
globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
  MakeWebGLCanvasSurface: () => surface,
});
globalThis.window = { CanvasKitInit: globalThis.CanvasKitInit };
bridge.setImageCacheFactory(webImageCacheFactory());
const orderedShadowProgram = await readFile(new URL('../../op-editor-core/src/ordered_shadow_blend.sksl', import.meta.url), 'utf8');
bridge.setTexturePipelineFactory(createTexturePipeline, orderedShadowProgram);
const ck = await bridge.opCkInit('texture-effects');

const src = [0, 0, 0];
const bg = [1, 0, 0];
const red = [1, 0, 0, 1];
const green = [0, 1, 0, 1];
const blue = [0, 0, 1, 1];
const copy = 'uniform shader srcLayer; half4 main(float2 p) { return srcLayer.eval(p); }';
const zeroUniforms = [[], new Float32Array(), new Uint32Array()];

function draw(box, sksl, inputs, { zoom = 1, blend = -1, opacity = 1, textureExtents } = {}) {
  return ck.drawTextureShader(...box, zoom, sksl, ...zeroUniforms, Uint32Array.from(inputs), opacity, blend, textureExtents);
}
function layer(box, backdrop, paint, alpha = 1, mask = 0) {
  assert.ok(ck.beginTextureLayer(!!box, ...(box || [0, 0, 0, 0]), backdrop), 'compatible surface');
  try { paint(); } finally { ck.finishTextureLayer(alpha, 0, mask); }
}
function render(paint) {
  ck.beginFrame();
  ck.clear(0, 0, 0, 0);
  try { paint(); } finally { ck.endFrame(); }
  const pixels = canvas.readPixels(0, 0, {
    width, height, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
  });
  assert.ok(pixels);
  return (x, y) => Array.from(pixels.subarray(4 * (y * width + x), 4 * (y * width + x) + 4));
}

test('distinct source and backdrop children respect logical coordinates, zoom, DPR and the rounded clip', () => {
  const sample = render(() => {
    ck.scale(2, 2);
    ck.fillRect(0, 0, 120, 80, ...blue); // Editor decoration, not part of the scene target.
    layer(null, false, () => {
      ck.fillRect(10, 10, 45, 38, ...green);
      layer([20, 15, 40, 32], true, () => {
        ck.fillRect(20, 15, 40, 32, ...red);
        ck.save();
        ck.clipRoundRect(20, 15, 40, 32, 8);
        const shader = `uniform shader behind; uniform shader prior;
          half4 main(float2 p) { return p.x < 6.0 ? prior.eval(p) : behind.eval(p); }`;
        assert.ok(draw([20, 15, 40, 32], shader, [...bg, ...src], { zoom: 2 }));
        ck.restore();
      });
    });
  });
  assert.deepEqual(sample(48, 56), [255, 0, 0, 255]);
  assert.deepEqual(sample(77, 56), [0, 255, 0, 255]);
  assert.deepEqual(sample(115, 56), [0, 0, 255, 255], 'transparent scene backdrop only shows blue at final composite');
  assert.deepEqual(sample(116, 33), [255, 0, 0, 255], 'shader is clipped within the rounded mask');
});

test('captured sampler extent follows the shader domain, not its parent backing surface', () => {
  const shader = `uniform shader behind; uniform shader prior; uniform float2 priorSize;
    half4 main(float2 p) {
      return half4(priorSize / 255.0, behind.eval(p).g, prior.eval(p).a);
    }`;
  const sample = render(() => {
    ck.scale(2, 2);
    layer(null, false, () => {
      ck.fillRect(0, 0, 120, 80, ...green);
      layer([8, 10, 80, 64], true, () => {
        ck.fillRect(8, 10, 80, 64, ...red);
        assert.ok(draw([16, 22, 25, 13], shader, [...bg, ...src], {
          zoom: 2, textureExtents: [undefined, 'priorSize'],
        }));
      });
    });
  });
  assert.deepEqual(sample(56, 53), [50, 26, 255, 255]);
  assert.deepEqual(sample(70, 79), [255, 0, 0, 255], 'draw stays in the shader rect');
});

test('ordered texture stages are not commutative and failures preserve prior pixels', () => {
  const step = 'uniform shader srcLayer; half4 main(float2 p) { return srcLayer.eval(floor(p / 6.0) * 6.0 + 3.0); }';
  const shift = 'uniform shader srcLayer; half4 main(float2 p) { return srcLayer.eval(p - float2(3.0, 0.0)); }';
  const run = (stages) => render(() => layer([4, 8, 36, 32], false, () => {
    ck.fillRect(4, 8, 16, 32, ...red);
    ck.fillRect(20, 8, 20, 32, ...blue);
    assert.equal(draw([4, 8, 36, 32], copy, bg), false, 'never substitute a missing backdrop');
    assert.equal(draw([4, 8, 36, 32], 'not valid SkSL', src), false);
    for (const stage of stages) assert.ok(draw([4, 8, 36, 32], stage, src));
  }));
  const stepThenShift = run([step, shift]);
  const shiftThenStep = run([shift, step]);
  assert.deepEqual(stepThenShift(24, 20), [255, 0, 0, 255]);
  assert.deepEqual(shiftThenStep(24, 20), [0, 0, 255, 255]);
  assert.deepEqual(stepThenShift(7, 52), [0, 0, 0, 0]);
});

test('ordered outer shadows blend against the owned parent without baking in that parent', () => {
  const area = [16, 18, 62, 44];
  const ink = [0.82, 0.29, 0.63, 0.62];
  const shift = 'uniform shader prior; half4 main(float2 p) { return prior.eval(p - float2(5.0, 0.0)); }';
  const move = 'uniform shader prior; half4 main(float2 p) { return prior.eval(p + float2(10.0, 0.0)); }';
  const run = (mode, actual, moved = false) => render(() => layer(null, false, () => {
    ck.fillRect(23, 25, 26, 42, 0.22, 0.62, 0.76, 0.55);
    ck.fillRect(49, 25, 23, 42, 0.47, 0.42, 0.21, 1.0);
    if (actual) {
      layer(area, true, () => {
        ck.fillRect(23, 30, 12, 15, ...green);
        assert.ok(draw(area, shift, src));
        ck.filterTextureLayer(...area, 2, 0, 15, 0, ...ink, mode);
        assert.ok(draw(area, moved ? move : copy, src));
      });
    } else {
      ck.pushCompositeLayer(43, 30, 12, 15, 1, mode);
      ck.fillRect(43, 30, 12, 15, ...ink);
      ck.restore();
      ck.fillRect(28, 30, 12, 15, ...green);
    }
  }));
  const normal = run(0, true);
  for (const mode of [0, 2, 3, 8, 13, 17]) {
    const actual = run(mode, true);
    const expected = run(mode, false);
    for (const [x,y] of [[46,35],[51,35],[32,35],[41,35],[67,35],[18,59]]) {
      const color = actual(x,y);
      const oracle = expected(x,y);
      assert(color.every((v,c)=>Math.abs(v-oracle[c])<=3),
        `mode ${mode} at (${x},${y}): ${color} versus ${oracle}`);
    }
    if (mode) assert.notDeepEqual(actual(51,35),normal(51,35),'no silent Normal fallback');
  }
  const moved = run(2, true, true);
  // p+10 would read inside the parent if we flattened the whole backdrop.
  // The new object begins at x=18, but the row at y=55 must stay transparent.
  assert.deepEqual(moved(18,55),[0,0,0,0]);
  assert.deepEqual(moved(20,35),[0,255,0,255],'later shader can still reposition the object');
  assert.equal(moved(36,35)[3],Math.round((0.55+0.62*(1-0.55))*255),
    'standard blend retains shadow coverage for a later shader');
});
