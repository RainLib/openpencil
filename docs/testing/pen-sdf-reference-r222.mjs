// Run against the pinned public chunk, never the editor bootstrap.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { runInNewContext } from 'node:vm';

const bundle = process.argv[2];
if (!bundle || typeof Float16Array === 'undefined') {
  throw new Error('Usage (Node 24+): node pen-sdf-reference-r222.mjs <2706-aec131992ef8fa80.js>');
}
const bytes = readFileSync(bundle);
const sha256 = (data) => createHash('sha256').update(data).digest('hex');
assert.equal(sha256(bytes), 'bcd77ac45c3bd2f5ad4e6c827e231c76576af2674fe75f004973435c32563bbe');
function slice(start, end) {
  const lo = bytes.indexOf(start);
  const hi = bytes.indexOf(end, lo + start.length);
  assert.ok(lo >= 0 && hi > lo, start);
  return bytes.subarray(lo, hi).toString();
}

// Only these individual routines are evaluated. No browser, account, DOM,
// network, editor bootstrap, or other Pen modules run. The original bytes
// stay outside the repo. All images and paths below are synthetic.
const kit = new URL('../../crates/op-host-web/assets/canvaskit/', import.meta.url);
const init = createRequire(import.meta.url)(fileURLToPath(new URL('canvaskit.js', kit)));
const ck = await init({ wasmBinary: readFileSync(new URL('canvaskit.wasm', kit)) });
const root = ck.MakeSurface(1, 1);
const srgb = ck.ColorSpace.SRGB;
const premul = ck.AlphaType.Premul;
const format = (width, height, colorType) => ({ width, height, colorType, alphaType: premul, colorSpace: srgb });
const surface = (w, h, type) => root.makeSurface(format(w, h, type));

// Adapt the Pen-only CanvasKit method signatures to the repo's vendored
// raster CanvasKit. Pen's distance/gradient kernels are not substituted.
const o = Object.create(ck);
o.Surface = {
  MakeSurfaceWithInfo(info) {
    const s = root.makeSurface({ ...info, alphaType: premul, colorSpace: srgb });
    assert.ok(s);
    const c = s.getCanvas();
    return {
      getCanvas: () => ({
        clear: (r, g, b, a) => c.clear(ck.Color4f(r, g, b, a)),
        drawImageRect: (image, src, dst, paint, _strict, filter, mip) =>
          c.drawImageRectOptions(image, src, dst, filter, mip, paint ?? null),
        writePixels: (...args) => c.writePixels(...args),
        save: () => c.save(),
        scale: (...args) => c.scale(...args),
        clipPath: (...args) => c.clipPath(...args),
        drawPath: (...args) => c.drawPath(...args),
        restore: () => c.restore(),
      }),
      makeImageSnapshot() {
        const image = s.makeImageSnapshot();
        const read = image.readPixels.bind(image);
        image.readPixels = (x, y, info) => {
          const spec = { colorSpace: srgb, ...info };
          if (info.colorType !== ck.ColorType.Alpha_8) return read(x, y, spec);
          // The vendored JS readback helper needs explicit Alpha8 storage/stride.
          const pixels = ck.Malloc(Uint8Array, info.width * info.height);
          try { return read(x, y, spec, pixels, info.width)?.slice(); }
          finally { ck.Free(pixels); }
        };
        return image;
      },
      delete: () => s.delete(),
    };
  },
};
const rect = (minX, minY, width, height) => ({
  minX, minY, width, height, maxX: minX + width, maxY: minY + height,
});
const pen = runInNewContext([
  slice('class yH{', 'let yQ='),
  slice('function fN(', 'class fD{'),
  `const binding = ({${slice('makeNodeShader(e,t,n,a,i,r,s,l){', 'renderShaderEffect(e,t,n,a,i){')}});`,
  '({ Sdf: yH, tileSize: yJ, captureSize: fN, bind: binding.makeNodeShader })',
].join('\n'), {
  o, nA: { yL: (a, b, eps) => Math.abs(a - b) < eps, hI: (a, b) => a / b },
  ao: { c: { MakeXYWH: rect } },
}, { timeout: 2000 });
const renderer = new pen.Sdf(null);
const [width, height] = [64, 48];
const box = [6, 8, 30, 37];
const analyticRect = { isRect: () => box };
const f16 = ck.ColorType.RGBA_F16;

function makeMask(scale, ink, shifted = 0) {
  const s = surface(width * scale, height * scale, ck.ColorType.RGBA_8888);
  const p = new ck.Paint();
  const c = s.getCanvas();
  c.clear(ck.TRANSPARENT);
  c.scale(scale, scale);
  p.setAntiAlias(true);
  for (const [bounds, alpha] of [
    [[box[0] + shifted, ...box.slice(1)], 1],
    [[41, 5, 58, 19], 0.75],
    [[41, 30, 58, 43], 0.25],
  ]) {
    p.setColor(ck.Color4f(...ink, alpha));
    c.drawRect(bounds, p);
  }
  const image = s.makeImageSnapshot();
  p.delete();
  s.delete();
  return image;
}

function readField(image) {
  assert.ok(image);
  const [w, h] = [image.width(), image.height()];
  const data = image.readPixels(0, 0, format(w, h, f16));
  assert.ok(data);
  const values = new Float16Array(data.buffer, data.byteOffset, w * h * 4);
  return (x, y) => Array.from(values.subarray(4 * (y * w + x), 4 * (y * w + x + 1)),
    (value) => Object.is(value, -0) ? 0 : value);
}

function sampleShader(image) {
  // Encode signed data only at the output, after binding a real CK image child.
  const s = surface(4, 1, f16);
  const child = image.makeShaderOptions(ck.TileMode.Clamp, ck.TileMode.Clamp, ck.FilterMode.Linear, ck.MipmapMode.None);
  const effect = ck.RuntimeEffect.Make(`
    uniform shader sdf;
    half4 main(float2 p) {
      // Clamp outside left, then sample halfway between outside/inside texels.
      float x = p.x < 1.0 ? -2.0 : (p.x < 2.0 ? 6.0 : (p.x < 3.0 ? 29.5 : 10.5));
      float4 v = sdf.eval(float2(x, 22.5));
      return half4(0.5 + v.r/32.0, 0.5 + v.g/4.0, 0.5 + v.b/4.0, v.a);
    }`);
  assert.ok(effect);
  const shader = effect.makeShaderWithChildren([], [child]);
  const paint = new ck.Paint();
  paint.setShader(shader);
  s.getCanvas().drawPaint(paint);
  const out = s.makeImageSnapshot();
  const sample = readField(out);
  const result = Array.from({ length: 4 }, (_, x) => sample(x, 0));
  for (const x of [out, paint, shader, effect, child, s]) x.delete();
  return result;
}

function observeBinding(property) {
  const local = rect(11, 13, width, height);
  const visual = rect(0, 6, 80, 60);
  const node = { localBounds: () => local, getVisualLocalBounds: () => visual };
  const metadata = { uniformSize: 0, uniforms: [{ type: 'resolution' }, { type: 'sdf', name: 'sdf' }] };
  const log = {};
  const texture = {
    width: () => property === 'fills' ? width : 160,
    height: () => property === 'fills' ? height : 120,
    getUniqueID: () => 1,
    makeShaderOptions: (x, y, filter, mip, matrix) => {
      assert.ok(x === ck.TileMode.Clamp && y === ck.TileMode.Clamp);
      assert.ok(filter === ck.FilterMode.Linear && mip === ck.MipmapMode.None);
      log.imageToVirtual = Array.from(matrix);
      return { delete() {} };
    },
  };
  const writer = {
    writeUniform(_, type, value) {
      if (type.type === 'resolution') log.resolution = Array.from(value);
      else log.virtualSize = [value.width, value.height];
    },
    getShader(...args) { log.outputBox = args[3]; },
  };
  pen.bind.call({ canvasDPI: 2, sceneManager: { camera: { zoom: 0.2 } } },
    node, writer, metadata, { property }, {}, 4, 0, (scale) => {
      log.requestedScale = scale;
      return { value: texture, unref() {} };
    });
  return log;
}

const shape = renderer.generateSDF(analyticRect, width, height, 1);
const shape2x = renderer.generateSDF(analyticRect, width, height, 2);
function pathRect([x0, y0, x1, y1]) {
  const p = new ck.Path();
  p.moveTo(x0, y0); p.lineTo(x1, y0); p.lineTo(x1, y1); p.lineTo(x0, y1); p.close();
  return p;
}
const path = pathRect(box);
const hole = pathRect([12, 15, 24, 30]);
const clippedShape = renderer.generateSDF(path, width, height, 1, { path: hole, op: ck.ClipOp.Difference });
const clippedSample = readField(clippedShape)(18, 22);
assert.ok(clippedSample[0] < 0, 'a clipped vector path enters the alpha fallback and keeps its hole');
path.delete();
hole.delete();
const mask = makeMask(1, [0, 0, 0]);
const coloredMask = makeMask(1, [1, 0, 0]);
const hiMask = makeMask(2, [0, 0, 0]);
const aaMask = makeMask(1, [0, 0, 0], 0.25);
const fromAlpha = (image) => renderer.generateSDFFromImage(image, width, height);
const effect = fromAlpha(mask);
const coloredEffect = fromAlpha(coloredMask);
const hiEffect = fromAlpha(hiMask);
const aaEffect = fromAlpha(aaMask);
const reads = [shape, shape2x, effect, coloredEffect, hiEffect, aaEffect].map(readField);
const [a, a2, e, red, e2, aa] = reads;
const points = [[2, 22], [5, 22], [6, 22], [10, 22], [29, 22], [30, 22],
  [18, 6], [18, 10], [18, 34], [18, 39], [49, 12], [49, 36]];
const fieldRows = points.map(([x, y]) => ({ xy: [x, y], fill: a(x, y), effect: e(x, y) }));
assert.deepEqual(a(5, 22), [-0.5, 1, 0, 1]);
assert.deepEqual(a(10, 22), [4.5, 1, 0, 1]);
assert.deepEqual(a(30, 22), [-0.5, -1, 0, 1]);
assert.deepEqual(a(18, 6), [-1.5, 0, -1, 1]);
assert.deepEqual(a(18, 39), [-2.5, 0, 1, 1]);
assert.deepEqual(a2(20, 44), [4.25, 0.5, 0, 1]);
assert.ok(e(5, 22)[0] < 0 && e(6, 22)[0] > 0);
assert.ok(e(49, 12)[0] > 0 && a(49, 12)[0] < 0 && e(49, 36)[0] < 0);
assert.ok(e(18, 6)[2] < 0 && e(18, 39)[2] > 0);
assert.ok(e(6, 22)[0] > aa(6, 22)[0]);
assert.ok(Math.abs(e(6, 22)[1] - 1) < 0.03 && Math.abs(e2(12, 44)[1] - 0.5) < 0.002,
  `effect gradients at 1× and 2×: ${e(6, 22)} vs ${e2(12, 44)}`);
for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
  assert.deepEqual(e(x, y), red(x, y), 'effect uses alpha, not RGB');
  assert.equal(e(x, y)[3], 1, 'SDF alpha is not the source coverage');
}

const boundFill = observeBinding('fills');
const boundEffect = observeBinding('effects');
assert.deepEqual(boundFill.outputBox, rect(0, 0, width, height));
assert.deepEqual(boundEffect.resolution, [width, height]);
assert.deepEqual(boundEffect.virtualSize, [128, 96]);
assert.deepEqual(boundEffect.imageToVirtual, [1, 0, 0, -22, 0, -1, 0, 110, 0, 0, 1, 0, 0, 0, 0, 1]);
assert.deepEqual(boundEffect.outputBox, rect(-11, -7, 80, 60));
assert.equal(boundEffect.requestedScale, 0.5);
const sampled = sampleShader(shape);
assert.deepEqual(sampled, [
  [0.328125, 0.75, 0.5, 1], [0.5, 0.75, 0.5, 1], [0.515625, 0.25, 0.5, 1], [0.640625, 0.75, 0.5, 1],
]);
const tileCap = { ...pen.tileSize(2048, 34, 4) };
const captureCap = Array.from(pen.captureSize(2048, 34, 4));
assert.deepEqual(tileCap, { sdfWidth: 1024, sdfHeight: 17, sdfScale: 0.5 });
assert.deepEqual(captureCap, [2048, 34, 1]);

console.log(JSON.stringify({
  fieldRows, effect2x: e2(12, 44), rect2x: a2(20, 44), fractionalAA: aa(6, 22), clippedSample, sampled,
  tileCap, captureCap,
  boundFill, boundEffect,
}, null, 2));
for (const image of [aaEffect, hiEffect, coloredEffect, effect, aaMask, hiMask, coloredMask, mask,
  clippedShape, shape2x, shape]) image.delete();
root.delete();
