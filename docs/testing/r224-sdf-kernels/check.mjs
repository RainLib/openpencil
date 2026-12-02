// Execute the production SkSL stages in the vendored raster RuntimeEffect.
// This test reads the measured R222 samples, not any Pen application code.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

assert.ok(globalThis.Float16Array, 'Use Node 24+ to inspect signed half-float pixels');
const kit = new URL('../../../crates/op-host-web/assets/canvaskit/', import.meta.url);
const init = createRequire(import.meta.url)(fileURLToPath(new URL('canvaskit.js', kit)));
const CK = await init({ wasmBinary: readFileSync(new URL('canvaskit.wasm', kit)) });
const witness = JSON.parse(readFileSync(new URL('witness.json', import.meta.url), 'utf8'));
const root = CK.MakeSurface(1, 1);
const f16 = CK.ColorType.RGBA_F16;

const sksl = (name) => readFileSync(
  new URL(`../../../crates/op-editor-ui/src/pen_sdf/${name}.sksl`, import.meta.url), 'utf8',
);
const programs = new Map();
for (const [name, nUniforms, nChildren] of [
  ['analytic', 8, 0], ['seed', 2, 1], ['jump', 1, 1],
  ['distance', 2, 2], ['gaussian', 2, 1], ['scharr', 0, 1],
]) {
  const prefix = ['seed', 'jump', 'distance'].includes(name) ? sksl('coordinates') : '';
  const effect = CK.RuntimeEffect.Make(prefix + sksl(name));
  assert.ok(effect, `${name} SkSL must compile`);
  programs.set(name, { effect, nUniforms, nChildren });
}

function info([width, height], colorType) {
  return { width, height, colorType, alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB };
}

function surface(dims, colorType = f16) {
  const s = root.makeSurface(info(dims, colorType));
  assert.ok(s, `allocate ${dims} tile`);
  return s;
}

function read(image) {
  const pixels = image.readPixels(0, 0, info([image.width(), image.height()], f16));
  assert.ok(pixels, 'read RGBA_F16 without conversion');
  return new Float16Array(pixels.buffer, pixels.byteOffset, pixels.byteLength / 2);
}

function checkedSample(field, width, [x, y]) {
  const i = (y * width + x) * 4;
  return Array.from(field.subarray(i, i + 4), (x) => x === 0 ? 0 : x);
}

function run(target, name, uniforms, children = []) {
  const { effect, nUniforms, nChildren } = programs.get(name);
  assert.equal(uniforms.length, nUniforms);
  assert.equal(children.length, nChildren);
  const bound = children.map(({ image, coverage, matrix }) =>
    image.makeShaderOptions(CK.TileMode.Clamp, CK.TileMode.Clamp,
      coverage ? CK.FilterMode.Linear : CK.FilterMode.Nearest, CK.MipmapMode.None, matrix));
  assert.ok(bound.every(Boolean));
  const shader = effect.makeShaderWithChildren(Float32Array.from(uniforms), bound);
  assert.ok(shader, `bind ${name} uniforms and children`);
  const paint = new CK.Paint();
  paint.setShader(shader);
  paint.setBlendMode(CK.BlendMode.Src);
  target.getCanvas().drawPaint(paint);
  const snapshot = target.makeImageSnapshot();
  for (const obj of [paint, shader, ...bound]) obj.delete();
  assert.ok(snapshot);
  return snapshot;
}

function analytic(bounds, density, { size = witness.size, origin = [0, 0], radius = 0, oval = false } = {}) {
  const dims = size.map((v) => Math.ceil(v * density));
  const [x, y, r, b] = bounds;
  const uniforms = [
    (x + r) / 2 - origin[0], (y + b) / 2 - origin[1],
    (r - x) / 2, (b - y) / 2,
    ...size.map((v, i) => v / dims[i]), radius, +oval,
  ];
  const tile = surface(dims);
  const img = run(tile, 'analytic', uniforms);
  const pixels = read(img);
  img.delete();
  tile.delete();
  return pixels;
}

function makeCoverage(density, { ink = [0, 0, 0], shift = 0, clipped = false,
  blank = false, dims = witness.size.map((x) => x * density), layers } = {}) {
  const tile = surface(dims, CK.ColorType.RGBA_8888);
  const c = tile.getCanvas();
  const p = new CK.Paint();
  c.clear(CK.TRANSPARENT);
  c.scale(density, density);
  p.setAntiAlias(true);
  if (clipped) c.clipRect(witness.hole, CK.ClipOp.Difference, true);
  if (!blank) {
    const [left, ...rest] = witness.rect;
    const primary = [[left + shift, ...rest], 1];
    for (const [rect, opacity] of layers ?? (clipped
      ? [primary] : [primary, witness.secondary, witness.belowThreshold])) {
      p.setColor(CK.Color4f(...ink, opacity));
      c.drawRect(rect, p);
    }
  }
  const img = tile.makeImageSnapshot();
  p.delete();
  tile.delete();
  return img;
}

function alphaField(density, { captureDensity = density, ...options } = {}) {
  const coverage = makeCoverage(captureDensity, options);
  const dims = witness.size.map((v) => Math.ceil(v * density));
  const alpha = {
    image: coverage,
    coverage: true,
    matrix: CK.Matrix.scaled(dims[0] / coverage.width(), dims[1] / coverage.height()),
  };
  const tiles = [surface(dims), surface(dims)];
  let next = 0;
  let img = null;
  function pass(name, uniforms, tail = []) {
    const old = img;
    img = run(tiles[next], name, uniforms, old ? [{ image: old }, ...tail] : tail);
    old?.delete();
    next ^= 1;
  }
  pass('seed', dims, [alpha]);
  for (let jump = 2 ** Math.floor(Math.log2(Math.max(...dims))); jump > 0; jump >>= 1) {
    pass('jump', [jump]);
  }
  pass('distance', [1 / density, Math.hypot(...dims) / density], [alpha]);
  pass('gaussian', [1, 0]);
  pass('gaussian', [0, 1]);
  pass('scharr', []);
  const out = read(img);
  for (const x of [img, coverage, ...tiles]) x.delete();
  return out;
}

const results = {};
function compare(label, field, width, cases, limits) {
  const worst = [0, 0, 0, 0];
  for (const [xy, ref] of cases) {
    const actual = checkedSample(field, width, xy);
    assert.equal(actual.length, 4);
    for (let i = 0; i < 4; i++) worst[i] = Math.max(worst[i], Math.abs(actual[i] - ref[i]));
  }
  results[label] = {
    points: cases.length,
    worstAbsError: worst,
    lastSample: checkedSample(field, width, cases.at(-1)[0]),
  };
  assert.ok(worst.every((e, i) => e <= limits[i]),
    `${label} max error ${worst.join(', ')} exceeds ${limits.join(', ')}`);
  for (let i = 0; i < field.length; i += 4) {
    assert.ok(Number.isFinite(field[i]) && Number.isFinite(field[i + 1]) && Number.isFinite(field[i + 2]));
    assert.equal(field[i + 3], 1, `${label} is opaque data even outside the shape`);
  }
}

const [w] = witness.size;
const exact = [0, 0, 0, 0];
const alphaLimits = [0.05, 0.01, 0.01, 0];
const rect = analytic(witness.rect, 1);
compare('rect 1x', rect, w, witness.fill1x, exact);
compare('rect 2x', analytic(witness.rect, 2), 2 * w, witness.fill2x, exact);
const origin = [-11, -7];
const translated = witness.rect.map((v, i) => v + origin[i % 2]);
assert.deepEqual(analytic(translated, 1, { origin }), rect, 'rebasing both crop and vector shape is invariant');

const effect = alphaField(1);
compare('alpha 1x', effect, w, witness.alpha1x, alphaLimits);
compare('alpha 2x', alphaField(2), 2 * w, witness.alpha2x, [0.002, 0.002, 0.002, 0]);
assert.deepEqual(alphaField(1, { ink: [1, 0, 0] }), effect, 'RGB cannot influence distance or derivatives');
assert.deepEqual(alphaField(1, { captureDensity: 2 }), effect, 'aligned 2× coverage resamples to identical 1× seeds');
const fractional = alphaField(1, { shift: 0.25 });
compare('alpha fractional edge', fractional, w, witness.fractional1x, alphaLimits);
assert.ok(checkedSample(fractional, w, [6, 22])[0] < checkedSample(effect, w, [6, 22])[0]);
compare('vector difference clip fallback', alphaField(1, { clipped: true }), w, witness.hole1x, alphaLimits);

// Outside a rounded corner and the axes of a circle/oval exercise both
// analytic distance paths independently of the R222 measurement.
const rr = analytic(witness.rect, 1, { radius: 4 });
compare('round rect', rr, w, [[[6, 8], [4 - Math.hypot(3.5, 3.5), Math.SQRT1_2, -Math.SQRT1_2, 1]]],
  [0.001, 0.001, 0.001, 0]);
compare('circle', analytic([5, 5, 22, 22], 1, { oval: true }), w,
  [[[13, 13], [8.5, 0, 0, 1]], [[13, 4], [-0.5, 0, -1, 1]]], exact);
const tallBounds = [9, 5, 18, 36];
const wideBounds = [11, 8, 52, 21];
const tall = analytic(tallBounds, 1, { oval: true });
const wide = analytic(wideBounds, 1, { oval: true });
compare('ellipse with vertical major axis', tall, w,
  [[[13, 20], [4.5, 0, 0, 1]], [[8, 20], [-0.5, 1, 0, 1]], [[13, 36], [-0.5, 0, 1, 1]]], exact);

// Dense contour search is independent of the shader's ellipse root solve.
function ellipseOracle([left, top, right, bottom], [x, y]) {
  const a = (right - left) / 2;
  const b = (bottom - top) / 2;
  x += 0.5 - (left + right) / 2;
  y += 0.5 - (top + bottom) / 2;
  let nearest = Infinity;
  let gx;
  let gy;
  for (let i = 0; i < 32768; i++) {
    const t = i * 2 * Math.PI / 32768;
    const c = Math.cos(t);
    const s = Math.sin(t);
    const d = (a * c - x) ** 2 + (b * s - y) ** 2;
    if (d < nearest) {
      nearest = d;
      const norm = Math.hypot(c / a, s / b);
      gx = -c / a / norm;
      gy = s / b / norm;
    }
  }
  const sign = (x / a) ** 2 + (y / b) ** 2 <= 1 ? 1 : -1;
  return [sign * Math.sqrt(nearest), gx, gy, 1];
}
for (const [label, field, bounds, coords] of [
  ['oblique tall ellipse', tall, tallBounds, [[10, 6], [16, 12], [11, 32], [20, 34]]],
  ['oblique wide ellipse', wide, wideBounds, [[13, 15], [47, 16], [14, 5], [45, 25]]],
]) {
  compare(label, field, w, coords.map((xy) => [xy, ellipseOracle(bounds, xy)]), [0.006, 0.001, 0.001, 0]);
}
compare('axis pitch after ceil', analytic([1, 1, 8, 6], 1.5, { size: [9.8, 7.1] }), 15,
  [[[1, 5], [-0.02, 9.8 / 15, 0, 1]]], [0.001, 0.001, 0.001, 0]);

const blank = alphaField(1, { blank: true });
compare('empty-mask fallback', blank, w, [[[0, 0], [-80, 0, 0, 1]]], exact);
const cap = [1024, 3];
const capInput = makeCoverage(1, { dims: cap, layers: [[[1020, 0, 1024, 3], 1]] });
const capTile = surface(cap);
const capSeeds = run(capTile, 'seed', cap, [{ image: capInput, coverage: true }]);
assert.deepEqual(checkedSample(read(capSeeds), 1024, [1023, 1]), [1024, 1, 512, 1],
  'the F16 seed packing keeps 10-bit fractional data and the full 1024 edge');
for (const item of [capSeeds, capInput, capTile, root]) item.delete();
for (const { effect } of programs.values()) effect.delete();

const bytes = new Uint8Array(effect.buffer, effect.byteOffset, effect.byteLength);
console.log(JSON.stringify({ results, alpha1xF16: createHash('sha256').update(bytes).digest('hex') }, null, 2));
