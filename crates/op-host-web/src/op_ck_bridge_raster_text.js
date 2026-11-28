// Browser glyph rasterization and its per-bridge bitmap and tint caches.

const TEXT_SCALE_STEPS_PER_OCTAVE = 4;

// Round UP to quarter-octave buckets (about 19% apart). This keeps cached
// browser-text bitmaps at or above the requested resolution while allowing
// adjacent continuous-zoom frames to reuse the same raster.
export function opCkQuantizeTextRasterScale(scale) {
  const finiteScale = Number.isFinite(scale) && scale > 1 ? scale : 1;
  const bucket = Math.ceil(
    Math.log2(finiteScale) * TEXT_SCALE_STEPS_PER_OCTAVE - 1e-9,
  );
  let quantized = 2 ** (bucket / TEXT_SCALE_STEPS_PER_OCTAVE);
  if (quantized < finiteScale) {
    quantized *= 2 ** (1 / TEXT_SCALE_STEPS_PER_OCTAVE);
  }
  return quantized;
}

export function createRasterText(CK, getCanvas, col, browserTextCanvas, browserTextCtx) {
  const browserTextCache = new Map();
  const clearBrowserTextCache = () => {
    for (const entry of browserTextCache.values()) {
      if (entry && entry.image && entry.image.delete) entry.image.delete();
    }
    browserTextCache.clear();
  };
  // Retain DPR so display changes can immediately invalidate stale handles;
  // per-draw supersampling comes from the current CanvasKit transform below.
  let textDpr = 1;
  const browserTextFontStack = [
    '-apple-system',
    'BlinkMacSystemFont',
    '"Segoe UI"',
    '"Helvetica Neue"',
    'Arial',
    '"Apple Color Emoji"',
    '"Segoe UI Emoji"',
    '"Noto Color Emoji"',
    '"PingFang SC"',
    '"PingFang TC"',
    '"Hiragino Sans"',
    '"Hiragino Kaku Gothic ProN"',
    '"Yu Gothic"',
    '"Yu Mincho"',
    '"Meiryo"',
    '"Apple SD Gothic Neo"',
    '"Malgun Gothic"',
    '"Noto Sans CJK SC"',
    '"Noto Sans CJK TC"',
    '"Noto Sans CJK JP"',
    '"Noto Sans CJK KR"',
    '"Kohinoor Devanagari"',
    '"Devanagari Sangam MN"',
    '"ITF Devanagari"',
    '"ITFDevanagari"',
    '"Mukta Mahee"',
    '"MuktaMahee"',
    '"Noto Sans Devanagari"',
    '"Nirmala UI"',
    '"Mangal"',
    '"SF Hebrew"',
    '"SFHebrew"',
    '"Arial Hebrew"',
    '"Geeza Pro"',
    '"Al Nile"',
    '"SF Georgian"',
    '"SFGeorgian"',
    '"Thonburi"',
    '"Sukhumvit Set"',
    '"SukhumvitSet"',
    '"Noto Sans Thai"',
    '"Noto Sans Thai UI"',
    '"Leelawadee UI"',
    '"Arial Unicode MS"',
    '"Noto Sans"',
    'sans-serif',
  ].join(', ');

  // Quote the authored family so names with spaces stay one CSS token, and
  // strip quote/backslash so a family name can't break out of the shorthand.
  // Only families the BROWSER knows resolve here; faces registered into
  // CanvasKit as raw bytes are invisible to CSS and fall through the stack.
  const cssFamilyToken = (family) => {
    const name = String(family || '').trim().replace(/["\\]/g, '');
    return name ? `"${name}", ` : '';
  };
  const browserTextFont = (sz, weight, italic, family) => `${italic ? 'italic ' : ''}${Math.max(100, Math.min(900, Math.round(weight || 400)))} ${Math.max(1, sz)}px ${cssFamilyToken(family)}${browserTextFontStack}`;
  const shouldUseBrowserTextFallback = (_t, _emojiRun) => Boolean(browserTextCtx);
  // Complex scripts (Arabic and friends — see `op_editor_core::text_script`,
  // which owns the predicate for BOTH hosts). CanvasKit's `getCanvas().drawText`
  // is a 1:1 cmap lookup: no bidi reordering, no contextual joining, so it
  // paints Arabic in storage order with isolated letterforms. The browser's
  // own 2D text engine does both correctly and `drawBrowserText` already
  // wraps it, so complex runs are sent there instead.
  //
  // They must go WHOLE. `drawScriptRun` splits a run into script segments and
  // advances left to right, so it would resolve bidi within each segment and
  // then lay the segments out in storage order — a mixed digit/Arabic run
  // like "50 ك.م" would still come out wrong.
  const shapedTextUnavailable = () => !browserTextCtx;
  const allSegmentsUseBrowserTextFallback = (segs) => segs.length > 0 && segs.every((seg) => shouldUseBrowserTextFallback(seg.text, seg.emoji));
  const browserTextMeasure = (t, sz, weight = 400, italic = false, family = '') => {
    if (!browserTextCtx) return 0;
    browserTextCtx.font = browserTextFont(sz, weight, italic, family);
    return browserTextCtx.measureText(t).width;
  };
  const effectiveTextScale = () => {
    const m = getCanvas().getTotalMatrix();
    const xScale = Math.hypot(m[0], m[3]);
    const yScale = Math.hypot(m[1], m[4]);
    return Math.max(1, xScale, yScale);
  };
  // Continuous zoom used to put the exact floating-point transform in every
  // browser-text cache key. Quantization lets adjacent frames reuse bitmaps.
  const browserTextRasterScale = () =>
    opCkQuantizeTextRasterScale(effectiveTextScale());
  // Text uses a white coverage mask keyed without colour/alpha, then receives
  // a SrcIn tint at draw time so differently coloured runs share a bitmap.
  // Emoji retain their legacy RGBA-keyed, untinted raster path because colour
  // glyphs can ignore fillStyle. Cache-hit reinsertion keeps eviction LRU.
  const browserTextImage = (t, sz, weight, italic, emoji, r, g, b, a, family = '') => {
    if (!browserTextCtx) return null;
    const ss = browserTextRasterScale();
    // `family` participates in the key: the same string shaped in two
    // different families is two different bitmaps.
    const key = emoji
      ? ['e', t, sz, weight, italic ? 1 : 0, r, g, b, a, ss, family].join('\n')
      : [t, sz, weight, italic ? 1 : 0, ss, family].join('\n');
    const hit = browserTextCache.get(key);
    if (hit) {
      browserTextCache.delete(key);
      browserTextCache.set(key, hit);
      return hit;
    }
    const font = browserTextFont(sz, weight, italic, family);
    browserTextCtx.font = font;
    const metrics = browserTextCtx.measureText(t);
    // Logical (CSS-px) box the glyphs occupy; positioning stays in CSS units.
    const width = Math.max(1, Math.ceil(metrics.width + 4));
    const ascent = Math.ceil(metrics.actualBoundingBoxAscent || sz * 0.8);
    const descent = Math.ceil(metrics.actualBoundingBoxDescent || sz * 0.25);
    const baseline = ascent + 2;
    const height = Math.max(1, baseline + descent + 2);
    // Back the offscreen canvas with `ss`x pixels and scale drawing so the
    // rasterized glyphs carry device-resolution detail. Setting getCanvas().width/
    // height resets the 2D context, so (re)apply font/baseline/fill + the
    // supersample transform here.
    browserTextCanvas.width = Math.max(1, Math.ceil(width * ss));
    browserTextCanvas.height = Math.max(1, Math.ceil(height * ss));
    browserTextCtx.setTransform(ss, 0, 0, ss, 0, 0);
    browserTextCtx.clearRect(0, 0, width, height);
    browserTextCtx.font = font;
    browserTextCtx.textBaseline = 'alphabetic';
    // Emoji bake their colour (legacy path); text rasters a WHITE mask that is
    // tinted at draw time.
    browserTextCtx.fillStyle = emoji
      ? `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${a})`
      : 'rgba(255, 255, 255, 1)';
    browserTextCtx.fillText(t, 2, baseline);
    browserTextCtx.setTransform(1, 0, 0, 1, 0, 0);
    const image = CK.MakeImageFromCanvasImageSource(browserTextCanvas);
    if (!image) return null;
    const entry = { image, width: metrics.width, baseline, ss, emoji: Boolean(emoji) };
    browserTextCache.set(key, entry);
    if (browserTextCache.size > 512) {
      const firstKey = browserTextCache.keys().next().value;
      const old = browserTextCache.get(firstKey);
      if (old && old.image && old.image.delete) old.image.delete();
      browserTextCache.delete(firstKey);
    }
    return entry;
  };
  // Bounded rgb→ColorFilter cache for tinting the WHITE text raster at draw.
  // `MakeBlend(color, SrcIn)` recolours the mask to `color × coverage`; alpha
  // is NOT part of the filter (it rides the paint via setAlphaf), so the key is
  // rgb only and one filter serves every opacity of a colour. Filters are wasm
  // handles — LRU with a hard cap, `.delete()`ing the evicted handle (mirrors
  // `svgPathCache`'s wasm-object hygiene). Cap is small: distinct text colours
  // on screen are few, so this never thrashes the way the old RGBA raster key
  // did. An evicted filter was already consumed by its draw call (immediate
  // mode), and `cachedTintPaint` re-`setColorFilter`s before every draw, so a
  // deleted handle is never dereferenced.
  const TINT_FILTER_CACHE_CAP = 64;
  const tintFilterCache = new Map();
  const tintColorFilter = (r, g, b) => {
    if (!(CK.ColorFilter && CK.ColorFilter.MakeBlend)) return null;
    const key = r + '\n' + g + '\n' + b;
    const hit = tintFilterCache.get(key);
    if (hit) {
      tintFilterCache.delete(key);
      tintFilterCache.set(key, hit);
      return hit;
    }
    const cf = CK.ColorFilter.MakeBlend(col(r, g, b, 1), CK.BlendMode.SrcIn);
    if (!cf) return null;
    tintFilterCache.set(key, cf);
    if (tintFilterCache.size > TINT_FILTER_CACHE_CAP) {
      const firstKey = tintFilterCache.keys().next().value;
      const old = tintFilterCache.get(firstKey);
      if (old && old.delete) old.delete();
      tintFilterCache.delete(firstKey);
    }
    return cf;
  };
  // Dedicated long-lived paint that tints the white text raster. Kept SEPARATE
  // from cachedFillPaint / cachedStrokePaint because drawBrowserText runs while
  // drawText's / drawScriptRun's fill paint `p` is already live in an outer
  // loop — sharing would corrupt that paint mid-run (the same reason
  // allocFillPaint exists). antiAlias stays at the CK.Paint default (false) so
  // image sampling matches the prior no-paint drawImage exactly.
  const cachedTintPaint = new CK.Paint();
  const drawBrowserText = (t, x, y, sz, weight, italic, r, g, b, a, emoji, family = '') => {
    const entry = browserTextImage(t, sz, weight, italic, emoji, r, g, b, a, family);
    if (!entry) return 0;
    // Emoji rasters bake their own colour and draw UNTINTED (legacy path);
    // text rasters are white masks tinted here. For text: tint to (r,g,b) via a
    // cached SrcIn ColorFilter with opacity `a` riding the paint — SrcIn keeps
    // alpha = coverage × a and rgb = colour, pixel-identical to the old
    // baked-colour raster.
    let paint = null;
    if (!entry.emoji) {
      paint = cachedTintPaint;
      paint.setColorFilter(tintColorFilter(r, g, b) || null);
      paint.setAlphaf(a < 0 ? 0 : a > 1 ? 1 : a);
    }
    const ss = entry.ss || 1;
    if (ss !== 1) {
      // The bitmap is `ss`x oversampled; place it in logical space at
      // (x-2, y-baseline) then scale down by `ss` so its device footprint
      // matches the intended CSS box at native resolution.
      getCanvas().save();
      getCanvas().translate(x - 2, y - entry.baseline);
      getCanvas().scale(1 / ss, 1 / ss);
      if (paint) getCanvas().drawImage(entry.image, 0, 0, paint);
      else getCanvas().drawImage(entry.image, 0, 0);
      getCanvas().restore();
    } else if (paint) {
      getCanvas().drawImage(entry.image, x - 2, y - entry.baseline, paint);
    } else {
      getCanvas().drawImage(entry.image, x - 2, y - entry.baseline);
    }
    return entry.width;
  };
  return {
    browserTextCtx, browserTextFont, browserTextMeasure, drawBrowserText,
    shouldUseBrowserTextFallback, allSegmentsUseBrowserTextFallback, shapedTextUnavailable,
    // Set the device-pixel-ratio used to supersample the offscreen text raster.
    // Called from Rust on mount + every display resize so glyph bitmaps stay
    // crisp on HiDPI screens.
    setDpr(v) {
      const next = Number.isFinite(v) && v > 0 ? Math.max(1, v) : 1;
      if (next === textDpr) return;
      textDpr = next;
      clearBrowserTextCache();
    },
  };
}
