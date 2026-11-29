import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test, { after } from 'node:test';
import * as entry from '../src/op_ck_bridge.js';
import { probes } from '../../../docs/testing/r112-wrap-metric/probes.mjs';

const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = createRequire(import.meta.url)(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });
const stockInter = await readFile(new URL('../../op-host-desktop/assets/fonts/Inter-VF.ttf', import.meta.url));
const surfaceForId = new Map();
const elementForId = new Map();
const canvasElement = id => {
  if (!elementForId.has(id)) elementForId.set(id, { width: 48, height: 32 });
  return elementForId.get(id);
};
globalThis.document = {
  getElementById: canvasElement,
  createElement: () => ({ getContext: () => null }),
};
globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
  MakeWebGLCanvasSurface(id) {
    const { width, height } = canvasElement(id);
    const surface = CK.MakeSurface(width, height);
    assert.ok(surface);
    surfaceForId.set(id, surface);
    return surface;
  },
});
globalThis.window = { CanvasKitInit: globalThis.CanvasKitInit };
entry.setImageCacheFactory(() => ({}));
after(() => { for (const surface of surfaceForId.values()) surface.delete(); });

// Bind the entry and own methods, including Pen shader ports and Goodies
// video. Compare arities as well as names and property ownership.
const exports = `opCkBuildMeshGradientData:7 opCkCreateRuntimeEffectCache:1 opCkInit:1
  opCkMakeRuntimeShader:4 opCkMakeRuntimeShaderForRect:8 opCkNormalizeFontFamilyName:1
  opCkParseFontFamilyStack:1 opCkQuantizeTextRasterScale:1 opCkResolveRegisteredTypeface:4
  opCkRuntimeEffectLocalMatrix:7 setAdaptiveContrastMaskFactory:2 setImageCacheFactory:1 setLinearBurnShader:1
  setPenSdfFillFactory:2 setTexturePipelineFactory:2`;
const methods = `beginTextureLayer:0 finishTextureLayer:0 drawTextureShader:0 penFillTarget:0 drawGeneratedFill:3
  penEffectTarget:0 drawPenEffect:4 filterTextureLayer:0 tryFillAdaptiveContrastMask:0
  createExportSurface:2 withExportSurface:2 readExportSurface:3 deleteExportSurface:1 encodeFileSvgPng:1 validateFileSvgPng:1
  beginFrame:0 endFrame:0 setGoodiesVideoRepaint:1 drawGoodiesVideo:4
  clear:4 fillRect:8 strokeRect:9 fillRoundRect:9 fillDropShadow:10 fillRoundRectPerCorner:12
  fillLinearGradientRect:7 fillPlacedGradientRect:8 fillRoundRectLinearGradient:8
  fillRoundRectLinearGradientPerCorner:11 fillRoundRectRadialGradient:10
  fillRoundRectRadialGradientPerCorner:13 fillRoundRectMeshGradient:9 fillRoundRectMeshGradientPerCorner:12
  fillRoundRectShader:14 fillRoundRectShaderPerCorner:17 strokeRoundRect:10 strokeRoundRectPerCorner:13
  fillOval:8 strokeOval:9 strokeLine:9 fillPolygon:5 strokeSvgPath:9 fillSvgPath:9 fillSvgPathInRect:10 strokeSvgPathInRect:10
  fillSvgPathInRectLinearGradient:9 fillSvgPathInRectRadialGradient:11 fillInnerShadowSvgPath:13
  imageDecoded:3 decodeImage:4 drawImageThumb:7 drawImageWithOptions:15 drawText:11 drawShapedText:11 measureShapedText:5
  measureText:2 textAscent:3 textFirstBaseline:6 measureCanvasEmergencyRanges:4 measureTextFamilyStyled:5
  measureTextStyled:4 measureParagraph:8 registerSystemFont:2 registerImportedFont:2 registerBundledFont:2 importedFamilyList:0
  removeImportedFont:1 clipRect:4 clipRoundRect:5 clipRoundRectPerCorner:8 clipOval:4 clipPolygon:1 clipSvgPathInRect:6
  save:0 pushBlurLayer:1 pushCompositeLayer:6 pushMaskSourceLayer:1 pushBlendLayer:1 pushBackdropBlurLayer:1
  restore:0 translate:2 scale:2 rotate:3 resize:2 setDpr:1`;
const shape = object => Object.entries(object).map(([name, method]) => `${name}:${method.length}`);

test('the CanvasKit entry and instance have the declared exports and draw methods', async () => {
  assert.deepEqual(shape(entry), exports.split(/\s+/));
  const ck = await entry.opCkInit('contract');
  assert.equal(Object.getPrototypeOf(ck), Object.prototype);
  assert.deepEqual(shape(ck), methods.split(/\s+/));
  assert.deepEqual(Reflect.ownKeys(ck), Object.keys(ck));
  assert.equal(ck.penFillTarget(), null);
  assert.equal(ck.drawGeneratedFill(null, {}, () => assert.fail('no replay without a target')), false);
  assert.equal(ck.penEffectTarget(), null);
  assert.equal(ck.drawPenEffect(null, {}, () => assert.fail('no replay without a target'),
    () => assert.fail('no backdrop clip without a target')), false);
  for (const [name, method] of Object.entries(ck)) {
    assert.equal(method.name, name);
    assert.deepEqual(Object.getOwnPropertyDescriptor(ck, name), {
      configurable: true, enumerable: true, writable: true, value: method,
    });
  }
});

test('explicit linear gradient uses the passed line and respects the shape clip', async () => {
  const ck = await entry.opCkInit('placed-gradient');
  const canvas = surfaceForId.get('placed-gradient').getCanvas();
  const pixel = (x, y) => [...canvas.readPixels(x, y, {
    width: 1, height: 1, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
  })];
  const line = new Float32Array([10, 8, 30, 18]);
  const stops = new Float32Array([0, 1, 0, 0, 1, 1, 0, 0, 1, 1]);
  ck.clear(0, 0, 0, 0);
  ck.save();
  ck.clipRoundRect(2, 2, 44, 24, 8);
  ck.fillLinearGradientRect(2, 2, 44, 24, line, stops, 1);
  ck.restore();
  assert.deepEqual(pixel(2, 2), [0, 0, 0, 0]);
  for (const [x, y] of [[8, 16], [18, 12], [25, 18], [36, 18]]) {
    const t = Math.max(0, Math.min(1, ((x + 0.5 - 10) * 20 + (y + 0.5 - 8) * 10) / 500));
    const expected = [255 * (1 - t), 0, 255 * t, 255];
    const actual = pixel(x, y);
    assert(actual.every((c, i) => Math.abs(c - expected[i]) <= 1), `${x},${y}: ${actual} != ${expected}`);
  }
});

test('fitted SVG path clip combines intersection or difference with the authored fill rule', async () => {
  const ck = await entry.opCkInit('path-clip');
  const canvas = surfaceForId.get('path-clip').getCanvas();
  const alpha = (x, y) => canvas.readPixels(x, y, {
    width: 1, height: 1, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
  })[3];
  const d = 'M0 0H36V24H0Z M12 8H24V16H12Z';
  for (const [flags, expected] of [
    [0, [0, 255, 255]], [1, [0, 255, 0]], [2, [255, 0, 0]], [3, [255, 0, 255]],
  ]) {
    ck.clear(0, 0, 0, 0);
    ck.save();
    ck.clipSvgPathInRect(d, 4, 4, 36, 24, flags);
    ck.fillRect(0, 0, 48, 32, 1, 0, 0, 1);
    ck.restore();
    assert.deepEqual([alpha(1, 1), alpha(10, 10), alpha(22, 16)], expected);
    ck.fillRect(0, 0, 48, 32, 0, 1, 0, 1);
    assert.deepEqual([alpha(1, 1), alpha(10, 10), alpha(22, 16)], [255, 255, 255]);
  }
});

test('single-weight CanvasKit emulates native bold without doubling alpha or a real Medium face', async () => {
  const ck = await entry.opCkInit('font-weight');
  const medium = await readFile(new URL('../../op-host-desktop/assets/fonts/DMMono-Medium.ttf', import.meta.url));
  const family = 'Weight witness', content = 'WOW O', size = 51;
  const surface = ck.createExportSurface(280, 84);
  const measure = weight => ck.measureTextFamilyStyled(content, family, size, weight, false);
  const draw = (weight, alpha = 1) => {
    ck.withExportSurface(surface, () => {
      ck.clear(0, 0, 0, 0);
      ck.drawText(content, family, 8, 60, size, weight, false, 1, 1, 1, alpha);
    });
    const pixels = ck.readExportSurface(surface, 280, 84);
    return pixels.filter((_, i) => i % 4 === 3);
  };
  const sum = pixels => pixels.reduce((a, v) => a + v, 0);
  try {
    assert(ck.registerBundledFont(family, stockInter));
    assert(Math.abs(measure(700) / measure(400) - 1.03) < 0.00005);
    assert.equal(measure(599), measure(400));
    const regular = draw(400);
    const bold = draw(700);
    assert(sum(bold) > sum(regular) * 1.3, 'bold must expand actual ink');
    const half = draw(700, 0.5);
    assert(half.some(a => a === 128), 'translucent bold still has solid glyph interiors');
    assert(half.every((a, i) => Math.abs(a * 2 - bold[i]) <= 2), 'register alpha on the union once');
    assert.deepEqual(draw(400), regular, 'the next regular draw has no cached stroke');

    assert(ck.registerImportedFont(family, medium));
    assert.equal(measure(700), measure(400));
    assert.deepEqual(draw(700), draw(400), 'registered Medium is never outlined again');
    ck.removeImportedFont(family);
    assert.deepEqual(draw(700), bold, 'the bundled light face can be selected again');
  } finally {
    ck.deleteExportSurface(surface);
  }
});

test('geometry and text follow export, restore and resize without losing the registered face', async () => {
  const ck = await entry.opCkInit('lifecycle');
  const pixel = (x, y) => [...surfaceForId.get('lifecycle').getCanvas().readPixels(x, y, {
    width: 1, height: 1, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
  })];
  assert(ck.registerBundledFont('Inter', stockInter));
  const width = ck.measureTextFamilyStyled('Inter', 'Inter', 16, 400, false);
  assert(width > 0);
  ck.clear(0, 0, 0, 0);
  const exported = ck.createExportSurface(48, 32);
  const draw = () => {
    ck.fillRect(0, 0, 8, 8, 1, 0, 0, 1);
    ck.drawText('Inter', 'Inter', 9, 24, 16, 400, false, 0, 1, 0, 1);
  };
  try {
    assert.throws(() => ck.withExportSurface(exported, () => { draw(); throw Error('restore target'); }), /restore target/);
    assert.deepEqual(pixel(1, 1), [0, 0, 0, 0]);
    const pixels = ck.readExportSurface(exported, 48, 32);
    assert.deepEqual([...pixels.slice(0, 4)], [255, 0, 0, 255]);
    assert(pixels.some((channel, i) => i % 4 === 1 && channel > 0), 'Inter ink is in the export, not the editor');
    draw();
    assert.deepEqual(pixel(1, 1), [255, 0, 0, 255]);
    ck.resize(64, 40);
    ck.clear(0, 0, 0, 0);
    draw();
    assert.deepEqual(pixel(1, 1), [255, 0, 0, 255]);
    assert.equal(ck.measureTextFamilyStyled('Inter', 'Inter', 16, 400, false), width);
  } finally {
    ck.deleteExportSurface(exported);
  }
});

const baseline = process.env.OPENPENCIL_R115_BEFORE_JS;
const fontPath = process.env.OPENPENCIL_R115_PUBLIC_INTER;
test('R112 matched-face raw and snapped line ranges are identical to the pre-split bridge', {
  skip: !baseline && !fontPath,
}, async () => {
  assert(baseline && fontPath, 'give both the R112 monolith and the public TTF');
  const font = await readFile(fontPath);
  assert.equal(createHash('sha256').update(font).digest('hex'),
    '0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8');
  const before = await import(pathToFileURL(baseline));
  before.setImageCacheFactory(() => ({}));
  const oldBridge = await before.opCkInit('r112');
  const current = await entry.opCkInit('r115');
  assert(oldBridge.registerBundledFont('Inter', font));
  assert(current.registerBundledFont('Inter', font));
  const ranges = (ck, text, size, budget) => [...ck.measureCanvasEmergencyRanges(text, 'Inter', size, budget)];
  assert.deepEqual(ranges(current, 'Text for alignment', 16, 68), [0, 9, 9, 16, 16, 18]);
  assert.deepEqual(ranges(current, 'alignment', 16, Math.ceil(68.01)), [0, 8, 8, 9]);
  assert.deepEqual(ranges(current, 'alignment', 16, Math.ceil(74.01)), [0, 9]);
  for (const spec of probes.filter(s => !s.tracking)) {
    for (const width of spec.widths ?? []) {
      for (const budget of [width, Math.ceil(width)]) {
        assert.deepEqual(ranges(current, spec.text, spec.size, budget), ranges(oldBridge, spec.text, spec.size, budget),
          `${spec.id} at W${width} with budget ${budget}`);
      }
    }
  }
});
