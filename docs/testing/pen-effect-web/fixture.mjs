// Real bridge and CanvasKit WebGL2. Readback is confined to the witness.
import {opCkInit, setImageCacheFactory, setPenSdfFillFactory, setTexturePipelineFactory} from '/host/op_ck_bridge.js';
import {webImageCacheFactory} from '/host/op_ck_image_cache.js';
import {penSdfFillFactory} from '/host/op_ck_pen_sdf.js';
import {texturePipelineFactory} from '/host/op_ck_texture_pipeline.js';
import {check, same, near, kernels, greenBitmap, reader} from '/fill-fixture.mjs';

function packet(dpr, {
  receiver, origin, logical = [64, 48], crop = [-11, -7, 80, 60], zoom = 1,
  outer = true, cutIndex = 0, slots = [], kinds = [], extentSlots = [],
  opacity = 1, rootOpacity = 1, rootBlend = 0, backdropSigma = 0, frag,
}) {
  const [dx, dy, width, height] = crop;
  const [x, y] = origin;
  let density = dpr;
  while (density > 2 * zoom * dpr) density *= 0.5;
  density = Math.min(density, 2048 / Math.max(width, height));
  const captureTile = [width, height].map(n => Math.ceil(n * density));
  const fieldDensity = Math.min(captureTile[0] / width, 1024 / Math.max(width, height));
  const fieldTile = [width, height].map(n => Math.ceil(n * fieldDensity));
  const map = ([w, h]) => Float32Array.of(width / w, height / h, dx, dy);
  const textureExtents = slots.map(slot => extentSlots.includes(slot) ? slot + '_texelExtent' : null);
  const names = ['size'], values = [...logical];
  textureExtents.forEach((name, i) => {
    if (!name || (kinds[i] !== 0 && kinds[i] !== 3)) return;
    const pixels = kinds[i] === 0 ? captureTile : fieldTile;
    names.push(name);
    values.push(Math.round(pixels[0] * logical[0] / width), Math.round(pixels[1] * logical[1] / height));
  });
  const raster = density / zoom;
  return {
    receiver, cutIndex, outer, zoom, opacity, rootOpacity, rootBlend, backdropSigma, slots, names, textureExtents,
    logicalOrigin: Float32Array.from(origin),
    bounds: Float32Array.of(x + dx * zoom, y + dy * zoom, width * zoom, height * zoom),
    captureTile: Uint32Array.from(captureTile), objectToFragment: map(captureTile),
    paintToCapture: Float32Array.of(raster, raster, -x * raster - dx * density, -y * raster - dy * density),
    tile: Uint32Array.from(fieldTile), fieldToFragment: map(fieldTile),
    distanceUniforms: Float32Array.of(1 / fieldDensity, Math.hypot(...fieldTile) / fieldDensity),
    inputs: Uint32Array.from(kinds.flatMap(kind => [kind, kind === 2 ? 44 : 0, 0])),
    values: Float32Array.from(values), arities: Uint32Array.from(names.map(() => 2)),
    sksl: slots.map(slot => `uniform shader ${slot};\n`).join('') + 'uniform float2 size;\n'
      + textureExtents.filter(Boolean).map(name => `uniform float2 ${name};\n`).join('') + frag,
  };
}

function localInk(host, p, [x, y, w, h], rgba) {
  host.fillRect(p.logicalOrigin[0] + p.zoom * x, p.logicalOrigin[1] + p.zoom * y,
    w * p.zoom, h * p.zoom, ...rgba);
}

export async function verify(dpr) {
  setImageCacheFactory(webImageCacheFactory());
  setTexturePipelineFactory(texturePipelineFactory(), null);
  setPenSdfFillFactory(penSdfFillFactory(), await kernels());
  const host = await opCkInit('fixture');
  const element = document.getElementById('fixture');
  const gl = element.getContext('webgl2');
  check(gl && devicePixelRatio === dpr, 'real WebGL2 at the requested DPR');
  const debug = gl.getExtension('WEBGL_debug_renderer_info');
  const report = {
    dpr, gl: gl.getParameter(gl.VERSION),
    renderer: gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER),
  };
  const pixel = reader(gl, element.height, dpr);
  host.beginFrame();
  host.scale(dpr, dpr);
  host.clear(0.25, 0.5, 0.75, 1);
  const root = host.penEffectTarget();
  check(root, 'supported GPU root');

  const copy = packet(dpr, {
    receiver: 'rotated', origin: [82, 25], slots: ['ink'], kinds: [0], extentSlots: ['ink'],
    opacity: 0.75, rootOpacity: 0.5,
    frag: `half4 main(float2 p) {
      if (ink_texelExtent.x != size.x * ${dpr}.0 || ink_texelExtent.y != size.y * ${dpr}.0)
        return half4(0,1,0,1);
      return ink.eval(p.x > 20.0 && p.x < 28.0 ? p - float2(33,0) : p);
    }`,
  });
  const paintCopy = () => {
    check(host.penEffectTarget(), 'a fresh capability for Object replay');
    localInk(host, copy, [-10, 17, 18, 13], [1, 0, 0, 1]);
    return true;
  };
  host.save();
  host.clipRect(24, 18, 90, 66);
  host.rotate(90, 82, 25);
  check(host.drawPenEffect(root, copy, paintCopy), 'rotated clipped Object');
  host.restore();

  const common = {receiver: 'child-color', origin: [131, 30]};
  const prior = packet(dpr, {
    ...common, outer: false, slots: ['actualLower', 'ink'], kinds: [1, 0],
    extentSlots: ['actualLower', 'ink'], opacity: 0.8,
    frag: `half4 main(float2 p) {
      half a = ink.eval(p).a;
      if (actualLower_texelExtent.x != ${116 * dpr}.0 || actualLower_texelExtent.y != ${98 * dpr}.0
          || ink_texelExtent.x != size.x * ${dpr}.0) return half4(1,0,0,1);
      half4 bg = actualLower.eval(p);
      return half4(bg.r * a, 0, bg.b * a, a);
    }`,
  });
  const cut = packet(dpr, {
    ...common, cutIndex: 2, slots: ['ink', 'field', 'bitmap'], kinds: [0, 3, 2],
    extentSlots: ['ink', 'field', 'bitmap'], opacity: 0.75, rootOpacity: 0.5, rootBlend: 2,
    frag: `half4 main(float2 p) {
      half d = field.eval(p).r;
      if (ink_texelExtent.x != size.x * ${dpr}.0 || field_texelExtent.y != size.y * ${dpr}.0
          || bitmap_texelExtent.x != 4.0) return half4(1,0,0,1);
      return half4(d > 0.5 ? 0.8 : 0.2, bitmap.eval(p).g * 0.6, ink.eval(p).b, 1);
    }`,
  });
  check(host.decodeImage(44, 0, greenBitmap(), 4), 'resident bitmap');
  check(host.beginTextureLayer(true, 108, 12, 116, 98, true), 'compatible child color');
  host.fillRect(108, 12, 116, 98, 0.5, 0.5, 0.75, 1);
  host.fillRect(164, 12, 60, 98, 0.5, 0.5, 0.25, 1);
  const child = host.penEffectTarget();
  check(child && child !== root, 'distinct compatible child scope');
  check(!host.drawPenEffect(root, cut, () => check(false, 'wrong target did not decline')), 'wrong target');
  check(!host.drawPenEffect(host.penFillTarget(), cut, () => check(false, 'wrong port did not decline')), 'wrong port');
  host.save();
  host.clipRect(122, 25, 66, 49);
  host.rotate(180, 161, 56);
  let sourceCount = 0;
  const drawPrior = (inner) => {
    // Actual previous content becomes the alpha source for the outer SDF.
    sourceCount++;
    localInk(host, prior, [-5, 3, 37, 37], [0, 0, 1, 1]);
    localInk(host, prior, [41, 14, 17, 24], [0, 0, 1, 0.25]);
    return !!inner;
  };
  check(host.drawPenEffect(child, cut, () => {
    const earlier = host.penEffectTarget();
    check(earlier && earlier !== child, 'same-receiver cut binds a new Object scope');
    check(!host.drawPenEffect(child, prior, () => check(false, 'parent token used on Object')), 'parent token');
    check(!host.drawPenEffect(earlier, {...prior, cutIndex: cut.cutIndex}, () => false), 'nondecreasing cut');
    check(!host.drawPenEffect(earlier, {...prior, receiver: 'different-root'}, () => false), 'receiver mismatch');
    check(!host.drawPenEffect(earlier, {...prior, outer: true}, () => false), 'Object is not a lower scene');
    return host.drawPenEffect(earlier, prior, () => drawPrior(host.penEffectTarget()));
  }), 'nested SDF with inherited independent lower scene and bitmap');
  check(sourceCount === 1, 'one composited source per cut');
  host.restore();
  host.finishTextureLayer(1, 0, 0);
  check(!host.drawPenEffect(child, cut, () => false), 'spent child token');

  // Lower-scene filtering obeys the oval, not the shader's larger output.
  host.fillRect(225, 118, 75, 68, 0, 0, 0, 1);
  host.fillRect(243, 118, 57, 68, 1, 1, 1, 1);
  const blur = packet(dpr, {
    receiver: 'blur', origin: [231, 128], logical: [40, 32], crop: [-6, -6, 52, 44], backdropSigma: 4,
    frag: 'half4 main(float2 p) { return p.x < 0.0 ? half4(1,1,0,1) : half4(0); }',
  });
  const clipBackdrop = () => {
    check(!host.penEffectTarget(), 'output staging clip is not an effect scope');
    host.clipOval(231, 128, 40, 32);
    return true;
  };
  check(host.drawPenEffect(root, blur, null, clipBackdrop), 'blur under silhouette');

  // A direct signed-channel witness from actual rendered alpha.
  const signs = packet(dpr, {
    receiver: 'channels', origin: [31, 113], slots: ['field'], kinds: [3],
    frag: 'half4 main(float2 p) { half4 f = field.eval(p); return half4(0.5+f.r*0.034,0.5+f.g*0.36,0.5+f.b*0.36,f.a); }',
  });
  const paintSigns = () => {
    localInk(host, signs, [7, 11, 27, 29], [0.15, 0.7, 0.4, 1]);
    localInk(host, signs, [47, 13, 11, 18], [1, 0, 0, 0.25]);
    return true;
  };
  check(host.drawPenEffect(root, signs, paintSigns), 'subtree signed channels');

  const bad = packet(dpr, {
    receiver: 'rollback', origin: [146, 126], slots: ['field', 'missing'], kinds: [3, 2],
    frag: 'half4 main(float2 p) { return field.eval(p) + missing.eval(p); }',
  });
  bad.inputs[4] = 999;
  const body = () => { localInk(host, bad, [2, 2, 31, 38], [1, 1, 1, 1]); return true; };
  check(!host.drawPenEffect(root, bad, body), 'missing bitmap after F16 prepare aborts');
  check(!host.drawPenEffect(root, {...bad, slots: [...bad.slots].reverse()}, body), 'declared order');
  check(!host.drawPenEffect(root, {...bad, paintToCapture: [1, NaN, 0, 0]}, body), 'invalid raster map');
  check(!host.drawPenEffect(root, bad, () => {
    body();
    check(host.beginTextureLayer(true, 150, 132, 16, 18, false), 'scratch child');
    host.pushMaskSourceLayer(false);
    host.fillRect(150, 132, 16, 18, 1, 1, 1, 1);
    throw Error('replay abort');
  }), 'throwing replay unwinds temporary target and color child');
  check(host.penEffectTarget(), 'aborted scratch mask does not suppress the restored root');
  host.pushCompositeLayer(142, 120, 64, 64, 1, 0);
  check(!host.drawPenEffect(root, blur, null, () => check(false, 'unavailable lower scene')), 'legacy saveLayer declines backdrop');
  host.restore();
  host.fillRect(211, 173, 6, 6, 0, 1, 1, 1);
  host.endFrame();

  const padded = pixel(60, 20), shifted = pixel(60, 49), clipped = pixel(60, 16);
  near(padded, [136, 80, 119, 255], 'padded rotated Object, two alpha stages');
  near(shifted, [136, 80, 119, 255], 'Object still contains clipped source pixels');
  near(clipped, [64, 128, 191, 255], 'only visible draw obeys ancestor clip', 1);
  const positive = pixel(176, 60), lowAlpha = pixel(142, 60), childClip = pixel(119, 52);
  near(positive, [118, 109, 45, 255], 'SDF/rotated Backdrop/bitmap with Multiply and opacity', 4);
  near(lowAlpha, [90, 109, 130, 255], 'subthreshold staged alpha is outside', 4);
  near(childClip, [128, 128, 191, 255], 'visible child clip', 1);
  const blurred = pixel(243, 144), outsideBlur = pixel(243, 126), padding = pixel(228, 144);
  check(blurred[0] > 117 && blurred[0] < 164 && blurred[0] === blurred[1], 'actual filtered lower scene');
  same(outsideBlur, [255, 255, 255, 255], 'backdrop silhouette does not blur padding');
  same(padding, [255, 255, 0, 255], 'shader covers the padding past the backdrop silhouette');
  const left = pixel(36, 135), right = pixel(67, 135), top = pixel(51, 122), bottom = pixel(51, 155);
  check(left[0] < 126 && left[1] > 141 && right[0] < 126 && right[1] < 114,
    `signed distance and X derivative ${left} ${right}`);
  check(top[0] < 126 && top[2] < 114 && bottom[0] < 126 && bottom[2] > 141,
    `Y-up derivative ${top} ${bottom}`);
  near(pixel(154, 144), [64, 128, 191, 255], 'failed stages left pixels untouched', 1);
  same(pixel(213, 175), [0, 255, 255, 255], 'actual destination restored');
  report.samples = {padded, shifted, clipped, positive, lowAlpha, childClip, blurred, outsideBlur, padding,
    left, right, top, bottom};

  const lose = gl.getExtension('WEBGL_lose_context');
  check(lose, 'actual context loss supported');
  const lost = new Promise(resolve => element.addEventListener('webglcontextlost', resolve, {once: true}));
  check(!host.drawPenEffect(root, {...signs, backdropSigma: 2}, paintSigns, () => {
    lose.loseContext();
    return true;
  }), 'no commit on actual loss after preparing field, backdrop and consumer');
  await lost;
  check(gl.isContextLost() && !host.penEffectTarget() && !host.drawPenEffect(root, signs, paintSigns),
    'context loss invalidates target and generated resources');
  report.loss = true;
  return report;
}
