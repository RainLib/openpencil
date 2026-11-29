// Bridge-level raster check. The Rust scene traces exercise shape dispatch.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test, { after } from 'node:test';
import * as bridge from '../../../../op-host-web/src/op_ck_bridge.js';

const assets = new URL('../../../../op-host-web/assets/canvaskit/', import.meta.url);
const init = createRequire(assets)('./canvaskit.js');
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });
const [width, height] = [144, 96];
const surface = CK.MakeSurface(width, height);
assert.ok(surface, 'raster CanvasKit surface');
after(() => surface.delete());
const canvas = surface.getCanvas();
const fakeCanvas = { getContext: () => null };
globalThis.document = {
  getElementById: () => fakeCanvas,
  createElement: () => fakeCanvas,
};
globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
  MakeWebGLCanvasSurface: () => surface,
});
globalThis.window = { CanvasKitInit: globalThis.CanvasKitInit };
bridge.setImageCacheFactory(() => ({}));
const ck = await bridge.opCkInit('shared-inner-shadow');

const white = [1, 1, 1, 1];
const red = [1, 0, 0, 1];
const bounds = [30, 24, 80, 40];
const radii = [12, 6, 4, 0]; // TL, TR, BR, BL
const shapes = [
  {
    name: 'uneven rounded rectangle',
    path: 'M.15 0 H.925 A.075 .15 0 0 1 1 .15 V.9 A.05 .1 0 0 1 .95 1 H0 A0 0 0 0 1 0 1 V.3 A.15 .3 0 0 1 .15 0 Z',
    fill: () => ck.fillRoundRectPerCorner(...bounds, ...radii, ...white),
    stroke: () => ck.strokeRoundRectPerCorner(...bounds, ...radii, ...red, 2),
  },
  {
    name: 'full ellipse',
    path: 'M0 .5 A.5 .5 0 1 0 1 .5 A.5 .5 0 1 0 0 .5 Z',
    fill: () => ck.fillOval(...bounds, ...white),
    stroke: () => ck.strokeOval(...bounds, ...red, 2),
  },
];

function paint(shape, inset, { clipped = false, rotated = false } = {}) {
  ck.beginFrame();
  const saveCount = canvas.getSaveCount();
  ck.clear(0.2, 0.2, 0.2, 1);
  // Visible backdrop stripes catch accidental destination erasure.
  ck.fillRect(0, 36, width, 12, 0.7, 0.6, 0.5, 1);
  if (clipped || rotated) ck.save();
  if (clipped) ck.clipRect(0, 0, width, 42);
  if (rotated) ck.rotate(90, 70, 44);
  shape.fill();
  if (inset) {
    ck.fillInnerShadowSvgPath(shape.path, ...bounds, false, 6, -2, 8, 0, 0, 0, 0.75);
  }
  shape.stroke();
  if (clipped || rotated) ck.restore();
  // Later sibling draws with the usual paint and transform.
  ck.fillRect(118, 43, 8, 8, 0, 1, 0, 1);
  assert.equal(canvas.getSaveCount(), saveCount);
  ck.endFrame();
  const pixels = canvas.readPixels(0, 0, {
    width, height,
    colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul,
    colorSpace: CK.ColorSpace.SRGB,
  });
  assert.ok(pixels);
  return (x, y) => Array.from(pixels.slice((y * width + x) * 4, (y * width + x) * 4 + 4));
}

for (const shape of shapes) {
  test(shape.name + ' shades the inner edge without touching the stroke or outside', () => {
    const before = paint(shape, false);
    const after = paint(shape, true);
    assert.ok(before(34, 44)[0] - after(34, 44)[0] > 60, 'visible inset on shifted edge');
    assert.deepEqual(after(70, 44), before(70, 44), 'no full-shape shading');
    assert.deepEqual(after(30, 44), before(30, 44), 'stroke still above inset');
    assert.deepEqual(after(31, 25), before(31, 25), 'no rectangular corner paint');
    assert.deepEqual(after(122, 46), [0, 255, 0, 255], 'later sibling unchanged');
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if (x >= 30 && x < 110 && y >= 24 && y < 64) continue;
        assert.deepEqual(after(x, y), before(x, y), 'outside silhouette bounding box');
      }
    }

    const clipped = paint(shape, true, { clipped: true });
    const noEffectClipped = paint(shape, false, { clipped: true });
    assert.deepEqual(clipped(34, 44), noEffectClipped(34, 44), 'inset respects ancestor clip');
    assert.ok(noEffectClipped(34, 40)[0] - clipped(34, 40)[0] > 60, 'clip keeps visible inner edge');

    const rotated = paint(shape, true, { rotated: true });
    const noEffectRotated = paint(shape, false, { rotated: true });
    assert.ok(noEffectRotated(70, 8)[0] - rotated(70, 8)[0] > 60, 'offset rotates with silhouette');
    assert.deepEqual(rotated(92, 44), noEffectRotated(92, 44), 'rotated edge does not touch backdrop');
  });
}
