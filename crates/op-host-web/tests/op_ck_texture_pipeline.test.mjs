import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test, { after } from 'node:test';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = require(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });
async function localModule(file) {
  const source = await readFile(new URL(`../src/${file}.js`, import.meta.url));
  return import(`data:text/javascript;base64,${source.toString('base64')}`);
}
const bridge = await localModule('op_ck_bridge');
const { createTexturePipeline } = await localModule('op_ck_texture_pipeline');
const { webImageCacheFactory } = await localModule('op_ck_image_cache');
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
bridge.setTexturePipelineFactory(createTexturePipeline);
const ck = await bridge.opCkInit('texture-effects');

const src = [0, 0, 0];
const bg = [1, 0, 0];
const red = [1, 0, 0, 1];
const green = [0, 1, 0, 1];
const blue = [0, 0, 1, 1];
const copy = 'uniform shader srcLayer; half4 main(float2 p) { return srcLayer.eval(p); }';
const zeroUniforms = [[], new Float32Array(), new Uint32Array()];

function draw(box, sksl, inputs, { zoom = 1, blend = -1, opacity = 1 } = {}) {
  return ck.drawTextureShader(...box, zoom, sksl, ...zeroUniforms, Uint32Array.from(inputs), opacity, blend);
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
