// Thin CanvasKit FFI bridge for the Rust web shell.
//
// FFI glue only — flat, scalar-argument drawing functions the Rust
// `CanvasKitBackend` calls through wasm-bindgen. All drawing / layout / widget
// logic lives in Rust; this file just maps those calls onto CanvasKit
// `SkCanvas` ops. Depends on the compiled CanvasKit artifact
// (`/canvaskit/canvaskit.{js,wasm}`), not on any TS source.

import {
  createGeometry, opCkClampUnit, opCkCreateRuntimeEffectCache,
  opCkMakeRuntimeShader, opCkMakeRuntimeShaderForRect,
} from './op_ck_bridge_geometry.js';
import { createRasterText } from './op_ck_bridge_raster_text.js';
import { createText } from './op_ck_bridge_text.js';
import { createGoodiesVideoPainter } from './op_ck_bridge_video.js';

export {
  opCkBuildMeshGradientData, opCkCreateRuntimeEffectCache, opCkMakeRuntimeShader,
  opCkMakeRuntimeShaderForRect, opCkRuntimeEffectLocalMatrix,
} from './op_ck_bridge_geometry.js';
export { opCkQuantizeTextRasterScale } from './op_ck_bridge_raster_text.js';
export {
  opCkNormalizeFontFamilyName, opCkParseFontFamilyStack, opCkResolveRegisteredTypeface,
} from './op_ck_bridge_text.js';

function loadScript(src) {
  return new Promise((res, rej) => {
    if (window.CanvasKitInit) return res();
    const s = document.createElement('script');
    s.src = src;
    s.onload = res;
    s.onerror = () => rej(new Error('failed to load ' + src));
    document.head.appendChild(s);
  });
}

function copyBytes(u8) {
  return u8.buffer.slice(u8.byteOffset, u8.byteOffset + u8.byteLength);
}

let createWebImageCaches = null;
let createTexturePipeline = null;
let createPenSdfFill = null;
let createAdaptiveContrastMask = null;
let linearBurnShader = null;
const disposePenFillListener = new WeakMap();

export function setLinearBurnShader(sksl) {
  linearBurnShader = sksl;
}

export function setTexturePipelineFactory(factory, orderedShadowProgram) {
  createTexturePipeline = (CK, api) => factory(CK, api, orderedShadowProgram);
}

export function setPenSdfFillFactory(factory, kernels) {
  createPenSdfFill = (CK, api) => factory(CK, api, kernels);
}

export function setAdaptiveContrastMaskFactory(factory, blenderSksl) {
  createAdaptiveContrastMask = (CK, makeMask, displayScale) => factory(CK, makeMask, blenderSksl, displayScale);
}

export function setImageCacheFactory(factory) {
  createWebImageCaches = factory;
}

// Initialise CanvasKit on `canvasId`. Returns a bridge object the Rust backend
// drives. Text is rasterized with browser/system fonts by default; the Rust
// side can additionally register Local Font Access faces through
// registerSystemFont().
export async function opCkInit(canvasId) {
  await loadScript('/canvaskit/canvaskit.js');
  const CK = await CanvasKitInit({ locateFile: (f) => '/canvaskit/' + f });
  if (typeof createWebImageCaches !== 'function') {
    throw new Error('CanvasKit image cache factory was not configured');
  }
  let surface = CK.MakeWebGLCanvasSurface(canvasId);
  if (!surface) throw new Error('CanvasKit: MakeWebGLCanvasSurface returned null');
  let canvas = surface.getCanvas();
  const el = document.getElementById(canvasId);
  let goodiesMovies, invalidateMovies;
  const runtimeEffects = opCkCreateRuntimeEffectCache(CK);
  const makeRectShader = (sksl, names, values, arities, x, y, w, h) =>
    opCkMakeRuntimeShaderForRect(runtimeEffects.get(sksl), names, values, arities, x, y, w, h);
  const paintAdaptiveContrastMask = createAdaptiveContrastMask?.(
    CK, makeRectShader, () => el.ownerDocument?.defaultView?.devicePixelRatio,
  );

  const browserTextCanvas = document.createElement('canvas');
  const browserTextCtx = browserTextCanvas.getContext('2d', { willReadFrequently: true });
  const col = (r, g, b, a) => CK.Color4f(r, g, b, a);
  const isPaintStyle = (style) => Boolean(style && typeof style.value !== 'undefined');
  const setPaintStyle = (paint, style) => { if (isPaintStyle(style)) paint.setStyle(style); };
  // Long-lived fill/stroke paints reused across every plain-color primitive
  // draw (fillRect, fillRRect, ovals, lines, polygons, SVG path fills) —
  // a full-editor repaint issued hundreds of `new CK.Paint()` + `.delete()`
  // pairs per frame otherwise. Every `fillPaint`/`strokePaint` call resets
  // ALL mutable properties (color, antialias, style, stroke width/cap/join)
  // it ever sets, so no state leaks between unrelated call sites. Text also
  // restores any temporary alpha before returning. Callers must NOT `.delete()`
  // these two objects. One-off-effect paints (shaders, blend modes, mask
  // filters/blur) are excluded from this cache by design — see
  // `shaderPaint` and `fillInnerShadowSvgPath`'s `cut` paint.
  const cachedFillPaint = new CK.Paint();
  const cachedStrokePaint = new CK.Paint();
  const fillPaint = (r, g, b, a) => { const p = cachedFillPaint; p.setColor(col(r, g, b, a)); p.setAntiAlias(true); setPaintStyle(p, CK.PaintStyle.Fill); return p; };
  const strokePaint = (r, g, b, a, w) => { const p = cachedStrokePaint; p.setColor(col(r, g, b, a)); p.setAntiAlias(true); setPaintStyle(p, CK.PaintStyle.Stroke); p.setStrokeWidth(w); p.setStrokeCap(CK.StrokeCap.Round); p.setStrokeJoin(CK.StrokeJoin.Round); return p; };
  // Dedicated fill paint for nested draws (e.g. drawScriptRun inside drawText)
  // and for effects whose filters or blend state must not reach the cache.
  const allocFillPaint = (r, g, b, a) => { const p = new CK.Paint(); p.setColor(col(r, g, b, a)); p.setAntiAlias(true); setPaintStyle(p, CK.PaintStyle.Fill); return p; };

  // Resize, export and texture layers can all replace the active canvas.
  // Each module uses the current target and the same session paint cache.
  const getCanvas = () => canvas;
  const paints = { col, fillPaint, strokePaint, allocFillPaint, isPaintStyle, setPaintStyle };
  const raster = createRasterText(CK, getCanvas, col, browserTextCanvas, browserTextCtx);
  const text = createText(CK, getCanvas, copyBytes, paints, raster);
  const geometry = createGeometry(CK, getCanvas, paints, makeRectShader);

  const imageCaches = createWebImageCaches(CK);

  // Figma maps node-normalized coordinates to normalized image UV. Image
  // shaders consume the inverse, mapping image pixels into the destination
  // rect: node_rect * inverse(figma) * inverse(image_dimensions).
  const figmaImageLocalMatrix = (x, y, w, h, imageW, imageH, transform) => {
    if (transform.length !== 6 || !(w > 0) || !(h > 0) || !(imageW > 0) || !(imageH > 0)) return null;
    const [a, b, tx, c, d, ty] = transform;
    const det = a * d - b * c;
    if (!Number.isFinite(det) || Math.abs(det) <= Number.EPSILON) return null;
    const invDet = 1 / det;
    const ia = d * invDet;
    const ib = -b * invDet;
    const ic = -c * invDet;
    const id = a * invDet;
    const itx = (b * ty - d * tx) * invDet;
    const ity = (c * tx - a * ty) * invDet;
    return Float32Array.of(
      w * ia / imageW, w * ib / imageH, x + w * itx,
      h * ic / imageW, h * id / imageH, y + h * ity,
      0, 0, 1,
    );
  };

  const imageAdjustmentMatrix = (values) => {
    if (values.length !== 7 || values.every((v) => v === 0)) return null;
    const exp = values[0] / 100;
    const con = values[1] / 100;
    const sat = values[2] / 100;
    const temp = values[3] / 100;
    const tint = values[4] / 100;
    const hi = values[5] / 100;
    const sh = values[6] / 100;
    const e = 1 + exp * 1.5;
    const contrast = 1 + con;
    const contrastOffset = 0.5 * (1 - contrast);
    const saturation = 1 + sat;
    const [lr, lg, lb] = [0.2126, 0.7152, 0.0722];
    const [sr, sg, sb] = [(1 - saturation) * lr, (1 - saturation) * lg, (1 - saturation) * lb];
    const f = contrast * e;
    const common = (hi + sh * 0.5) * 0.1;
    return Float32Array.of(
      f * (sr + saturation), f * sg, f * sb, 0, contrastOffset + temp * 0.15 + common,
      f * sr, f * (sg + saturation), f * sb, 0, contrastOffset + tint * 0.15 + common,
      f * sr, f * sg, f * (sb + saturation), 0, contrastOffset - temp * 0.15 + common,
      0, 0, 0, 1, 0,
    );
  };

  const blendModes = [
    CK.BlendMode.SrcOver,
    CK.BlendMode.Darken,
    CK.BlendMode.Multiply,
    CK.BlendMode.Screen,
    CK.BlendMode.Overlay,
    CK.BlendMode.Lighten,
    CK.BlendMode.Difference,
    CK.BlendMode.Hue,
    CK.BlendMode.Saturation,
    CK.BlendMode.Color,
    CK.BlendMode.Luminosity,
    CK.BlendMode.SoftLight,
    CK.BlendMode.ColorDodge,
    CK.BlendMode.ColorBurn,
    CK.BlendMode.HardLight,
    CK.BlendMode.Exclusion,
    null, // Linear Burn uses the shared runtime blender.
    CK.BlendMode.Plus,
  ];
  let linearBurn;
  const setColorBlend = (paint, mode, strict = false) => {
    if (mode === 16) {
      if (linearBurn === undefined) {
        const effect = linearBurnShader && CK.RuntimeEffect.MakeForBlender(linearBurnShader);
        try {
          linearBurn = effect ? effect.makeBlender(new Float32Array()) : null;
        } finally {
          if (effect) effect.delete();
        }
      }
      if (linearBurn) {
        paint.setBlender(linearBurn);
        return true;
      }
    }
    if (strict && !blendModes[mode]) return false;
    paint.setBlendMode(blendModes[mode] || CK.BlendMode.SrcOver);
    return true;
  };

  const drawImageRectLinear = (image, src, dst, paint) => {
    if (canvas.drawImageRectOptions) {
      canvas.drawImageRectOptions(image, src, dst, CK.FilterMode.Linear, CK.MipmapMode.None, paint);
    } else {
      canvas.drawImageRect(image, src, dst, paint, false);
    }
  };

  const targets = {
    target: () => ({surface, canvas}),
    useTarget: (target) => { surface = target.surface; canvas = target.canvas; },
  };
  // A legacy DstIn saveLayer changes the draw destination without replacing
  // its CanvasKit Canvas. Keep it ineligible, including any color children.
  const inkMasks = [];
  let penRootLost = false;
  const penEffects = createPenSdfFill && opCkCreateRuntimeEffectCache(CK);
  const textures = createTexturePipeline?.(CK, {
    ...targets,
    setColorBlend,
    makeColorBlender: (code) => {
      const mode = blendModes[code];
      return mode == null ? null : { blender: CK.Blender.Mode(mode), additive: mode === CK.BlendMode.Plus };
    },
    image: (lo, hi) => imageCaches.fullImage(lo, hi),
    shader: (source, names, values, arities, matrix, children, generated) =>
      opCkMakeRuntimeShader((generated ? penEffects : runtimeEffects).get(source),
        names, values, arities, matrix, children, generated),
  });
  const penFills = textures && createPenSdfFill?.(CK, {
    ...targets,
    hasColorTarget: () => !penRootLost && !inkMasks.length,
    context: () => el.getContext('webgl2') || el.getContext('webgl'),
    clearShaders: () => {
      penEffects?.clear();
      try { linearBurn?.delete(); } catch (_error) {}
      linearBurn = undefined;
    },
    draw: (p, field) => textures.drawShader(...p.bounds, p.zoom, p.sksl, p.names,
      p.values, p.arities, p.inputs, p.opacity, p.blend, p.textureExtents, field),
    lowerScene: textures.lowerScene,
    withScratchTarget: (target, replay) => {
      const masks = inkMasks.length;
      try { return textures.withScratchTarget(target, replay); }
      finally { if (inkMasks.length > masks) inkMasks.length = masks; }
    },
    drawEffect: textures.drawPenEffect,
  });
  disposePenFillListener.get(el)?.();
  if (penFills) {
    const lost = () => {
      // A restored browser GL object is not proof that the old SkSurface is
      // usable. Only a new bridge surface (resize/remount) can opt in again.
      penRootLost = true;
      inkMasks.length = 0;
      penFills.invalidate();
    };
    el.addEventListener('webglcontextlost', lost);
    disposePenFillListener.set(el, () => {
      el.removeEventListener('webglcontextlost', lost);
      penFills.dispose();
    });
  }
  return {
    beginTextureLayer(...args) { return textures?.begin(...args) ?? false; },
    finishTextureLayer(...args) { textures?.finish(...args); },
    drawTextureShader(...args) { return textures?.drawShader(...args) ?? false; },
    penFillTarget() { return penFills?.target() ?? null; },
    drawGeneratedFill(token, pass, replay) { return penFills?.draw(token, pass, replay) ?? false; },
    penEffectTarget() { return penFills?.target('effect') ?? null; },
    drawPenEffect(token, pass, replay, clipBackdrop) {
      return penFills?.drawEffect(token, pass, replay, clipBackdrop) ?? false;
    },
    filterTextureLayer(...args) { textures?.filter(...args); },
    tryFillAdaptiveContrastMask(...args) {
      return paintAdaptiveContrastMask?.(canvas, ...args) ?? false;
    },
    createExportSurface(width, height) {
      // Match the daemon's premultiplied raster. CanvasKit.MakeSurface uses
      // an unpremultiplied buffer, which can round translucent blends
      // differently before they reach the video encoder.
      const memory = CK.Malloc(Uint8Array, width * height * 4);
      try {
        const raster = CK.MakeRasterDirectSurface({
          width, height,
          colorType: CK.ColorType.RGBA_8888,
          alphaType: CK.AlphaType.Premul,
          colorSpace: CK.ColorSpace.SRGB,
        }, memory, width * 4);
        if (!raster) throw new Error("CanvasKit could not allocate the export surface");
        return {raster, memory};
      } catch (error) {
        CK.Free(memory);
        throw error;
      }
    },
    withExportSurface({raster}, paint) {
      // Share the editor's font and image registries. The Rust callback is
      // synchronous; the next UI paint always sees its own canvas again.
      const previous = surface;
      const previousCanvas = canvas;
      surface = raster;
      canvas = raster.getCanvas();
      try { paint(); }
      finally { surface = previous; canvas = previousCanvas; }
    },
    readExportSurface({raster}, width, height) {
      const image = raster.makeImageSnapshot();
      try {
        const pixels = image.readPixels(0, 0, {
          width, height, colorType: CK.ColorType.RGBA_8888,
          alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
        });
        if (!pixels) throw new Error("CanvasKit could not read the export pixels");
        return new Uint8Array(pixels);
      } finally { image.delete(); }
    },
    deleteExportSurface({raster, memory}) {
      raster.delete();
      CK.Free(memory);
    },
    encodeFileSvgPng({raster}) {
      const image = raster.makeImageSnapshot();
      try {
        const png = image.encodeToBytes(CK.ImageFormat.PNG);
        if (!png) throw new Error('CanvasKit could not encode the SVG patch');
        return new Uint8Array(png);
      } finally { image.delete(); }
    },
    validateFileSvgPng(png) {
      const image = CK.MakeImageFromEncoded(copyBytes(png));
      if (!image) return false;
      // Header parsing alone accepts some broken streams. Force pixel decode
      // before allowing the shared paint path to embed an apparent success.
      try {
        return !!image.readPixels(0, 0, {
          width: image.width(), height: image.height(), colorType: CK.ColorType.RGBA_8888,
          alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
        });
      } finally { image.delete(); }
    },

    beginFrame() {
      // Discard any leaked save / clip / matrix state from a prior (possibly
      // unbalanced) paint pass, then open a clean frame baseline. This mirrors
      // the native backend's per-frame `reset_matrix()`: without it a single
      // unbalanced save/clip in the widget composition would accumulate across
      // repaints and corrupt z-order / clipping (e.g. a frame fill bleeding
      // over later layers).
      while (canvas.getSaveCount() > 1) canvas.restore();
      inkMasks.length = 0;
      textures?.resetLegacy();
      canvas.save();
      goodiesMovies?.beginFrame();
    },
    endFrame() {
      while (canvas.getSaveCount() > 1) canvas.restore();
      inkMasks.length = 0;
      textures?.resetLegacy();
      surface.flush();
      if (goodiesMovies && !goodiesMovies.endFrame()) {
        goodiesMovies.dispose();
        goodiesMovies = undefined;
      }
    },
    setGoodiesVideoRepaint(invalidate) {
      goodiesMovies?.dispose();
      goodiesMovies = undefined;
      invalidateMovies = invalidate;
    },
    drawGoodiesVideo(index, url, mime, rect) {
      if (!invalidateMovies) return false;
      goodiesMovies ??= createGoodiesVideoPainter({
        CK, document: el.ownerDocument, surface: () => surface,
        canvas: getCanvas, invalidate: invalidateMovies,
      });
      return goodiesMovies.draw(index, url, mime, rect[0], rect[1], rect[2], rect[3]);
    },
    clear(r, g, b, a) { canvas.clear(col(r, g, b, a)); },

    ...geometry.draw,

    imageDecoded(imageIdLo, imageIdHi, maxEdgePx) {
      return imageCaches.hasFullImage(imageIdLo, imageIdHi, maxEdgePx);
    },

    decodeImage(imageIdLo, imageIdHi, encoded, maxEdgePx) {
      return imageCaches.installFullImage(imageIdLo, imageIdHi, encoded, maxEdgePx);
    },

    drawImageThumb(imageIdLo, imageIdHi, x, y, w, h, jpeg) {
      imageCaches.drawThumbnailCover(canvas, imageIdLo, imageIdHi, jpeg, x, y, w, h);
    },

    drawImageWithOptions(imageIdLo, imageIdHi, x, y, w, h, mode, transform, adjustments, opacity, cornerRadius, blendMode, originalWidth, originalHeight, tileScale) {
      const image = imageCaches.fullImage(imageIdLo, imageIdHi);
      if (!image || !(w > 0) || !(h > 0)) return;
      const imageW = image.width();
      const imageH = image.height();
      if (!(imageW > 0) || !(imageH > 0)) return;
      const dst = CK.LTRBRect(x, y, x + w, y + h);
      const src = CK.LTRBRect(0, 0, imageW, imageH);
      const paint = new CK.Paint();
      paint.setAntiAlias(true);
      paint.setAlphaf(Math.max(0, Math.min(1, opacity)));
      setColorBlend(paint, blendMode);
      const matrix = imageAdjustmentMatrix(adjustments);
      const colorFilter = matrix && CK.ColorFilter && CK.ColorFilter.MakeMatrix
        ? CK.ColorFilter.MakeMatrix(matrix)
        : null;
      if (colorFilter) paint.setColorFilter(colorFilter);

      canvas.save();
      if (cornerRadius > 0.5) {
        canvas.clipRRect(CK.RRectXY(dst, cornerRadius, cornerRadius), CK.ClipOp.Intersect, true);
      }
      let shader = null;
      const local = mode === 3 ? null : figmaImageLocalMatrix(x, y, w, h, imageW, imageH, transform);
      if (local) {
        canvas.clipRect(dst, CK.ClipOp.Intersect, true);
        const tileMode = typeof CK.TileMode.Decal !== 'undefined' ? CK.TileMode.Decal : CK.TileMode.Clamp;
        shader = image.makeShaderOptions(tileMode, tileMode, CK.FilterMode.Linear, CK.MipmapMode.None, local);
        if (shader) {
          paint.setShader(shader);
          canvas.drawRect(dst, paint);
        }
      }
      if (!shader) {
        if (mode === 1) {
          const scale = Math.min(w / imageW, h / imageH);
          const dw = imageW * scale;
          const dh = imageH * scale;
          drawImageRectLinear(image, src, CK.LTRBRect(x + (w - dw) / 2, y + (h - dh) / 2, x + (w + dw) / 2, y + (h + dh) / 2), paint);
        } else if (mode === 3) {
          canvas.clipRect(dst, CK.ClipOp.Intersect, true);
          const sourceW = Number.isFinite(originalWidth) && originalWidth > 0 ? originalWidth : imageW;
          const sourceH = Number.isFinite(originalHeight) && originalHeight > 0 ? originalHeight : imageH;
          const authoredTileScale = Number.isFinite(tileScale) && tileScale > 0 ? tileScale : 1.0;
          const maxRepeatsPerAxis = 128;
          const safeTileScale = Math.max(
            authoredTileScale,
            1 / sourceW,
            1 / sourceH,
            Math.abs(w) / (sourceW * maxRepeatsPerAxis),
            Math.abs(h) / (sourceH * maxRepeatsPerAxis),
          );
          const tileW = sourceW * safeTileScale;
          const tileH = sourceH * safeTileScale;
          const centeredX = x + (w - tileW) / 2;
          const centeredY = y + (h - tileH) / 2;
          const startX = centeredX - Math.max(0, Math.ceil((centeredX - x) / tileW)) * tileW;
          const startY = centeredY - Math.max(0, Math.ceil((centeredY - y) / tileH)) * tileH;
          let iy = startY;
          while (iy < y + h) {
            let ix = startX;
            while (ix < x + w) {
              drawImageRectLinear(image, src, CK.LTRBRect(ix, iy, ix + tileW, iy + tileH), paint);
              const nextX = ix + tileW;
              if (!(nextX > ix)) break;
              ix = nextX;
            }
            const nextY = iy + tileH;
            if (!(nextY > iy)) break;
            iy = nextY;
          }
        } else if (mode === 0 || mode === 2) {
          const scale = Math.max(w / imageW, h / imageH);
          const dw = imageW * scale;
          const dh = imageH * scale;
          canvas.clipRect(dst, CK.ClipOp.Intersect, true);
          drawImageRectLinear(image, src, CK.LTRBRect(x + (w - dw) / 2, y + (h - dh) / 2, x + (w + dw) / 2, y + (h + dh) / 2), paint);
        } else {
          drawImageRectLinear(image, src, dst, paint);
        }
      }
      canvas.restore();
      paint.delete();
      if (shader && shader.delete) shader.delete();
      if (colorFilter && colorFilter.delete) colorFilter.delete();
    },

    ...text,

    clipRect(x, y, w, h) { canvas.clipRect(CK.LTRBRect(x, y, x + w, y + h), CK.ClipOp.Intersect, true); },
    clipRoundRect(x, y, w, h, rad) { canvas.clipRRect(CK.RRectXY(CK.LTRBRect(x, y, x + w, y + h), rad, rad), CK.ClipOp.Intersect, true); },
    clipRoundRectPerCorner(x, y, w, h, tl, tr, br, bl) {
      const rr = Float32Array.of(x, y, x + w, y + h, tl, tl, tr, tr, br, br, bl, bl);
      canvas.clipRRect(rr, CK.ClipOp.Intersect, true);
    },
    clipOval(x, y, w, h) {
      const path = new CK.Path();
      path.addOval(CK.LTRBRect(x, y, x + w, y + h));
      canvas.clipPath(path, CK.ClipOp.Intersect, true);
      path.delete();
    },
    clipPolygon(pts) {
      if (pts.length < 6) {
        canvas.clipRect(CK.LTRBRect(0, 0, 0, 0), CK.ClipOp.Intersect, true);
        return;
      }
      const path = new CK.Path(); path.moveTo(pts[0], pts[1]);
      for (let i = 2; i < pts.length; i += 2) path.lineTo(pts[i], pts[i + 1]);
      path.close();
      canvas.clipPath(path, CK.ClipOp.Intersect, true);
      path.delete();
    },
    clipSvgPathInRect: geometry.clipSvgPathInRect,
    save() { canvas.save(); },
    pushBlurLayer(sigma) {
      const filter = sigma > 0 && CK.ImageFilter && CK.ImageFilter.MakeBlur
        ? CK.ImageFilter.MakeBlur(sigma, sigma, CK.TileMode.Decal, null)
        : null;
      if (!filter) {
        canvas.save();
        return;
      }
      // Filter only this layer's draws at restore, not the backdrop. Leave
      // the bounds unset so blur can extend past the shapes within the clip.
      const paint = new CK.Paint();
      try {
        paint.setAntiAlias(true);
        paint.setImageFilter(filter);
        canvas.saveLayer(paint);
        textures?.legacyLayer();
      } finally {
        paint.delete();
        filter.delete();
      }
    },
    pushCompositeLayer(x, y, w, h, opacity, blendMode) {
      const paint = new CK.Paint();
      paint.setAlphaf(Math.max(0, Math.min(1, opacity)));
      setColorBlend(paint, blendMode);
      canvas.saveLayer(paint, CK.LTRBRect(x, y, x + w, y + h));
      textures?.legacyLayer();
      paint.delete();
    },
    pushMaskSourceLayer(luminance) {
      const paint = new CK.Paint();
      paint.setBlendMode(CK.BlendMode.DstIn);
      const luma = luminance && CK.ColorFilter && CK.ColorFilter.MakeLuma
        ? CK.ColorFilter.MakeLuma()
        : null;
      if (luma) paint.setColorFilter(luma);
      canvas.saveLayer(paint);
      textures?.legacyLayer();
      if (penFills) inkMasks.push({canvas, depth: canvas.getSaveCount()});
      paint.delete();
      if (luma && luma.delete) luma.delete();
    },
    pushBlendLayer(blendMode) {
      if (!blendMode) {
        canvas.save();
        return;
      }
      const paint = new CK.Paint();
      setColorBlend(paint, blendMode);
      canvas.saveLayer(paint);
      textures?.legacyLayer();
      paint.delete();
    },
    pushBackdropBlurLayer(sigma) {
      if (!(sigma > 0) || !CK.ImageFilter || !CK.ImageFilter.MakeBlur) {
        canvas.save();
        return;
      }
      const filter = CK.ImageFilter.MakeBlur(sigma, sigma, CK.TileMode.Clamp, null);
      if (!filter) {
        canvas.save();
        return;
      }
      canvas.saveLayer(null, null, filter, 0, CK.TileMode.Clamp);
      textures?.legacyLayer();
      if (filter.delete) filter.delete();
    },
    restore() {
      const mask = inkMasks.at(-1);
      if (mask?.canvas === canvas && mask.depth === canvas.getSaveCount()) inkMasks.pop();
      textures?.beforeRestore();
      canvas.restore();
    },
    translate(x, y) { canvas.translate(x, y); },
    scale(sx, sy) { canvas.scale(sx, sy); },
    rotate(deg, px, py) { canvas.rotate(deg, px, py); },

    resize(w, h) {
      goodiesMovies?.resetTextures();
      penFills?.invalidate();
      penRootLost = true;
      inkMasks.length = 0;
      el.width = w; el.height = h;
      try { surface.delete(); } catch (e) {}
      surface = CK.MakeWebGLCanvasSurface(canvasId);
      canvas = surface.getCanvas();
      penRootLost = false;
    },
    setDpr: raster.setDpr,
  };
}
