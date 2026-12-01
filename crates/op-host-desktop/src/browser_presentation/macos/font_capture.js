// Run only in the private, live WKWebView capture world. The input is the
// return-only extractor's snapshot, so picking does not collect sibling fonts.
async function captureFonts(snapshotJSON, allowRefetch) {
  const MAX_FACE_BYTES = 4 * 1024 * 1024;
  const MAX_TOTAL_BYTES = 12 * 1024 * 1024;
  const MAX_ASSETS = 16;
  const MAX_BINDINGS = 1024;
  const snapshot = JSON.parse(snapshotJSON);
  const assets = [];
  const bindings = {};
  let incomplete = false;
  const result = () => JSON.stringify({ assets, bindings, incomplete }) + "\n" +
    (Object.keys(bindings).length ? JSON.stringify(snapshot) : snapshotJSON);

  // CSSOM serializes the descriptors, but names/URLs can still contain
  // escaped characters, quoted commas and (for data URLs) parentheses.
  function list(value) {
    const items = [];
    let start = 0, quote = "", depth = 0;
    for (let i = 0; i < value.length; i++) {
      const ch = value[i];
      if (ch === "\\") { i++; continue; }
      if (quote) { if (ch === quote) quote = ""; continue; }
      if (ch === '"' || ch === "'") quote = ch;
      else if (ch === "(") depth++;
      else if (ch === ")") depth--;
      else if (ch === "," && !depth) {
        items.push(value.slice(start, i).trim());
        if (items.length === 24) return items;
        start = i + 1;
      }
    }
    items.push(value.slice(start).trim());
    return items;
  }

  function unquote(value) {
    const q = value[0];
    if ((q === '"' || q === "'") && value[value.length - 1] === q) value = value.slice(1, -1);
    return value.replace(/\\(?:([\da-f]{1,6})[\t\n\f\r ]?|([^\n\f\r]))/gi, (_, hex, ch) => {
      if (!hex) return ch;
      const cp = parseInt(hex, 16);
      return String.fromCodePoint(!cp || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff) ? 0xfffd : cp);
    });
  }

  const familyKey = value => unquote(value.trim()).toLowerCase();
  const weight = value => value === "bold" ? 700 : value === "normal" || !value ? 400 : Number(value);
  const style = value => (value || "normal").trim().split(/\s+/)[0].toLowerCase();

  function ranges(value) {
    const raw = (value || "U+0-10FFFF").toUpperCase().replace(/\s+/g, "").split(",");
    if (raw.length > 256) return null;
    const parsed = [];
    for (const item of raw) {
      const pair = /^U\+([\dA-F]{1,6})(?:-([\dA-F]{1,6}))?$/.exec(item);
      const wild = /^U\+([\dA-F]*\?+)$/.exec(item);
      if (pair) parsed.push([parseInt(pair[1], 16), parseInt(pair[2] || pair[1], 16)]);
      else if (wild && wild[1].length <= 6) {
        parsed.push([parseInt(wild[1].replace(/\?/g, "0"), 16), parseInt(wild[1].replace(/\?/g, "F"), 16)]);
      } else return null;
    }
    return parsed.sort(([a, b], [c, d]) => a - c || b - d);
  }

  function descriptor(family, weights, slant, stretch, unicode) {
    const [lo, hi = lo] = (weights.trim() || "normal").split(/\s+/).map(weight);
    return {
      family: familyKey(family), lo, hi, style: style(slant),
      stretch: !stretch || stretch === "normal" ? "100%" : stretch.trim(),
      ranges: ranges(unicode),
    };
  }

  const faceKey = face => JSON.stringify([face.family, face.lo, face.hi, face.style, face.stretch, face.ranges]);
  const live = new Map();
  let inspected = 0;
  for (const face of document.fonts) {
    if (++inspected > 4096) { incomplete = true; break; }
    const desc = descriptor(face.family, face.weight, face.style, face.stretch, face.unicodeRange);
    if (!live.has(desc.family)) live.set(desc.family, []);
    live.get(desc.family).push({ ...desc, status: face.status, key: faceKey(desc) });
  }
  if (!live.size) return result();

  const needs = new Map();
  const stack = [snapshot.root];
  const runCache = new Map();
  const generics = new Set(["sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui",
    "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded", "emoji", "math", "fangsong", "-apple-system"]);
  let textBudget = 512 * 1024;
  let rangeBudget = 1_000_000;
  const covers = (face, cp) => face.ranges?.some(([lo, hi]) => --rangeBudget >= 0 && lo <= cp && cp <= hi);

  function usedFace(text, styles, inherited = {}) {
    const stack = styles["font-family"] || inherited["font-family"];
    if (!stack || stack.length > 1024 || !text.trim()) return null;
    // A later candidate is not necessarily the font the Browser rendered.
    // Only resolve a leading declared face; never turn all fallbacks into fetches.
    const first = list(stack)[0];
    const family = familyKey(first);
    const faces = live.get(family);
    if (!faces || (first.toLowerCase() === family && generics.has(family))) return null;
    if (text.length > textBudget || text.length > 16 * 1024 || rangeBudget <= 0 || faces.length > 128) {
      incomplete = true;
      return null;
    }
    textBudget -= text.length;
    const points = [...new Set(Array.from(text, ch => ch.codePointAt(0)))].sort((a, b) => a - b);
    if (points.length > 256) { incomplete = true; return null; }
    const requestedWeight = weight(styles["font-weight"] || inherited["font-weight"]);
    const requestedStyle = style(styles["font-style"] || inherited["font-style"]);
    const hasOverride = styles["--op-font-override"] === "true";
    const signature = JSON.stringify([family, requestedWeight, requestedStyle, hasOverride, points]);
    if (runCache.has(signature)) return runCache.get(signature);
    const matches = new Map();
    for (const face of faces) {
      if (face.status === "loaded" && face.style === requestedStyle &&
          face.lo <= requestedWeight && requestedWeight <= face.hi &&
          face.stretch === "100%" && points.some(cp => covers(face, cp))) {
        matches.set(face.key, face);
      }
    }
    // Bind only when one loaded face can cover the entire run. The native
    // side checks the real wght axis before using a CSS variable range.
    const face = matches.size === 1 ? matches.values().next().value : null;
    const supported = face && Number.isInteger(requestedWeight) && requestedWeight >= 1 &&
        requestedWeight <= 1000 && points.every(cp => covers(face, cp)) &&
        (face.lo === face.hi || (!hasOverride && (requestedStyle === "normal" || requestedStyle === "italic")));
    if (!supported) incomplete = true;
    runCache.set(signature, supported ? face : null);
    return supported ? face : null;
  }

  while (stack.length) {
    const node = stack.pop();
    if (node.kind === "text") {
      const base = node.styles || {};
      const runs = node.segments?.length ? node.segments : [node];
      for (const run of runs) {
        if (!run.styles) run.styles = {};
        const styles = run.styles;
        const face = usedFace(run.text, styles, base);
        if (!face) continue;
        // Preserve the actual family and weight even when an optional
        // stylistic set has no equivalent in editable layer text.
        if (styles["--op-font-features-partial"] === "true") incomplete = true;
        if (!needs.has(face.key)) needs.set(face.key, { face, runs: [] });
        needs.get(face.key).runs.push({ styles, base });
      }
    } else if (node.children) {
      for (let i = node.children.length - 1; i >= 0; i--) stack.push(node.children[i]);
    }
  }
  if (!needs.size) return result();

  // Some WebKit versions skip main-world CSP checks in a private world.
  // The host checked the final HTTP response before passing allowRefetch.
  // Also honor document CSP meta tags without attempting to reimplement
  // the source-list grammar or read any page-world globals.
  const metaPolicies = document.querySelectorAll('meta[http-equiv="content-security-policy" i]');
  if (!allowRefetch || metaPolicies.length > 64 || [...metaPolicies].some(meta =>
    /(?:^|[;,])\s*(?:connect-src|default-src)(?:\s|[;,]|$)/i.test(meta.content)
  )) {
    incomplete = true;
    return result();
  }

  // Only consider subresources already observed loading as CSS/font, not
  // every advertised URL in src. FontFace.status alone cannot distinguish
  // local(), a successful URL, or a downloaded-but-unused source alternative.
  const seen = new Set();
  const preloads = new Set();
  const links = document.querySelectorAll('link[rel~="preload" i][as="font" i][href]');
  for (let i = 0; i < Math.min(links.length, 256); i++) {
    preloads.add(links[i].href.split("#", 1)[0]);
  }
  for (const entry of performance.getEntriesByType("resource").slice(0, 8192)) {
    const url = entry.name.split("#", 1)[0];
    if (entry.initiatorType === "css" || entry.initiatorType === "font" ||
        (entry.initiatorType === "link" && preloads.has(url))) {
      seen.add(url);
    }
  }

  function source(value, base) {
    if (value.length > Math.ceil(MAX_FACE_BYTES / 3) * 4 + 4096) return null;
    const alternatives = list(value);
    const loaded = new Set();
    let inline = null;
    for (const item of alternatives) {
      const match = /^url\(\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^)\s]+)\s*\)/i.exec(item);
      if (!match) continue;
      try {
        const url = new URL(unquote(match[1]), base);
        if (url.username || url.password) continue;
        url.hash = "";
        if (url.protocol === "data:" && alternatives.length === 1) inline = url.href;
        if ((url.protocol === "https:" || url.protocol === "http:") && seen.has(url.href)) {
          loaded.add(url.href);
        }
      } catch (_) { /* Not a supported URL. */ }
    }
    return loaded.size === 1 ? loaded.values().next().value : inline;
  }

  const found = new Map();
  const visited = new Set();
  let remainingRules = 16_000;
  function scanRules(rules, base, depth) {
    if (depth > 12) return;
    for (const rule of rules) {
      if (remainingRules-- <= 0) return;
      if (rule.type === CSSRule.FONT_FACE_RULE) {
        const get = key => rule.style.getPropertyValue(key);
        const family = get("font-family");
        if (!live.has(familyKey(family))) continue;
        const key = faceKey(descriptor(family, get("font-weight"), get("font-style"),
          get("font-stretch"), get("unicode-range")));
        if (!needs.has(key)) continue;
        const need = needs.get(key);
        const variable = need.face.lo !== need.face.hi;
        const overrides = ["ascent-override", "descent-override", "line-gap-override",
          "font-variation-settings", "font-feature-settings"];
        const sizeAdjust = get("size-adjust");
        const nativeMetrics = !variable || ((!sizeAdjust || sizeAdjust === "100%") &&
          overrides.every(name => !get(name) || get(name) === "normal"));
        const url = nativeMetrics ? source(get("src"), base) : null;
        if (!found.has(key)) found.set(key, new Set());
        found.get(key).add(url);
      } else if (rule.type === CSSRule.IMPORT_RULE) {
        if ((!rule.media.mediaText || matchMedia(rule.media.mediaText).matches) &&
            (!rule.supportsText || CSS.supports(rule.supportsText))) scanSheet(rule.styleSheet, depth + 1);
      } else if (rule.cssRules &&
          (rule.type !== CSSRule.MEDIA_RULE || matchMedia(rule.conditionText).matches) &&
          (rule.type !== CSSRule.SUPPORTS_RULE || CSS.supports(rule.conditionText))) {
        scanRules(rule.cssRules, base, depth + 1);
      }
    }
  }

  function scanSheet(sheet, depth) {
    if (!sheet || visited.has(sheet) || visited.size >= 128 || depth > 12 || sheet.disabled ||
        (sheet.media?.mediaText && !matchMedia(sheet.media.mediaText).matches)) return;
    visited.add(sheet);
    try {
      scanRules(sheet.cssRules, sheet.href || document.baseURI, depth);
    } catch (_) { /* Opaque CSS stays opaque. Never download it from the host. */ }
  }

  for (const sheet of document.styleSheets) scanSheet(sheet, 0);
  for (const sheet of document.adoptedStyleSheets || []) scanSheet(sheet, 0);

  const requests = new Map();
  for (const [key, need] of needs) {
    const options = found.get(key);
    const url = options?.size === 1 ? options.values().next().value : null;
    if (!url) { incomplete = true; continue; }
    if (!requests.has(url)) requests.set(url, []);
    requests.get(url).push(need);
  }

  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 3500);
  let total = 0;
  let bindingCount = 0;
  let requestsStarted = 0;
  const prefix = "__op_browser_font_" +
    Array.from(crypto.getRandomValues(new Uint32Array(2)), n => n.toString(16)).join("_") + "_";
  const encodedAssets = new Map();
  const bindingIds = new Map();
  try {
    for (const [url, entries] of requests) {
      if (++requestsStarted > MAX_ASSETS || total >= MAX_TOTAL_BYTES || controller.signal.aborted) {
        incomplete = true;
        break;
      }
      try {
        const bytes = await read(url, Math.min(MAX_FACE_BYTES, MAX_TOTAL_BYTES - total), controller.signal);
        const encoded = toBase64(bytes);
        let asset = encodedAssets.get(encoded);
        if (asset === undefined) {
          asset = assets.length;
          encodedAssets.set(encoded, asset);
          assets.push(encoded);
        }
        for (const { face, runs } of entries) {
          for (const { styles, base } of runs) {
            const stack = styles["font-family"] || base["font-family"];
            const binding = {
              asset, stack, family: face.family, weight: weight(styles["font-weight"] || base["font-weight"]),
              italic: face.style !== "normal", variable: face.lo !== face.hi,
            };
            const key = JSON.stringify(binding);
            let id = bindingIds.get(key);
            if (!id) {
              if (bindingCount === MAX_BINDINGS) { incomplete = true; continue; }
              id = prefix + bindingCount++;
              bindingIds.set(key, id);
              bindings[id] = binding;
            }
            styles["font-family"] = id;
            if (face.style === "oblique") styles["font-style"] = "italic";
          }
        }
      } catch (_) {
        incomplete = true;
      }
    }
  } finally {
    clearTimeout(timeout);
  }
  return result();

  async function read(url, limit, signal) {
    // No privileged transport. The existing guest's origin, CORS, content
    // blockers, mixed-content and TLS checks still apply.
    const response = await fetch(url, {
      credentials: "omit", mode: "cors", redirect: "error", referrerPolicy: "no-referrer",
      cache: "force-cache", signal,
    });
    if (!response.ok || !response.body || Number(response.headers.get("content-length")) > limit) {
      response.body?.cancel().catch(() => {});
      throw new Error("Unreadable font");
    }
    const reader = response.body.getReader();
    const chunks = [];
    let size = 0;
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        size += value.length;
        total += value.length;
        if (size > limit || total > MAX_TOTAL_BYTES) throw new Error("Font exceeds capture limit");
        chunks.push(value);
      }
    } finally {
      reader.cancel().catch(() => {});
      reader.releaseLock();
    }
    const bytes = new Uint8Array(size);
    let offset = 0;
    for (const chunk of chunks) { bytes.set(chunk, offset); offset += chunk.length; }
    return bytes;
  }

  function toBase64(bytes) {
    const chunks = [];
    for (let i = 0; i < bytes.length; i += 16384) {
      chunks.push(String.fromCharCode(...bytes.subarray(i, i + 16384)));
    }
    return btoa(chunks.join(""));
  }
}
