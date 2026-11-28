// Named font registration, fallback, drawing and shared text measurements.

import { createGlyphStyle } from './op_ck_bridge_font_style.js';

const CSS_GENERIC_FONT_FAMILIES = new Set([
  'serif',
  'sans-serif',
  'monospace',
  'cursive',
  'fantasy',
  'system-ui',
  'ui-serif',
  'ui-sans-serif',
  'ui-monospace',
  'ui-rounded',
  'math',
  'emoji',
  'fangsong',
  '-apple-system',
  'blinkmacsystemfont',
]);

// Family matching is ASCII-case-insensitive. Deliberately avoid locale-aware
// case conversion: font registry keys must be stable in every browser locale.
export function opCkNormalizeFontFamilyName(family) {
  return String(family || '').trim().replace(/[A-Z]/g, (ch) => String.fromCharCode(ch.charCodeAt(0) + 32));
}

// Parse a CSS font-family list without splitting commas contained in quoted
// family names. A backslash quotes the following character, which is enough
// for the escaped quotes and commas emitted by our HTML/Figma importers.
export function opCkParseFontFamilyStack(family) {
  const candidates = [];
  let current = '';
  let quote = '';
  let escaped = false;
  const push = () => {
    const candidate = current.trim();
    if (candidate) candidates.push(candidate);
    current = '';
  };
  for (const ch of String(family || '')) {
    if (escaped) {
      current += ch;
      escaped = false;
    } else if (ch === '\\') {
      escaped = true;
    } else if (quote) {
      if (ch === quote) quote = '';
      else current += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === ',') {
      push();
    } else {
      current += ch;
    }
  }
  if (escaped) current += '\\';
  push();
  return candidates;
}

// Resolve registered families in authored CSS order. For one candidate an
// explicit browser import wins over the system face with the same name, and an
// app-bundled design font is the fallback below both — the same imported >
// system > bundled order the native resolver applies. A generic family is
// already available through the browser canvas path, so it terminates
// named-face lookup instead of skipping ahead in the stack.
// `bundledTypefaces` is optional so a caller that predates the bundled registry
// still resolves imported + system.
export function opCkResolveRegisteredTypeface(family, importedTypefaces, systemTypefacesByFamily, bundledTypefaces) {
  for (const candidate of opCkParseFontFamilyStack(family)) {
    const familyKey = opCkNormalizeFontFamilyName(candidate);
    if (!familyKey) continue;
    if (CSS_GENERIC_FONT_FAMILIES.has(familyKey)) return null;
    const imported = importedTypefaces.get(familyKey);
    if (imported) {
      return { key: `imported:${familyKey}`, familyKey, source: 'imported', tf: imported.tf };
    }
    const system = systemTypefacesByFamily.get(familyKey);
    if (system) {
      return { key: `system:${familyKey}`, familyKey, source: 'system', tf: system.tf };
    }
    const bundled = bundledTypefaces && bundledTypefaces.get(familyKey);
    if (bundled) {
      return { key: `bundled:${familyKey}`, familyKey, source: 'bundled', tf: bundled.tf };
    }
  }
  return null;
}

export function createText(CK, getCanvas, copyBytes, paints, raster) {
  const { fillPaint, allocFillPaint, setPaintStyle } = paints;
  const glyphStyle = createGlyphStyle(CK, getCanvas, setPaintStyle);
  const {
    browserTextCtx, browserTextFont, browserTextMeasure, drawBrowserText,
    shouldUseBrowserTextFallback, allSegmentsUseBrowserTextFallback, shapedTextUnavailable,
  } = raster;
  const systemTypefaces = [];
  const systemTypefaceKeys = new Set();
  const systemTypefacesByFamily = new Map();
  // User-imported font faces, keyed by normalized family name -> { tf, family }.
  // A named family is a deliberate single-typeface choice (mirrors how native
  // resolves a named family via FontMgr before any script fallback), so
  // imported text shapes the WHOLE run with one typeface instead of
  // re-segmenting by script.
  const importedTypefaces = new Map();
  // App-bundled OFL design faces, same shape as `importedTypefaces` but ranked
  // below system fonts: the browser has no bundled fonts of its own, so these
  // are fetched from the daemon at mount and registered here.
  const bundledTypefaces = new Map();
  // SkParagraph's public font provider takes bytes, not an existing Typeface.
  // Keep only the selected Inter registrations, keyed by the actual paint
  // face, and open a provider lazily when an eligible wrap needs shaping.
  const wrapFaces = new WeakMap();
  const rememberFontFace = (key, tf, bytes) => {
    glyphStyle.remember(tf, bytes);
    if (key === 'inter') wrapFaces.set(tf, { bytes: copyBytes(bytes), provider: null });
  };
  const forgetWrapFace = (tf) => {
    wrapFaces.get(tf)?.provider?.delete();
    wrapFaces.delete(tf);
  };
  const coverageCache = new Map();
  // Per-CHARACTER coverage segments for explicitly selected family text,
  // keyed on `(registry + family key, size, text)`. This used to
  // rebuild a throwaway CK.Font + call getGlyphIDs over the whole string on
  // EVERY drawText/measureTextFamilyStyled call, every frame — bounded FIFO
  // cache like `browserTextCache` below (values are plain JS arrays, no
  // wasm handles, so eviction is a plain `.delete()` on the Map).
  const REGISTERED_COVERAGE_CACHE_CAP = 512;
  const registeredCoverageCache = new Map();
  // Per-(registry + family key, size) CK.Font instances shared by the
  // family-aware draw + measure paths (`registeredFamilyFont`). Bounded,
  // full-wipe eviction mirroring `svgPathCache` below (these ARE wasm
  // handles and must be `.delete()`d before the Map entry is dropped).
  const REGISTERED_FONT_CACHE_CAP = 512;
  const registeredFamilyFontCache = new Map();
  // These caches key off the selected registry identity. Any imported or
  // system registry change invalidates them so later exact-name matches use
  // the newly registered face.
  const clearRegisteredFontCaches = () => {
    registeredCoverageCache.clear();
    for (const f of registeredFamilyFontCache.values()) f.delete();
    registeredFamilyFontCache.clear();
  };
  // CJK range check (Han / Hiragana / Katakana / Hangul / fullwidth).
  const hasCjk = (t) => { for (const ch of t) { const c = ch.codePointAt(0); if ((c >= 0x2e80 && c <= 0x9fff) || (c >= 0xac00 && c <= 0xd7a3) || (c >= 0xff00 && c <= 0xffef) || (c >= 0x3000 && c <= 0x30ff)) return true; } return false; };
  const hasSystemFallbackText = (t) => {
    for (const ch of t) {
      const c = ch.codePointAt(0);
      if (c > 0x7f) return true;
    }
    return false;
  };
  const normalizedFamily = opCkNormalizeFontFamilyName;
  const familyIncludes = (family, parts) => {
    const f = normalizedFamily(family);
    return parts.some((part) => f.includes(part.toLowerCase()));
  };
  const isEmojiFamily = (family) => {
    const f = normalizedFamily(family);
    return f.includes('emoji') || f.includes('color symbol');
  };
  const isCjkFamily = (family) => {
    return familyIncludes(family, ['PingFang', 'Hiragino Sans', 'Hiragino Kaku Gothic', 'Heiti', 'STHeiti', 'Songti', 'Noto Sans CJK', 'Noto Sans SC', 'Noto Sans TC', 'Noto Sans JP', 'Noto Sans KR', 'Source Han Sans', 'Microsoft YaHei', 'Microsoft JhengHei', 'SimHei', 'SimSun', 'Yu Gothic', 'Yu Mincho', 'Meiryo', 'Malgun Gothic', 'AppleGothic', 'Nanum Gothic', 'Apple SD Gothic Neo', 'Arial Unicode MS']);
  };
  const isTextFallbackFamily = (family) => {
    return isEmojiFamily(family) || isCjkFamily(family) || familyIncludes(family, ['Arial', 'Arial Unicode MS', 'Helvetica Neue', 'SF Pro', '.SF NS', 'Segoe UI', 'Segoe UI Historic', 'Segoe UI Symbol', 'Apple Symbols', 'Noto Sans', 'Kohinoor Devanagari', 'Devanagari Sangam MN', 'ITFDevanagari', 'ITF Devanagari', 'MuktaMahee', 'Mukta Mahee', 'Noto Sans Devanagari', 'Nirmala UI', 'Mangal', 'SFGeorgian', 'SF Georgian', 'SFHebrew', 'SF Hebrew', 'Thonburi', 'Sukhumvit', 'Noto Sans Thai', 'Leelawadee UI']);
  };
  // Emoji codepoint (pictographs / symbols / dingbats / regional) + attaching
  // modifiers (variation selector, ZWJ, keycap, skin tone) that extend a run.
  const isEmojiCp = (c) => (c >= 0x1f000 && c <= 0x1faff) || (c >= 0x2600 && c <= 0x27bf) || (c >= 0x2b00 && c <= 0x2bff) || (c >= 0x1f1e6 && c <= 0x1f1ff);
  const isEmojiMod = (c) => (c >= 0xfe00 && c <= 0xfe0f) || c === 0x200d || c === 0x20e3 || (c >= 0x1f3fb && c <= 0x1f3ff);
  // Split text into consecutive {text, emoji} runs so each draws with the right
  // typeface (CanvasKit drawText is single-typeface, no per-glyph fallback).
  const segments = (t) => {
    const out = []; let cur = '', curEmoji = null;
    for (const ch of t) {
      const c = ch.codePointAt(0);
      const e = isEmojiMod(c) ? (curEmoji === null ? false : curEmoji) : isEmojiCp(c);
      if (curEmoji === null) { curEmoji = e; cur = ch; }
      else if (e === curEmoji) { cur += ch; }
      else { out.push({ text: cur, emoji: curEmoji }); cur = ch; curEmoji = e; }
    }
    if (cur) out.push({ text: cur, emoji: curEmoji });
    return out;
  };

  const fontCovers = (entry, text) => {
    if (!entry || !entry.tf || !text) return false;
    const cacheKey = entry.key + '\n' + text;
    if (coverageCache.has(cacheKey)) return coverageCache.get(cacheKey);
    const f = new CK.Font(entry.tf, 16);
    const ids = f.getGlyphIDs(text);
    const ok = ids.length > 0 && ids.every((id) => id !== 0);
    f.delete();
    coverageCache.set(cacheKey, ok);
    return ok;
  };
  const systemTypefaceFor = (t, emojiRun) => {
    const preferred = emojiRun
      ? systemTypefaces.filter((entry) => entry.emoji)
      : hasCjk(t)
        ? systemTypefaces.filter((entry) => entry.cjk)
        : hasSystemFallbackText(t)
          ? systemTypefaces.filter((entry) => entry.textFallback)
          : [];
    for (const entry of preferred) {
      if (fontCovers(entry, t)) return entry.tf;
    }
    if (!emojiRun && hasSystemFallbackText(t)) {
      for (const entry of systemTypefaces) {
        if (fontCovers(entry, t)) return entry.tf;
      }
    }
    return null;
  };
  const tfFor = (t, emojiRun) => systemTypefaceFor(t, emojiRun) || CK.Typeface.GetDefault();
  const runWidth = glyphStyle.width;
  // Normalize the primary family for imported-font registry mutations. Text
  // lookup itself uses every authored candidate via `familyTypefaceEntry`.
  const primaryFamilyKey = (family) => {
    const first = opCkParseFontFamilyStack(family)[0] || '';
    if (!first) return '';
    const key = normalizedFamily(first);
    return CSS_GENERIC_FONT_FAMILIES.has(key) ? '' : key;
  };
  // Resolve an explicit imported/system face in authored stack order. Generic
  // candidates intentionally return null and continue through browser text.
  const familyTypefaceEntry = (family) => {
    return opCkResolveRegisteredTypeface(family, importedTypefaces, systemTypefacesByFamily, bundledTypefaces);
  };
  // Shared "typeface + font for (family, sz)" so the family-aware draw and
  // measure paths build the SAME CK.Font and agree to sub-pixel. Cached per
  // `(registry + family key, size)` — this used to build + discard a
  // fresh CK.Font on every selected segment of every draw/measure call.
  // Iterations that use this font always fully consume it (draw or measure)
  // before the next one is fetched, so a single shared instance per key is
  // safe to reuse across loop iterations and across calls. Skew (italic) is
  // reset unconditionally on every fetch since the same cached Font may be
  // reused for an italic run and then a later upright run. Callers must NOT
  // `.delete()` the returned Font; eviction (mirroring `svgPathCache`) frees
  // every cached wasm Font before wiping the map. Invalidated wholesale by
  // `clearRegisteredFontCaches` whenever either font registry changes.
  const registeredFamilyFont = (key, tf, sz, italic) => {
    const cacheKey = key + '\n' + sz;
    let f = registeredFamilyFontCache.get(cacheKey);
    if (!f) {
      f = new CK.Font(tf, sz);
      if (registeredFamilyFontCache.size >= REGISTERED_FONT_CACHE_CAP) {
        for (const v of registeredFamilyFontCache.values()) v.delete();
        registeredFamilyFontCache.clear();
      }
      registeredFamilyFontCache.set(cacheKey, f);
    }
    f.setSkewX(italic ? -0.25 : 0);
    return f;
  };
  // Split a run into maximal {text, registered} segments by whether the named
  // typeface has a glyph for each char (glyph id 0 = .notdef = uncovered). This
  // is per-CHARACTER, so a mixed run keeps the selected face for the chars it
  // covers and falls back (system/CJK/emoji) only for the rest — matching how
  // native resolves a named family per character, instead of dropping the
  // imported family for the whole run. `getGlyphIDs` returns one id per
  // codepoint, so it aligns with the codepoint iteration; if the counts don't
  // line up we conservatively treat the whole run as uncovered.
  const registeredCoverageSegments = (key, tf, sz, t) => {
    const cacheKey = key + '\n' + sz + '\n' + t;
    const cached = registeredCoverageCache.get(cacheKey);
    if (cached) return cached;
    const cps = Array.from(t);
    let segs;
    if (cps.length === 0) {
      segs = [];
    } else {
      const f = new CK.Font(tf, sz);
      let ids = null;
      try {
        ids = f.getGlyphIDs(t);
      } catch (e) {
        ids = null;
      }
      f.delete();
      if (!ids || ids.length !== cps.length) {
        segs = [{ text: t, registered: false }];
      } else {
        const out = [];
        let cur = '';
        let curRegistered = null;
        for (let i = 0; i < cps.length; i++) {
          const registered = ids[i] !== 0;
          if (curRegistered === null) {
            curRegistered = registered;
            cur = cps[i];
          } else if (registered === curRegistered) {
            cur += cps[i];
          } else {
            out.push({ text: cur, registered: curRegistered });
            cur = cps[i];
            curRegistered = registered;
          }
        }
        if (cur) out.push({ text: cur, registered: curRegistered });
        segs = out;
      }
    }
    registeredCoverageCache.set(cacheKey, segs);
    if (registeredCoverageCache.size > REGISTERED_COVERAGE_CACHE_CAP) {
      const firstKey = registeredCoverageCache.keys().next().value;
      registeredCoverageCache.delete(firstKey);
    }
    return segs;
  };
  // Draw a run via the script-segmented fallback (system / CJK / emoji /
  // browser-canvas), returning the advance consumed. Shared by the
  // family-blind path and the uncovered segments of a family-aware run, so the
  // two stay identical. Mirrors `measureTextStyled` advance-for-advance.
  const drawScriptRun = (t, x, y, sz, weight, italic, r, g, b, a) => {
    const segs = segments(t);
    if (segs.length === 0) return 0;
    if (allSegmentsUseBrowserTextFallback(segs)) {
      let cx = x;
      for (const seg of segs) cx += drawBrowserText(seg.text, cx, y, sz, weight, italic, r, g, b, a, seg.emoji);
      return cx - x;
    }
    const p = allocFillPaint(r, g, b, a);
    let cx = x;
    for (const seg of segs) {
      if (shouldUseBrowserTextFallback(seg.text, seg.emoji)) {
        cx += drawBrowserText(seg.text, cx, y, sz, weight, italic, r, g, b, a, seg.emoji);
        continue;
      }
      const tf = tfFor(seg.text, seg.emoji);
      const f = new CK.Font(tf, sz);
      const bold = !seg.emoji && glyphStyle.bold(tf, weight);
      if (italic && !seg.emoji) f.setSkewX(-0.25);
      glyphStyle.draw(seg.text, cx, y, f, p, bold);
      cx += runWidth(f, seg.text, bold);
      f.delete();
    }
    p.delete();
    return cx - x;
  };

  return {
    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {
      if (!t) return;
      // Per-CHARACTER family resolution: chars the selected named face covers draw
      // with it; the rest fall to the script-segmented path — so a mixed run
      // keeps the named family where it applies and never renders tofu,
      // matching native. Draw + measure split on the SAME registeredCoverage
      // segments and share drawScriptRun/registeredFamilyFont, so advances agree.
      const familyEntry = familyTypefaceEntry(family);
      const covSegs = familyEntry ? registeredCoverageSegments(familyEntry.key, familyEntry.tf, sz, t) : null;
      if (!covSegs || (covSegs.length === 1 && !covSegs[0].registered)) {
        drawScriptRun(t, x, y, sz, weight, italic, r, g, b, a);
        return;
      }
      const p = fillPaint(r, g, b, a);
      const bold = glyphStyle.bold(familyEntry.tf, weight);
      let cx = x;
      for (const seg of covSegs) {
        if (seg.registered) {
          const f = registeredFamilyFont(familyEntry.key, familyEntry.tf, sz, italic);
          glyphStyle.draw(seg.text, cx, y, f, p, bold);
          cx += runWidth(f, seg.text, bold);
        } else {
          cx += drawScriptRun(seg.text, cx, y, sz, weight, italic, r, g, b, a);
        }
      }
    },
    drawShapedText(t, family, x, y, sz, weight, italic, r, g, b, a) {
      if (!t) return;
      if (shapedTextUnavailable()) {
        // No 2D context (headless embed / hostile sandbox). The segmented
        // path at least paints glyphs rather than nothing, though it cannot
        // reorder or join them.
        drawScriptRun(t, x, y, sz, weight, italic, r, g, b, a);
        return;
      }
      drawBrowserText(t, x, y, sz, weight, italic, r, g, b, a, false, family);
    },
    measureShapedText(t, family, sz, weight, italic) {
      if (!t) return 0;
      // Must mirror `drawShapedText` exactly — measuring on one engine and
      // painting on another is what desyncs wrapping and caret geometry.
      if (shapedTextUnavailable()) {
        return this.measureTextFamilyStyled(t, family, sz, weight, italic);
      }
      return browserTextMeasure(t, sz, weight, italic, family);
    },
    measureText(t, sz) {
      return this.measureTextStyled(t, sz, 400, false);
    },
    textAscent(family, sz, weight) {
      const familyEntry = familyTypefaceEntry(family);
      const font = new CK.Font(familyEntry ? familyEntry.tf : tfFor('M', false), sz);
      let ascent = sz * 0.8;
      if (font.getMetrics) {
        const metrics = font.getMetrics();
        const candidate = metrics && Number.isFinite(metrics.ascent) ? -metrics.ascent : NaN;
        if (Number.isFinite(candidate) && candidate > 0) ascent = candidate;
      }
      font.delete();
      return ascent;
    },
    textFirstBaseline(t, family, sz, weight, italic, lineHeight) {
      const firstBreak = String(t || '').search(/[\r\n]/);
      const line = firstBreak < 0 ? String(t || '') : String(t || '').slice(0, firstBreak);
      const sample = line || 'M';
      const familyEntry = familyTypefaceEntry(family);
      const covSegs = familyEntry
        ? registeredCoverageSegments(familyEntry.key, familyEntry.tf, sz, sample)
        : null;
      let ascent = 0;
      let descent = 0;
      const includeBrowserMetrics = (text) => {
        if (!browserTextCtx) return false;
        browserTextCtx.font = browserTextFont(sz, weight, italic);
        const metrics = browserTextCtx.measureText(text);
        const fontAscent = Number(metrics.fontBoundingBoxAscent);
        const fontDescent = Number(metrics.fontBoundingBoxDescent);
        const inkAscent = Number(metrics.actualBoundingBoxAscent);
        const inkDescent = Number(metrics.actualBoundingBoxDescent);
        ascent = Math.max(ascent,
          Number.isFinite(fontAscent) ? fontAscent : 0,
          Number.isFinite(inkAscent) ? inkAscent : 0);
        descent = Math.max(descent,
          Number.isFinite(fontDescent) ? fontDescent : 0,
          Number.isFinite(inkDescent) ? inkDescent : 0);
        return true;
      };
      const includeFontMetrics = (font) => {
        if (!font || !font.getMetrics) return;
        const metrics = font.getMetrics();
        if (!metrics) return;
        const candidateAscent = -Number(metrics.ascent);
        const candidateDescent = Number(metrics.descent);
        if (Number.isFinite(candidateAscent)) ascent = Math.max(ascent, candidateAscent);
        if (Number.isFinite(candidateDescent)) descent = Math.max(descent, candidateDescent);
      };
      const includeFallback = (text) => {
        for (const seg of segments(text)) {
          if (includeBrowserMetrics(seg.text)) continue;
          const font = new CK.Font(tfFor(seg.text, seg.emoji), sz);
          includeFontMetrics(font);
          font.delete();
        }
      };
      if (covSegs && covSegs.some((seg) => seg.registered)) {
        for (const seg of covSegs) {
          if (seg.registered) {
            includeFontMetrics(registeredFamilyFont(familyEntry.key, familyEntry.tf, sz, italic));
          } else {
            includeFallback(seg.text);
          }
        }
      } else {
        includeFallback(sample);
      }
      if (!(ascent > 0)) ascent = sz * 0.8;
      if (!(descent > 0)) descent = sz * 0.2;
      const naturalHeight = ascent + descent;
      const targetHeight = lineHeight > 0 ? sz * lineHeight : naturalHeight;
      const baseline = ascent + (targetHeight - naturalHeight) / 2;
      return Number.isFinite(baseline) && baseline > 0 ? baseline : sz * 0.8;
    },
    measureCanvasEmergencyRanges(t, family, sz, width) {
      const empty = new Uint32Array();
      const face = familyTypefaceEntry(family);
      if (!face) return empty;
      const record = wrapFaces.get(face.tf);
      if (!record || !CK.ParagraphBuilder?.MakeFromFontProvider || !CK.TypefaceFontProvider?.Make) return empty;
      if (!registeredCoverageSegments(face.key, face.tf, sz, t).every(seg => seg.registered)) return empty;
      let builder, paragraph, opening;
      try {
        if (!record.provider) {
          opening = CK.TypefaceFontProvider.Make();
          if (!opening || opening.registerFont(record.bytes, 'Inter') === null) return empty;
          record.provider = opening;
          opening = null;
          record.bytes = null;
        }
        // Shape against the editor's effective break budget without rounding
        // glyph advances to whole pixels. Keep the normal paint/caret path.
        const style = new CK.ParagraphStyle({disableHinting: true, applyRoundingHack: false,
          textStyle: {fontFamilies: ['Inter'], fontSize: sz}});
        builder = CK.ParagraphBuilder.MakeFromFontProvider(style, record.provider);
        builder.addText(t);
        paragraph = builder.build();
        paragraph.layout(width);
        return Uint32Array.from(paragraph.getLineMetrics().flatMap(m => [m.startIndex, m.endIndex]));
      } catch (_) {
        return empty;
      } finally {
        paragraph?.delete();
        builder?.delete();
        opening?.delete();
      }
    },
    measureTextFamilyStyled(t, family, sz, weight, italic) {
      const familyEntry = familyTypefaceEntry(family);
      const covSegs = familyEntry ? registeredCoverageSegments(familyEntry.key, familyEntry.tf, sz, t) : null;
      if (!covSegs || (covSegs.length === 1 && !covSegs[0].registered)) {
        // No registered family (or it covers nothing): the family-blind
        // script-segmented measure — the SAME path drawText falls to.
        return this.measureTextStyled(t, sz, weight, italic);
      }
      let w = 0;
      const bold = glyphStyle.bold(familyEntry.tf, weight);
      for (const seg of covSegs) {
        if (seg.registered) {
          const f = registeredFamilyFont(familyEntry.key, familyEntry.tf, sz, italic);
          w += runWidth(f, seg.text, bold);
        } else {
          w += this.measureTextStyled(seg.text, sz, weight, italic);
        }
      }
      return w;
    },
    measureTextStyled(t, sz, weight, italic) {
      let w = 0;
      for (const seg of segments(t)) {
        if (shouldUseBrowserTextFallback(seg.text, seg.emoji)) {
          w += browserTextMeasure(seg.text, sz, weight, italic);
          continue;
        }
        const tf = tfFor(seg.text, seg.emoji);
        const f = new CK.Font(tf, sz);
        if (italic && !seg.emoji) f.setSkewX(-0.25);
        w += runWidth(f, seg.text, !seg.emoji && glyphStyle.bold(tf, weight));
        f.delete();
      }
      return w;
    },
    /// Measure a multi-run paragraph with optional line-wrapping and return
    /// [width, height, line_count, baseline] to match the layout engine's contract.
    ///
    /// Runs are arrays passed from Rust: texts[], families[], sizes[], weights[],
    /// italics[] (u8 bools), spacing[] (letter_spacing per run).
    /// maxWidth is the wrap budget; -1 means natural single-line extent.
    /// lineHeight is the multiplier (0 = engine default = 1.3).
    ///
    /// Wrapping strategy: measure each run segment-by-segment (same as the
    /// design-canvas draw path), break on newlines, and when a run exceeds the
    /// budget, measure character by character to find the break point.
    measureParagraph(texts, families, sizes, weights, italics, spacing, maxWidth, lineHeight) {
      if (!texts || texts.length === 0) {
        return Float32Array.of(0, 0, 0, 0);
      }

      // Collect runs into a flat array structure.
      const runs = [];
      let hasNewline = false;
      for (let i = 0; i < texts.length; i++) {
        const text = String(texts[i] || '');
        const family = String(families[i] || '');
        const sz = Number(sizes[i]) || 16;
        const weight = Number(weights[i]) || 400;
        const italic = Boolean(italics[i]);
        const letterSpacing = Number(spacing[i]) || 0;
        if (text.includes('\n')) hasNewline = true;
        runs.push({ text, family, sz, weight, italic, letterSpacing });
      }

      // Compute baseline and natural height metrics from the largest/heaviest run.
      let maxSz = 0;
      let ascent = 0;
      let descent = 0;
      for (const run of runs) {
        maxSz = Math.max(maxSz, run.sz);
        if (browserTextCtx) {
          browserTextCtx.font = browserTextFont(run.sz, run.weight, run.italic, run.family);
          const metrics = browserTextCtx.measureText('M');
          const fontAsc = Number(metrics.fontBoundingBoxAscent);
          const fontDesc = Number(metrics.fontBoundingBoxDescent);
          const inkAsc = Number(metrics.actualBoundingBoxAscent);
          const inkDesc = Number(metrics.actualBoundingBoxDescent);
          ascent = Math.max(ascent,
            Number.isFinite(fontAsc) ? fontAsc : 0,
            Number.isFinite(inkAsc) ? inkAsc : 0);
          descent = Math.max(descent,
            Number.isFinite(fontDesc) ? fontDesc : 0,
            Number.isFinite(inkDesc) ? inkDesc : 0);
        }
      }
      if (!(ascent > 0)) ascent = maxSz * 0.8;
      if (!(descent > 0)) descent = maxSz * 0.2;
      const naturalLineHeight = ascent + descent;
      const finalLineHeight = lineHeight > 0 ? maxSz * lineHeight : naturalLineHeight;
      const baseline = ascent + (finalLineHeight - naturalLineHeight) / 2;

      // Helper to measure a single run with explicit text, sz, weight, italic, family.
      const measureRunWidth = (runText, runSz, runWeight, runItalic, runFamily) => {
        return this.measureTextFamilyStyled(runText, runFamily, runSz, runWeight, runItalic);
      };

      // If no max width or no newlines and no need to wrap, return natural width.
      if (maxWidth < 0) {
        let w = 0;
        for (const run of runs) {
          w += measureRunWidth(run.text, run.sz, run.weight, run.italic, run.family);
          // Add letter spacing: # of chars * spacing.
          if (run.letterSpacing !== 0) {
            w += run.text.length * run.letterSpacing;
          }
        }
        // Count explicit lines from newlines.
        let lineCount = 1;
        for (const run of runs) {
          lineCount += (run.text.match(/\n/g) || []).length;
        }
        const height = maxSz * (lineHeight > 0 ? lineHeight : 1.3) * lineCount;
        return Float32Array.of(w, height, lineCount, baseline);
      }

      // Wrapping logic: split runs into lines based on maxWidth.
      // Strategy mirrors the existing code around line 1375 — measure each run,
      // break on newlines, and when a run exceeds the budget, split it.
      const lines = [];
      let currentLine = [];
      let currentLineWidth = 0;

      for (const run of runs) {
        // Split on newlines first.
        const chunks = run.text.split('\n');
        for (let chunkIdx = 0; chunkIdx < chunks.length; chunkIdx++) {
          const chunk = chunks[chunkIdx];
          const isLastChunk = chunkIdx === chunks.length - 1;

          if (chunk) {
            // Measure this chunk with wrapping if needed.
            const chunkWidth = measureRunWidth(chunk, run.sz, run.weight, run.italic, run.family);
            const totalChunkWidth = chunkWidth + chunk.length * run.letterSpacing;

            if (currentLineWidth + totalChunkWidth <= maxWidth) {
              // Fits on current line.
              currentLine.push({ text: chunk, width: chunkWidth, spacing: run.letterSpacing });
              currentLineWidth += totalChunkWidth;
            } else if (currentLineWidth > 0) {
              // Doesn't fit; start a new line if there's anything on the current line.
              lines.push(currentLine);
              currentLine = [{ text: chunk, width: chunkWidth, spacing: run.letterSpacing }];
              currentLineWidth = totalChunkWidth;
            } else {
              // Current line is empty but chunk still doesn't fit: break chunk.
              let remaining = chunk;
              while (remaining) {
                let fit = '';
                let fitWidth = 0;
                for (const ch of remaining) {
                  const candidate = fit + ch;
                  const candidateWidth = measureRunWidth(candidate, run.sz, run.weight, run.italic, run.family);
                  const totalWidth = candidateWidth + candidate.length * run.letterSpacing;
                  if (totalWidth <= maxWidth) {
                    fit = candidate;
                    fitWidth = candidateWidth;
                  } else {
                    break;
                  }
                }
                if (!fit && remaining) {
                  // Degenerate: even one char doesn't fit; output it anyway.
                  fit = remaining[0];
                  fitWidth = measureRunWidth(fit, run.sz, run.weight, run.italic, run.family);
                }
                if (fit) {
                  lines.push([{ text: fit, width: fitWidth, spacing: run.letterSpacing }]);
                  remaining = remaining.slice(fit.length);
                } else {
                  break;
                }
              }
              currentLine = [];
              currentLineWidth = 0;
            }
          }

          if (!isLastChunk) {
            // Newline: close the current line.
            if (currentLine.length > 0) {
              lines.push(currentLine);
            }
            currentLine = [];
            currentLineWidth = 0;
          }
        }
      }

      if (currentLine.length > 0) {
        lines.push(currentLine);
      }

      // Compute final metrics.
      const lineCount = Math.max(1, lines.length);
      const width = maxWidth;
      const height = finalLineHeight * lineCount;

      return Float32Array.of(width, height, lineCount, baseline);
    },
    registerSystemFont(family, bytes) {
      const key = normalizedFamily(family);
      if (!key || systemTypefaceKeys.has(key)) return Boolean(key);
      const tf = CK.Typeface.MakeFreeTypeFaceFromData(copyBytes(bytes));
      if (!tf) return false;
      const entry = {
        key,
        family: String(family || ''),
        tf,
        cjk: isCjkFamily(family),
        emoji: isEmojiFamily(family),
        textFallback: isTextFallbackFamily(family),
      };
      systemTypefaceKeys.add(key);
      systemTypefaces.push(entry);
      systemTypefacesByFamily.set(key, entry);
      rememberFontFace(key, tf, bytes);
      coverageCache.clear();
      clearRegisteredFontCaches();
      return true;
    },
    registerImportedFont(family, bytes) {
      const key = primaryFamilyKey(family);
      if (!key) return false;
      const tf = CK.Typeface.MakeFreeTypeFaceFromData(copyBytes(bytes));
      if (!tf) return false;
      // Replace any prior face under the same key, freeing its wasm-heap tf.
      const prev = importedTypefaces.get(key);
      if (prev && prev.tf && prev.tf.delete) {
        forgetWrapFace(prev.tf);
        prev.tf.delete();
      }
      importedTypefaces.set(key, { tf, family: String(family || '') });
      rememberFontFace(key, tf, bytes);
      coverageCache.clear();
      clearRegisteredFontCaches();
      return true;
    },
    // Register an app-bundled design face. Same replace-on-same-key discipline
    // as `registerImportedFont`; only the registry (and therefore the lookup
    // rank) differs.
    registerBundledFont(family, bytes) {
      const key = primaryFamilyKey(family);
      if (!key) return false;
      const tf = CK.Typeface.MakeFreeTypeFaceFromData(copyBytes(bytes));
      if (!tf) return false;
      const prev = bundledTypefaces.get(key);
      if (prev && prev.tf && prev.tf.delete) {
        forgetWrapFace(prev.tf);
        prev.tf.delete();
      }
      bundledTypefaces.set(key, { tf, family: String(family || '') });
      rememberFontFace(key, tf, bytes);
      coverageCache.clear();
      clearRegisteredFontCaches();
      return true;
    },
    // (Fresh browser imports parse the family name in Rust via `ttf-parser` —
    // the vendored CanvasKit build exposes no family-name API — then register
    // through `registerImportedFont` above with the known family.)
    // The display names of every registered imported family, so the Rust snapshot
    // (which doesn't own the registry on web) can mirror the picker's Imported
    // group after every add / remove and at mount.
    importedFamilyList() {
      const out = [];
      for (const entry of importedTypefaces.values()) {
        if (entry && entry.family) out.push(entry.family);
      }
      return out;
    },
    removeImportedFont(family) {
      const key = primaryFamilyKey(family);
      if (!key) return;
      const entry = importedTypefaces.get(key);
      if (!entry) return;
      if (entry.tf && entry.tf.delete) {
        forgetWrapFace(entry.tf);
        entry.tf.delete();
      }
      importedTypefaces.delete(key);
      clearRegisteredFontCaches();
    },
  };
}
