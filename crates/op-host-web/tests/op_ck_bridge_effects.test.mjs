import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test, { after } from 'node:test';
import { fileURLToPath } from 'node:url';
import * as bridge from '../src/op_ck_bridge.js';

const require = createRequire(import.meta.url);
const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = require(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });

const width = 240;
const height = 112;
const surface = CK.MakeSurface(width, height);
assert.ok(surface, 'CanvasKit raster surface');
after(() => surface.delete());
const canvas = surface.getCanvas();

// Only substitute the DOM and surface selection. All paint, filtering and
// pixel readback run through the shipped CanvasKit WASM and production bridge.
const canvasElement = { getContext: () => null };
globalThis.document = {
  getElementById: () => canvasElement,
  createElement: () => canvasElement,
};
globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
  MakeWebGLCanvasSurface: () => surface,
});
globalThis.window = { CanvasKitInit: globalThis.CanvasKitInit };
bridge.setImageCacheFactory(() => ({}));
bridge.setLinearBurnShader(await readFile(new URL('../../op-editor-core/src/linear_burn.sksl', import.meta.url), 'utf8'));
const ck = await bridge.opCkInit('effects');

const transparent = [0, 0, 0, 0];
const red = [1, 0, 0, 1];
const blue = [0, 0, 1, 1];
const green = [0, 1, 0, 1];
const yellow = [1, 1, 0, 1];
const cyan = [0, 1, 1, 1];
const rgba8 = (color) => color.map((channel) => Math.round(channel * 255));

function render(paint) {
  ck.beginFrame();
  ck.clear(...transparent);
  try {
    paint();
    assert.equal(canvas.getSaveCount(), 2, 'all effect scopes balance before endFrame');
  } finally {
    ck.endFrame();
  }
  const pixels = canvas.readPixels(0, 0, {
    width, height,
    colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul,
    colorSpace: CK.ColorSpace.SRGB,
  });
  assert.ok(pixels, 'CanvasKit readPixels');
  return (x, y) => {
    const start = (y * width + x) * 4;
    return Array.from(pixels.subarray(start, start + 4));
  };
}

function checkerboard() {
  for (let y = 0; y < height; y += 8) {
    for (let x = 0; x < width; x += 8) {
      const gray = ((x + y) / 8) % 2 === 0 ? 0.2 : 0.8;
      ck.fillRect(x, y, 8, 8, gray, gray, gray, 1);
    }
  }
}

test('Linear Burn uses overlap and Linear Dodge adds premultiplied colors', () => {
  for (const [mode, overlap] of [[16, [137, 120, 54, 204]], [17, [186, 172, 89, 255]]]) {
    const at = render(() => {
      ck.fillRect(4, 4, 8, 12, 0.80, 0.45, 0.10, 0.50);
      ck.pushCompositeLayer(4, 4, 16, 12, 1, mode);
      ck.fillRect(4, 4, 16, 12, 0.55, 0.75, 0.50, 0.60);
      ck.restore();
    });
    for (const [x, expected] of [[8, overlap], [15, [140, 191, 128, 153]], [23, [0, 0, 0, 0]]]) {
      const rgba = at(x, 9);
      assert(rgba.every((byte, i) => Math.abs(byte - expected[i]) <= 3),
        `mode ${mode} x=${x}: ${rgba} vs ${expected}`);
    }
  }
});

function effectsOnCheckerboard(sigma) {
  return render(() => {
    checkerboard();

    ck.pushCompositeLayer(4, 8, 82, 88, 0.5, 0);
    ck.pushBlurLayer(sigma);
    ck.fillRect(20, 30, 32, 48, ...red);
    ck.fillRect(36, 44, 32, 32, ...blue);
    ck.restore();
    ck.restore();

    ck.save();
    ck.clipRoundRect(96, 24, 48, 52, 12);
    ck.pushBackdropBlurLayer(sigma);
    ck.fillRect(108, 40, 18, 12, ...green);
    ck.restore();
    ck.restore();

    ck.fillDropShadow(178, 42, 34, 42, 8, 2 * sigma, 0.2, 0, 1, 0.6);
    ck.fillRoundRect(172, 34, 34, 42, 8, ...yellow);
    ck.fillRect(8, 96, 16, 10, ...cyan);
  });
}

test('layer blur, backdrop blur and drop shadow affect separate draws on a checkerboard', () => {
  const sharp = effectsOnCheckerboard(0);
  const soft = effectsOnCheckerboard(4);

  const redHalo = soft(17, 50);
  assert.ok(redHalo[0] - redHalo[1] > 15, `layer blur is missing its red fringe: ${redHalo}`);
  const blueHalo = soft(70, 60);
  assert.ok(blueHalo[2] - blueHalo[0] > 15, `layer blur missed the second draw: ${blueHalo}`);
  for (const [i, channel] of soft(47, 60).entries()) {
    assert.ok(Math.abs(channel - sharp(47, 60)[i]) <= 3, 'group opacity still applies once');
  }
  assert.deepEqual(soft(47, 14), sharp(47, 14), 'layer blur does not filter the checkerboard');

  assert.ok(Math.abs(soft(111, 61)[0] - soft(112, 61)[0]) < 16, 'backdrop seam is blurred');
  assert.deepEqual(soft(97, 25), sharp(97, 25), 'backdrop stays inside rounded corners');
  assert.deepEqual(soft(144, 61), sharp(144, 61), 'backdrop stays inside the clip');
  assert.deepEqual(soft(108, 40), rgba8(green), 'foreground is not filtered by backdrop blur');
  assert.equal(soft(107, 40)[0], soft(107, 40)[1], 'the foreground edge remains sharp');

  const shadowTail = soft(214, 63);
  assert.ok(shadowTail[2] - shadowTail[1] > 20, `shadow has no blue fringe: ${shadowTail}`);
  assert.deepEqual(soft(226, 63), sharp(226, 63), 'shadow does not affect a distant tile');
  assert.deepEqual(soft(205, 62), rgba8(yellow), 'the fill after the shadow is not blurred');
  assert.deepEqual(soft(8, 96), rgba8(cyan), 'later siblings are neither blurred nor clipped');
  assert.deepEqual(soft(7, 96), sharp(7, 96), 'later sibling has a sharp edge');
});

test('scaled and rotated effects respect the clip, but only layer sigma scales with the matrix', () => {
  const transformed = (scale) => render(() => {
    ck.save();
    ck.clipRect(0, 37, width, height - 37);
    ck.translate(84, 41);
    ck.rotate(90, 0, 0);
    ck.scale(scale, scale);

    ck.pushBlurLayer(3);
    ck.fillRect(0, 0, 24, 24, ...red);
    ck.restore();
    ck.fillDropShadow(0, -36, 24, 24, 6, 6, 0, 0, 1, 0.6);

    ck.restore();
    ck.fillRect(4, 4, 4, 4, ...cyan);
  });

  const one = transformed(1);
  const two = transformed(2);
  assert.deepEqual(two(60, 36), transparent, 'layer fringe cannot cross the parent clip');
  assert.deepEqual(two(132, 36), transparent, 'shadow fringe cannot cross the parent clip');
  const layerOne = one(72, 38)[3];
  const layerTwo = two(60, 38)[3];
  assert.ok(layerOne > 20 && layerTwo > layerOne + 15, `layer sigma must scale: ${layerOne}, ${layerTwo}`);
  const shadowOne = one(108, 38)[3];
  const shadowTwo = two(132, 38)[3];
  assert.ok(shadowOne > 15 && shadowOne < 45, `CSS blur radius 6 must produce sigma 3: ${shadowOne}`);
  assert.ok(Math.abs(shadowOne - shadowTwo) <= 3, `shadow sigma must stay in device pixels: ${shadowOne}, ${shadowTwo}`);
  assert.deepEqual(two(132, 56), [0, 0, 255, 153], 'the shadow preserves its color and alpha');
  assert.deepEqual(two(4, 4), rgba8(cyan), 'restore reinstates the outer clip and matrix');
});

test('nonpositive blur pairs with one restore and a crisp rounded shadow', () => {
  for (const blur of [0, -2]) {
    const pixel = render(() => {
      const baseline = canvas.getSaveCount();
      ck.pushBlurLayer(blur);
      assert.equal(canvas.getSaveCount(), baseline + 1);
      ck.translate(20, 0);
      ck.fillDropShadow(20, 20, 32, 24, 8, blur, 1, 0, 0, 0.5);
      ck.restore();
      ck.fillRect(4, 4, 4, 4, ...green);
    });
    assert.deepEqual(pixel(4, 4), rgba8(green));
    assert.deepEqual(pixel(39, 32), transparent, 'no blur outside a zero-radius edge');
    assert.deepEqual(pixel(40, 32), [255, 0, 0, 128], 'crisp edge with authored alpha');
    assert.deepEqual(pixel(40, 20), transparent, 'corner radius still applies');
  }
});
