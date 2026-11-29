// Actual shipped CanvasKit bridge on a disposable WebGL context. Rust scope
// and scene dispatch are covered separately by the wasm browser fixture.
import { opCkInit, setImageCacheFactory, setPenSdfFillFactory, setTexturePipelineFactory } from '/host/op_ck_bridge.js';
import { webImageCacheFactory } from '/host/op_ck_image_cache.js';
import { penSdfFillFactory } from '/host/op_ck_pen_sdf.js';
import { texturePipelineFactory } from '/host/op_ck_texture_pipeline.js';

export const check = (condition, message) => { if (!condition) throw new Error(message); };
export const same = (value, expected, message) => check(JSON.stringify(value) === JSON.stringify(expected),
  `${message}: ${JSON.stringify(value)} ≠ ${JSON.stringify(expected)}`);
export const near = (value, expected, message, tolerance = 3) => check(value.every((n, i) => Math.abs(n - expected[i]) <= tolerance),
  `${message}: ${value} vs ${expected} ±${tolerance}`);

export async function kernels() {
  const layout = [
    ['analytic', 8, []], ['seed', 2, ['coverage']], ['jump', 1, ['seeds']],
    ['distance', 2, ['seeds', 'coverage']], ['gaussian', 2, ['distanceLayer']], ['scharr', 0, ['distanceLayer']],
  ];
  const source = async (name) => (await fetch(`/sksl/${name}`)).text();
  const coordinates = await source('coordinates');
  return Object.fromEntries(await Promise.all(layout.map(async ([name, uniformFloats, children]) => [name, {
    source: (['seed', 'jump', 'distance'].includes(name) ? coordinates : '') + await source(name),
    uniformFloats, children,
  }])));
}

function passFor(dpr, { bounds, slots, types, analytic, frag, extents = [], opacity = 1, blend = 0, zoom = 1 }) {
  const size = bounds.slice(2).map((x) => x / zoom);
  const density = Math.min(dpr, 1024 / Math.max(...size));
  const tile = size.map((x) => Math.ceil(x * density));
  const textureExtents = slots.map((slot) => extents.includes(slot) ? `${slot}_texelExtent` : null);
  const fieldExtents = textureExtents.filter((name, i) => name && types[i][0] === 3);
  const sksl = '// openpencil:pen-texture-extents-v1\n'
    + slots.map((name) => `uniform shader ${name};\n`).join('')
    + 'uniform float2 size;\n' + textureExtents.filter(Boolean).map((name) => `uniform float2 ${name};\n`).join('') + frag;
  return {
    bounds: Float32Array.from(bounds), zoom, sksl, slots, textureExtents,
    inputs: Uint32Array.from(types.flat()), names: ['size', ...fieldExtents],
    values: Float32Array.from([...size, ...fieldExtents.flatMap(() => tile)]),
    arities: Uint32Array.from([2, ...fieldExtents.map(() => 2)]), opacity, blend,
    tile: Uint32Array.from(tile), analytic: analytic ? Float32Array.from(analytic) : null,
    fieldToFragment: Float32Array.of(...size.map((x, i) => x / tile[i]), 0, 0),
    paintToCapture: Float32Array.of(...size.map((x, i) => tile[i] / x), 0, 0),
    distanceUniforms: Float32Array.of(1 / density, Math.hypot(...tile) / density),
  };
}

export function greenBitmap() {
  const pixel = document.createElement('canvas');
  pixel.width = 4;
  pixel.height = 4;
  const ctx = pixel.getContext('2d');
  ctx.fillStyle = '#00ff00';
  ctx.fillRect(0, 0, 4, 4);
  return Uint8Array.from(atob(pixel.toDataURL().split(',')[1]), (char) => char.charCodeAt(0));
}

export function reader(gl, h, dpr) {
  // Only the fixture reads the backbuffer. The production port does not.
  return (x, y) => {
    const prior = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
    const bytes = new Uint8Array(4);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, null);
    gl.readPixels(Math.floor(x * dpr), h - Math.floor(y * dpr) - 1, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, prior);
    return [...bytes];
  };
}

export async function verify(dpr) {
  setImageCacheFactory(webImageCacheFactory());
  setTexturePipelineFactory(texturePipelineFactory(), null);
  setPenSdfFillFactory(penSdfFillFactory(), await kernels());
  const host = await opCkInit('fixture');
  const canvas = document.getElementById('fixture');
  const gl = canvas.getContext('webgl2');
  check(gl && devicePixelRatio === dpr, 'real WebGL2 at requested DPR');
  const debug = gl.getExtension('WEBGL_debug_renderer_info');
  const report = {
    dpr, gl: gl.getParameter(gl.VERSION), renderer: gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER),
  };
  host.beginFrame();
  host.scale(dpr, dpr);
  host.clear(0, 0, 0, 1);
  const root = host.penFillTarget();
  check(root, 'live GPU root target');

  const analytic = passFor(dpr, {
    bounds: [8, 10, 64, 48], slots: ['field'], types: [[3, 0, 0]], extents: ['field'],
    analytic: [18, 22.5, 12, 14.5, 1 / dpr, 1 / dpr, 0, 0],
    frag: `half4 main(float2 p) { float2 q = min(p, size); float4 f = float4(field.eval(q));
      return half4(0.5 + f.r * 0.04, 0.5 + f.g * 0.4, 0.5 + f.b * 0.4, f.a * (field_texelExtent.x >= size.x ? 1 : 0)); }`,
  });
  host.save();
  host.clipRect(10, 12, 58, 44);
  check(host.drawGeneratedFill(root, analytic), 'analytic root pass');
  host.restore();

  host.save();
  host.clipRect(305, 162, 10, 10);
  host.pushMaskSourceLayer(false);
  check(!host.penFillTarget() && !host.drawGeneratedFill(root, analytic), 'ink mask rejects the root token');
  check(host.beginTextureLayer(true, 305, 162, 10, 10, false), 'color child inside ink mask');
  check(!host.penFillTarget(), 'ink mask cannot opt in a color descendant');
  host.finishTextureLayer(1, 0, 0);
  host.restore();
  host.restore();
  check(host.penFillTarget(), 'mask scope restores the parent color capability');

  const shape = 'M0 0 H64.25 V48.5 H0 Z M18 12 H44 V33 H18 Z';
  const zoom = 1.25;
  const bounds = [90, 20, 64.25 * zoom, 48.5 * zoom];
  const colorWidth = Math.round(bounds[2] * dpr);
  const mixed = passFor(dpr, {
    bounds, zoom, slots: ['front', 'field', 'behind', 'tint', 'alsoField'],
    types: [[0, 0, 0], [3, 0, 0], [1, 0, 0], [2, 44, 0], [3, 0, 0]],
    extents: ['front', 'field', 'behind', 'tint'], opacity: 0.75, blend: 2,
    frag: `half4 main(float2 p) { p = min(p, size);
      float good = float(field.eval(p).r) > 0.5 && float(alsoField.eval(float2(31,22)).r) < 0.0
        && field_texelExtent.x >= size.x && front_texelExtent.x == ${colorWidth}.0
        && behind_texelExtent.x == ${colorWidth}.0 && tint_texelExtent.x == 4.0 ? 1.0 : 0.0;
      return half4(front.eval(p).r, tint.eval(p).g * good, behind.eval(p).b, 1); }`,
  });
  check(host.decodeImage(44, 0, greenBitmap(), 4), 'resident ordinary bitmap');
  check(host.beginTextureLayer(false, 0, 0, 0, 0, false), 'parent color target');
  host.fillRect(80, 12, 85, 65, 0, 0, 1, 1);
  check(host.beginTextureLayer(true, ...bounds, true), 'fill capture with independent backdrop');
  host.fillRect(...bounds, 0.25, 0.25, 0.25, 1);
  const child = host.penFillTarget();
  check(child && child !== root, 'nested color target');
  const replayShape = () => {
    check(!host.penFillTarget(), 'detached coverage is not a color capability');
    host.fillSvgPathInRect(shape, 0, 0, 64.25, 48.5, true, 1, 1, 1, 1);
  };
  host.save();
  host.clipSvgPathInRect(shape, ...bounds, true);
  check(!host.drawGeneratedFill(root, mixed, replayShape), 'parent capability must fail on the child');
  check(!host.drawGeneratedFill(child, { ...mixed, slots: [...mixed.slots].reverse() }, replayShape), 'wrong declared order');
  check(host.drawGeneratedFill(child, mixed, replayShape), 'mixed signed field + source + backdrop + image');
  host.restore();
  host.finishTextureLayer(0.5, 0, 0);
  check(!host.drawGeneratedFill(child, mixed, replayShape), 'spent child cannot draw into its parent');
  host.finishTextureLayer(1, 0, 0);
  check(!host.drawGeneratedFill(root, mixed, replayShape), 'root cannot fabricate PreviousFill or Backdrop');

  const text = passFor(dpr, {
    bounds: [176, 10, 86.25, 68.5], slots: ['field'], types: [[3, 0, 0]],
    frag: 'half4 main(float2 p) { return field.eval(min(p,size)).r > 0.0 ? half4(0,1,0,1) : half4(1,0,0,1); }',
  });
  check(host.drawGeneratedFill(root, text, () => {
    host.drawText('O', 'Arial', 4, 60, 64, 900, false, 1, 1, 1, 1);
  }), 'real browser glyph replay');

  const bad = passFor(dpr, {
    bounds: [8, 100, 64, 48], slots: ['field', 'missing'], types: [[3, 0, 0], [2, 999, 0]],
    frag: 'half4 main(float2 p) { return missing.eval(p) + field.eval(min(p,size)); }',
  });
  const noCommit = () => host.fillRect(0, 0, 64, 48, 1, 1, 1, 1);
  check(!host.drawGeneratedFill(root, bad, noCommit), 'missing bitmap after real field prepare aborts');
  const withBitmap = { ...bad, inputs: Uint32Array.of(3, 0, 0, 2, 44, 0) };
  check(!host.drawGeneratedFill(root, { ...withBitmap, sksl: withBitmap.sksl.replace('return ', 'uncompilable ') }, noCommit), 'invalid consumer aborts');
  check(!host.drawGeneratedFill(root, { ...withBitmap, sksl: withBitmap.sksl.replace('half4 main', 'uniform float withheld;\nhalf4 main').replace('return ', 'return withheld * ') }, noCommit), 'missing reflected uniform aborts');
  check(!host.drawGeneratedFill(root, bad, () => { noCommit(); throw new Error('coverage abort'); }), 'throwing replay aborts');
  check(!host.drawGeneratedFill(root, { ...bad, arities: Uint32Array.of(1) }, noCommit), 'malformed uniform payload aborts');
  host.fillRect(86, 100, 4, 4, 0, 1, 1, 1);
  host.endFrame();

  const pixel = reader(gl, canvas.height, dpr);
  const left = pixel(12.75, 32.5);
  const right = pixel(40.75, 32.5);
  const inside = pixel(20.75, 32.5);
  const top = pixel(26.25, 16.75);
  const bottom = pixel(26.25, 52.75);
  check(left[0] < 124 && left[1] > 165 && right[0] < 124 && right[1] < 90,
    `signed R/G at both edges ${left} ${right}`);
  check(inside[0] > 165 && top[2] < 90 && bottom[2] > 165, `R/B signs ${inside} ${top} ${bottom}`);
  same(pixel(9, 29), [0, 0, 0, 255], 'existing output clip');
  near(pixel(100.5, 55.5), [14, 32, 159, 255], 'independent inputs with Multiply and outer opacity');
  near(pixel(120.5, 42.5), [32, 32, 159, 255], 'even-odd output keeps PreviousFill at hole');
  same(pixel(85, 30), [0, 0, 255, 255], 'outside the composited tile');
  let green = 0;
  let red = 0;
  for (let y = 20; y < 71; y += 2) for (let x = 179; x < 240; x += 2) {
    const [r, g] = pixel(x, y);
    if (g > 240 && r < 10) green++;
    if (r > 240 && g < 10) red++;
  }
  check(green > 5 && red > 40, `nonrectangular signed glyph mask ${green}/${red}`);
  same(pixel(21, 110), [0, 0, 0, 255], 'rejected stages leave destination unchanged');
  same(pixel(87.5, 101.5), [0, 255, 255, 255], 'active canvas restored after failure');
  report.samples = { left, right, inside, top, bottom, mixed: pixel(100.5, 55.5), hole: pixel(120.5, 42.5), glyphProbes: { green, red } };

  host.resize(canvas.width, canvas.height);
  const fresh = host.penFillTarget();
  check(fresh && !host.drawGeneratedFill(root, analytic), 'resize invalidates a prior target token');

  const lose = gl.getExtension('WEBGL_lose_context');
  check(lose, 'real context loss support');
  const lost = new Promise((resolve) => canvas.addEventListener('webglcontextlost', resolve, { once: true }));
  let lostDuringReplay = false;
  check(!host.drawGeneratedFill(fresh, text, () => {
    host.drawText('O', 'Arial', 4, 60, 64, 900, false, 1, 1, 1, 1);
    lose.loseContext();
    lostDuringReplay = gl.isContextLost();
  }) && lostDuringReplay, 'context loss leaves detached replay without committing');
  await lost;
  check(gl.isContextLost() && !host.penFillTarget() && !host.drawGeneratedFill(fresh, analytic), 'lost context releases capability');
  report.contextLossDeclined = true;
  return report;
}
