// CanvasKit geometry, gradients, RuntimeEffects and the per-session SVG path cache.

export const opCkClampUnit = (value, fallback = 0) => {
  const number = Number(value);
  return Number.isFinite(number) ? Math.max(0, Math.min(1, number)) : fallback;
};

// Cache successful and failed RuntimeEffect compilations by exact SkSL source.
// The cache lives for one CanvasKit bridge session, so repainting never invokes
// the SkSL compiler again for a source it has already seen.
export function opCkCreateRuntimeEffectCache(CK) {
  const entries = new Map();
  return {
    get(sksl) {
      const source = String(sksl);
      if (entries.has(source)) return entries.get(source);

      let effect = null;
      let entry = null;
      try {
        effect = CK.RuntimeEffect.Make(source, () => {});
        if (effect) {
          const reflected = new Map();
          const uniformCount = Math.max(0, Math.trunc(Number(effect.getUniformCount()) || 0));
          for (let index = 0; index < uniformCount; index++) {
            reflected.set(effect.getUniformName(index), effect.getUniform(index));
          }
          entry = {
            effect,
            reflected,
            floatCount: Math.max(0, Math.trunc(Number(effect.getUniformFloatCount()) || 0)),
          };
        }
      } catch (_error) {
        if (effect && effect.delete) effect.delete();
        entry = null;
      }
      entries.set(source, entry);
      return entry;
    },
    clear() {
      for (const entry of entries.values()) {
        try { entry?.effect.delete(); } catch (_error) {}
      }
      entries.clear();
    },
  };
}

// Bind the caller's name/value slices against CanvasKit's reflected uniform
// slots. Unknown names and arity mismatches are ignored like native Skia.
export function opCkMakeRuntimeShader(entry, uniformNames, uniforms, uniformArities, localMatrix = null, children = [], strict = false) {
  if (!entry) return null;
  try {
    const data = new Float32Array(entry.floatCount);
    const bound = strict ? new Set() : null;
    let cursor = 0;
    for (let index = 0; index < uniformNames.length; index++) {
      const rawArity = Number(uniformArities[index]);
      const arity = Number.isSafeInteger(rawArity) && rawArity >= 0 ? rawArity : 0;
      const valuesStart = cursor;
      cursor += arity;
      const name = String(uniformNames[index]);
      const info = entry.reflected.get(name);
      const expected = info ? Number(info.columns) * Number(info.rows) : 0;
      const slot = info ? Number(info.slot) : -1;
      if (!info || info.isInteger || expected !== arity
          || !Number.isSafeInteger(slot) || slot < 0
          || slot + arity > data.length || valuesStart + arity > uniforms.length) {
        if (strict && info) return null;
        continue;
      }
      if (strict && bound.has(name)) return null;
      for (let value = 0; value < arity; value++) {
        const scalar = uniforms[valuesStart + value];
        if (strict && !Number.isFinite(scalar)) return null;
        data[slot + value] = scalar;
      }
      bound?.add(name);
    }
    if (strict && (cursor !== uniforms.length || bound.size !== entry.reflected.size)) return null;
    return (children.length
      ? entry.effect.makeShaderWithChildren(data, children, localMatrix)
      : entry.effect.makeShader(data, localMatrix)) || null;
  } catch (_error) {
    return null;
  }
}

// RuntimeEffect coordinates are local to the painted node. Preset shaders
// carry the document-space node size as an exact float2 uniform, so scale that
// coordinate space to the current rect as well as anchoring its origin. The
// cursor rules intentionally mirror uniform binding above: malformed arities
// consume no values, while unknown uniforms still advance by their arity.
export function opCkRuntimeEffectLocalMatrix(
  uniformNames,
  uniforms,
  uniformArities,
  x,
  y,
  w,
  h,
) {
  let cursor = 0;
  let size = null;
  for (let index = 0; index < uniformNames.length; index++) {
    const rawArity = Number(uniformArities[index]);
    const arity = Number.isSafeInteger(rawArity) && rawArity >= 0 ? rawArity : 0;
    const valuesStart = cursor;
    cursor += arity;
    if (size || String(uniformNames[index]) !== 'size' || arity !== 2
        || valuesStart + arity > uniforms.length) {
      continue;
    }
    size = [Number(uniforms[valuesStart]), Number(uniforms[valuesStart + 1])];
  }
  if (size && Number.isFinite(size[0]) && size[0] > 0
      && Number.isFinite(size[1]) && size[1] > 0) {
    return [w / size[0], 0, x, 0, h / size[1], y, 0, 0, 1];
  }
  return [1, 0, x, 0, 1, y, 0, 0, 1];
}

export function opCkMakeRuntimeShaderForRect(
  entry,
  uniformNames,
  uniforms,
  uniformArities,
  x,
  y,
  w,
  h,
) {
  return opCkMakeRuntimeShader(
    entry,
    uniformNames,
    uniforms,
    uniformArities,
    opCkRuntimeEffectLocalMatrix(uniformNames, uniforms, uniformArities, x, y, w, h),
  );
}

// Build the row-major vertex lattice consumed by CanvasKit.MakeVertices.
// Kept pure + exported so the geometry/index contract can run under Node
// without booting a WebGL surface. CanvasKit indices are u16, so grids larger
// than 65,535 vertices take the same visible first-colour fallback as malformed
// grids instead of wrapping indices and drawing corrupt triangles.
export function opCkBuildMeshGradientData(x, y, w, h, rows, cols, colors) {
  rows = Math.trunc(Number(rows));
  cols = Math.trunc(Number(cols));
  const vertexCount = rows * cols;
  if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(w) || !Number.isFinite(h)
      || rows < 2 || cols < 2 || !Number.isSafeInteger(vertexCount)
      || vertexCount > 0xffff || colors.length !== vertexCount * 4) {
    return null;
  }

  const positions = new Float32Array(vertexCount * 2);
  const rgba = new Float32Array(vertexCount * 4);
  for (let row = 0; row < rows; row++) {
    for (let colIndex = 0; colIndex < cols; colIndex++) {
      const vertex = row * cols + colIndex;
      positions[vertex * 2] = x + (colIndex / (cols - 1)) * w;
      positions[vertex * 2 + 1] = y + (row / (rows - 1)) * h;
      const colorOffset = vertex * 4;
      rgba[colorOffset] = opCkClampUnit(colors[colorOffset]);
      rgba[colorOffset + 1] = opCkClampUnit(colors[colorOffset + 1]);
      rgba[colorOffset + 2] = opCkClampUnit(colors[colorOffset + 2]);
      rgba[colorOffset + 3] = opCkClampUnit(colors[colorOffset + 3]);
    }
  }

  const indices = new Uint16Array((rows - 1) * (cols - 1) * 6);
  let index = 0;
  for (let row = 0; row < rows - 1; row++) {
    for (let colIndex = 0; colIndex < cols - 1; colIndex++) {
      const topLeft = row * cols + colIndex;
      const topRight = topLeft + 1;
      const bottomLeft = (row + 1) * cols + colIndex;
      const bottomRight = bottomLeft + 1;
      indices.set([topLeft, topRight, bottomLeft, topRight, bottomRight, bottomLeft], index);
      index += 6;
    }
  }
  return { positions, rgba, indices };
}

export function createGeometry(CK, getCanvas, paints, makeRectShader) {
  const { col, fillPaint, strokePaint, allocFillPaint, setPaintStyle } = paints;
  const shaderPaint = (shader) => { const p = new CK.Paint(); p.setAntiAlias(true); setPaintStyle(p, CK.PaintStyle.Fill); p.setShader(shader); return p; };
  const firstStopColor = (stops, opacity) => stops.length >= 5
    ? col(
      opCkClampUnit(stops[1]),
      opCkClampUnit(stops[2]),
      opCkClampUnit(stops[3]),
      opCkClampUnit(stops[4]) * opCkClampUnit(opacity),
    )
    : col(0, 0, 0, 0);
  const gradientStops = (stops, opacity) => {
    const colors = [];
    const offsets = [];
    const alpha = opCkClampUnit(opacity);
    for (let i = 0; i + 4 < stops.length; i += 5) {
      offsets.push(opCkClampUnit(stops[i]));
      colors.push(col(
        opCkClampUnit(stops[i + 1]),
        opCkClampUnit(stops[i + 2]),
        opCkClampUnit(stops[i + 3]),
        opCkClampUnit(stops[i + 4]) * alpha,
      ));
    }
    return { colors, offsets };
  };
  const linearGradientPoints = (x, y, w, h, angleDeg) => {
    const rad = (angleDeg - 90) * Math.PI / 180;
    const cx = x + w / 2;
    const cy = y + h / 2;
    const dx = Math.cos(rad) * w / 2;
    const dy = Math.sin(rad) * h / 2;
    return { start: [cx - dx, cy - dy], end: [cx + dx, cy + dy] };
  };
  const uniformRRect = (x, y, w, h, radius) => CK.RRectXY(
    CK.LTRBRect(x, y, x + w, y + h),
    Math.max(0, radius),
    Math.max(0, radius),
  );
  const perCornerRRect = (x, y, w, h, topLeft, topRight, bottomRight, bottomLeft) => Float32Array.of(
    x, y, x + w, y + h,
    Math.max(0, topLeft), Math.max(0, topLeft),
    Math.max(0, topRight), Math.max(0, topRight),
    Math.max(0, bottomRight), Math.max(0, bottomRight),
    Math.max(0, bottomLeft), Math.max(0, bottomLeft),
  );
  const drawGradientRRect = (rrect, shader, fallbackColor) => {
    if (!shader) {
      getCanvas().drawRRect(rrect, fillPaint(...fallbackColor));
      return;
    }
    const paint = shaderPaint(shader);
    try {
      getCanvas().drawRRect(rrect, paint);
    } finally {
      paint.delete();
      if (shader.delete) shader.delete();
    }
  };
  const drawRuntimeEffectRRect = (
    rrect,
    x,
    y,
    w,
    h,
    sksl,
    uniformNames,
    uniforms,
    uniformArities,
    opacity,
    fallback,
  ) => {
    const alpha = opCkClampUnit(opacity);
    const shader = makeRectShader(sksl, uniformNames, uniforms, uniformArities, x, y, w, h);
    if (!shader) {
      getCanvas().drawRRect(rrect, fillPaint(
        opCkClampUnit(fallback[0]),
        opCkClampUnit(fallback[1]),
        opCkClampUnit(fallback[2]),
        opCkClampUnit(fallback[3]) * alpha,
      ));
      return;
    }
    const paint = shaderPaint(shader);
    paint.setAlphaf(alpha);
    try {
      getCanvas().drawRRect(rrect, paint);
    } finally {
      paint.delete();
      if (shader.delete) shader.delete();
    }
  };
  const makeLinearGradient = (points, stops, opacity) => {
    const gradient = gradientStops(stops, opacity);
    if (!gradient.colors.length) return null;
    try {
      // Flag 1 requests interpolation in premultiplied colour space, matching
      // the native Skia backend and avoiding halos around transparent stops.
      return CK.Shader.MakeLinearGradient(
        points.start,
        points.end,
        gradient.colors,
        gradient.offsets,
        CK.TileMode.Clamp,
        null,
        1,
      );
    } catch (_error) {
      return null;
    }
  };
  const makeRadialGradient = (x, y, w, h, stops, cxFrac, cyFrac, radiusFrac, opacity) => {
    const gradient = gradientStops(stops, opacity);
    if (!gradient.colors.length) return null;
    const center = [
      x + w * opCkClampUnit(cxFrac),
      y + h * opCkClampUnit(cyFrac),
    ];
    const radius = Math.max(0.01, Math.max(w, h) * opCkClampUnit(radiusFrac));
    try {
      return CK.Shader.MakeRadialGradient(
        center,
        radius,
        gradient.colors,
        gradient.offsets,
        CK.TileMode.Clamp,
        null,
        1,
      );
    } catch (_error) {
      return null;
    }
  };
  const makeAffineRadialGradient = ([a, b, c, d, e, f], stops, opacity) => {
    const gradient = gradientStops(stops, opacity);
    if (!gradient.colors.length) return null;
    try {
      return CK.Shader.MakeRadialGradient(
        [0, 0], 1, gradient.colors, gradient.offsets, CK.TileMode.Clamp,
        [a, c, e, b, d, f, 0, 0, 1], 1,
      );
    } catch (_error) {
      return null;
    }
  };
  const drawMeshGradientRRect = (rrect, x, y, w, h, rows, cols, colors, opacity) => {
    const alpha = opCkClampUnit(opacity);
    const fallback = colors.length >= 4
      ? [
        opCkClampUnit(colors[0]),
        opCkClampUnit(colors[1]),
        opCkClampUnit(colors[2]),
        opCkClampUnit(colors[3]) * alpha,
      ]
      : [0, 0, 0, 0];
    const mesh = opCkBuildMeshGradientData(x, y, w, h, rows, cols, colors);
    if (!mesh || typeof CK.MakeVertices !== 'function') {
      getCanvas().drawRRect(rrect, fillPaint(...fallback));
      return;
    }

    let vertices = null;
    try {
      vertices = CK.MakeVertices(
        CK.VertexMode.Triangles,
        mesh.positions,
        null,
        mesh.rgba,
        mesh.indices,
        true,
      );
    } catch (_error) {
      vertices = null;
    }
    if (!vertices) {
      getCanvas().drawRRect(rrect, fillPaint(...fallback));
      return;
    }

    const paint = allocFillPaint(1, 1, 1, alpha);
    getCanvas().save();
    try {
      getCanvas().clipRRect(rrect, CK.ClipOp.Intersect, true);
      getCanvas().drawVertices(vertices, CK.BlendMode.Modulate, paint);
    } finally {
      getCanvas().restore();
      paint.delete();
      vertices.delete();
    }
  };

  const pathIsFinite = (bounds) => bounds && bounds.length >= 4 && bounds.every((v) => Number.isFinite(v));
  const fitPathToRect = (path, x, y, w, h) => {
    if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
      path.transform(CK.Matrix.translated(x, y));
      return path;
    }
    // Match native Skia's `compute_tight_bounds`: control points may sit far
    // outside the actual Bezier curve, so loose bounds can visibly shrink or
    // offset a fitted path. Older CanvasKit builds lack the tight API; retain
    // `getBounds` as a compatibility fallback.
    let bounds = null;
    if (typeof path.computeTightBounds === 'function') {
      try { bounds = path.computeTightBounds(); } catch (_error) { bounds = null; }
    }
    if (!pathIsFinite(bounds)) {
      try { bounds = path.getBounds(); } catch (_error) { bounds = null; }
    }
    if (!pathIsFinite(bounds)) {
      path.transform(CK.Matrix.translated(x, y));
      return path;
    }
    const nativeW = bounds[2] - bounds[0];
    const nativeH = bounds[3] - bounds[1];
    const sx = Math.abs(nativeW) > 0.01 ? w / nativeW : 1;
    const sy = Math.abs(nativeH) > 0.01 ? h / nativeH : 1;
    const tx = x - bounds[0] * sx;
    const ty = y - bounds[1] * sy;
    path.transform(CK.Matrix.multiply(CK.Matrix.translated(tx, ty), CK.Matrix.scaled(sx, sy)));
    return path;
  };

  // Parsed-SVG-path cache. `CK.Path.MakeFromSVGString` is the dominant per-icon
  // cost, and every chrome icon / lucide glyph / brand logo / vector node
  // re-parsed its `d` string on EVERY frame (mirrors what the native backend
  // avoids via `svg_path_cache`). Cache the parsed, untransformed path keyed on
  // `d`; callers draw a `.copy()` they transform + delete, leaving the cached
  // original pristine. Bounded — on overflow drop all (a full refill is one
  // frame) and delete the wasm-heap paths so they don't leak.
  const SVG_PATH_CACHE_CAP = 1024;
  const svgPathCache = new Map();
  const cachedSvgPath = (d) => {
    let base = svgPathCache.get(d);
    if (!base) {
      base = CK.Path.MakeFromSVGString(d);
      if (!base) return null;
      if (svgPathCache.size >= SVG_PATH_CACHE_CAP) {
        for (const v of svgPathCache.values()) v.delete();
        svgPathCache.clear();
      }
      svgPathCache.set(d, base);
    }
    return base.copy();
  };

  const draw = {
    fillRect(x, y, w, h, r, g, b, a) { const p = fillPaint(r, g, b, a); getCanvas().drawRect(CK.LTRBRect(x, y, x + w, y + h), p); },
    strokeRect(x, y, w, h, r, g, b, a, sw) { const p = strokePaint(r, g, b, a, sw); getCanvas().drawRect(CK.LTRBRect(x, y, x + w, y + h), p); },
    fillRoundRect(x, y, w, h, rad, r, g, b, a) { const p = fillPaint(r, g, b, a); getCanvas().drawRRect(CK.RRectXY(CK.LTRBRect(x, y, x + w, y + h), rad, rad), p); },
    fillDropShadow(x, y, w, h, radius, blur, r, g, b, a) {
      // Like native, use half the caller's zoom-adjusted blur radius as a
      // device-space sigma. The canvas matrix still transforms the geometry.
      const sigma = blur * 0.5;
      const mask = sigma > 0 && CK.MaskFilter && CK.MaskFilter.MakeBlur
        ? CK.MaskFilter.MakeBlur(CK.BlurStyle.Normal, sigma, false)
        : null;
      const rrect = uniformRRect(x, y, w, h, radius);
      if (!mask) {
        getCanvas().drawRRect(rrect, fillPaint(r, g, b, a));
        return;
      }
      const paint = allocFillPaint(r, g, b, a);
      try {
        paint.setMaskFilter(mask);
        getCanvas().drawRRect(rrect, paint);
      } finally {
        paint.delete();
        mask.delete();
      }
    },
    fillRoundRectPerCorner(x, y, w, h, tl, tr, br, bl, r, g, b, a) {
      const rr = Float32Array.of(x, y, x + w, y + h, tl, tl, tr, tr, br, br, bl, bl);
      const p = fillPaint(r, g, b, a); getCanvas().drawRRect(rr, p);
    },
    fillLinearGradientRect(x, y, w, h, line, stops, opacity) {
      if (stops.length < 5) return;
      const points = { start: [line[0], line[1]], end: [line[2], line[3]] };
      drawGradientRRect(
        uniformRRect(x, y, w, h, 0),
        makeLinearGradient(points, stops, opacity),
        firstStopColor(stops, opacity),
      );
    },
    fillPlacedGradientRect(x, y, w, h, geometry, radial, stops, opacity) {
      if (!radial) {
        this.fillLinearGradientRect(x, y, w, h, geometry, stops, opacity);
      } else if (stops.length >= 5) {
        drawGradientRRect(
          uniformRRect(x, y, w, h, 0),
          makeAffineRadialGradient(geometry, stops, opacity),
          firstStopColor(stops, opacity),
        );
      }
    },
    fillRoundRectLinearGradient(x, y, w, h, radius, stops, angleDeg, opacity) {
      if (stops.length < 5) return;
      drawGradientRRect(
        uniformRRect(x, y, w, h, radius),
        makeLinearGradient(linearGradientPoints(x, y, w, h, angleDeg), stops, opacity),
        firstStopColor(stops, opacity),
      );
    },
    fillRoundRectLinearGradientPerCorner(x, y, w, h, tl, tr, br, bl, stops, angleDeg, opacity) {
      if (stops.length < 5) return;
      drawGradientRRect(
        perCornerRRect(x, y, w, h, tl, tr, br, bl),
        makeLinearGradient(linearGradientPoints(x, y, w, h, angleDeg), stops, opacity),
        firstStopColor(stops, opacity),
      );
    },
    fillRoundRectRadialGradient(x, y, w, h, radius, stops, cxFrac, cyFrac, radiusFrac, opacity) {
      if (stops.length < 5) return;
      drawGradientRRect(
        uniformRRect(x, y, w, h, radius),
        makeRadialGradient(x, y, w, h, stops, cxFrac, cyFrac, radiusFrac, opacity),
        firstStopColor(stops, opacity),
      );
    },
    fillRoundRectRadialGradientPerCorner(x, y, w, h, tl, tr, br, bl, stops, cxFrac, cyFrac, radiusFrac, opacity) {
      if (stops.length < 5) return;
      drawGradientRRect(
        perCornerRRect(x, y, w, h, tl, tr, br, bl),
        makeRadialGradient(x, y, w, h, stops, cxFrac, cyFrac, radiusFrac, opacity),
        firstStopColor(stops, opacity),
      );
    },
    fillRoundRectMeshGradient(x, y, w, h, radius, rows, cols, colors, opacity) {
      if (colors.length < 4) return;
      drawMeshGradientRRect(
        uniformRRect(x, y, w, h, radius),
        x, y, w, h, rows, cols, colors, opacity,
      );
    },
    fillRoundRectMeshGradientPerCorner(x, y, w, h, tl, tr, br, bl, rows, cols, colors, opacity) {
      if (colors.length < 4) return;
      drawMeshGradientRRect(
        perCornerRRect(x, y, w, h, tl, tr, br, bl),
        x, y, w, h, rows, cols, colors, opacity,
      );
    },
    fillRoundRectShader(x, y, w, h, radius, sksl, uniformNames, uniforms, uniformArities, opacity, fr, fg, fb, fa) {
      drawRuntimeEffectRRect(
        uniformRRect(x, y, w, h, radius),
        x,
        y,
        w,
        h,
        sksl,
        uniformNames,
        uniforms,
        uniformArities,
        opacity,
        [fr, fg, fb, fa],
      );
    },
    fillRoundRectShaderPerCorner(x, y, w, h, tl, tr, br, bl, sksl, uniformNames, uniforms, uniformArities, opacity, fr, fg, fb, fa) {
      drawRuntimeEffectRRect(
        perCornerRRect(x, y, w, h, tl, tr, br, bl),
        x,
        y,
        w,
        h,
        sksl,
        uniformNames,
        uniforms,
        uniformArities,
        opacity,
        [fr, fg, fb, fa],
      );
    },
    strokeRoundRect(x, y, w, h, rad, r, g, b, a, sw) { const p = strokePaint(r, g, b, a, sw); getCanvas().drawRRect(CK.RRectXY(CK.LTRBRect(x, y, x + w, y + h), rad, rad), p); },
    strokeRoundRectPerCorner(x, y, w, h, tl, tr, br, bl, r, g, b, a, sw) {
      const rr = Float32Array.of(x, y, x + w, y + h, tl, tl, tr, tr, br, br, bl, bl);
      const p = strokePaint(r, g, b, a, sw); getCanvas().drawRRect(rr, p);
    },
    fillOval(x, y, w, h, r, g, b, a) { const p = fillPaint(r, g, b, a); getCanvas().drawOval(CK.LTRBRect(x, y, x + w, y + h), p); },
    strokeOval(x, y, w, h, r, g, b, a, sw) { const p = strokePaint(r, g, b, a, sw); getCanvas().drawOval(CK.LTRBRect(x, y, x + w, y + h), p); },
    strokeLine(x1, y1, x2, y2, r, g, b, a, sw) { const p = strokePaint(r, g, b, a, sw); getCanvas().drawLine(x1, y1, x2, y2, p); },

    fillPolygon(pts, r, g, b, a) {
      const path = new CK.Path(); path.moveTo(pts[0], pts[1]);
      for (let i = 2; i < pts.length; i += 2) path.lineTo(pts[i], pts[i + 1]);
      path.close();
      const p = fillPaint(r, g, b, a); getCanvas().drawPath(path, p); path.delete();
    },
    // SVG path d-string scaled by `size/viewbox` and translated to (tx,ty).
    strokeSvgPath(d, tx, ty, scale, r, g, b, a, sw) {
      const path = cachedSvgPath(d); if (!path) return;
      const m = CK.Matrix.multiply(CK.Matrix.translated(tx, ty), CK.Matrix.scaled(scale, scale));
      path.transform(m);
      const p = strokePaint(r, g, b, a, sw); getCanvas().drawPath(path, p); path.delete();
    },
    fillSvgPath(d, tx, ty, scale, evenOdd, r, g, b, a) {
      const path = cachedSvgPath(d); if (!path) return;
      if (evenOdd) path.setFillType(CK.FillType.EvenOdd);
      const m = CK.Matrix.multiply(CK.Matrix.translated(tx, ty), CK.Matrix.scaled(scale, scale));
      path.transform(m);
      const p = fillPaint(r, g, b, a); getCanvas().drawPath(path, p); path.delete();
    },
    fillSvgPathInRect(d, x, y, w, h, evenOdd, r, g, b, a) {
      const path = cachedSvgPath(d); if (!path) return;
      if (evenOdd) path.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(path, x, y, w, h);
      const p = fillPaint(r, g, b, a); getCanvas().drawPath(path, p); path.delete();
    },
    strokeSvgPathInRect(d, x, y, w, h, r, g, b, a, sw, pattern = []) {
      const path = cachedSvgPath(d); if (!path) return;
      if (pattern.length >= 3) {
        fitPathToRect(path, x, y, Math.max(w, 0.0001), Math.max(h, 0.0001));
        const paint = new CK.Paint();
        let effect;
        try {
          // Do not attach an effect to the shared, cached solid-stroke paint.
          paint.setColor(CK.Color4f(r, g, b, a));
          paint.setAntiAlias(true);
          paint.setStyle(CK.PaintStyle.Stroke);
          paint.setStrokeWidth(sw);
          paint.setStrokeCap([CK.StrokeCap.Butt, CK.StrokeCap.Round, CK.StrokeCap.Square][pattern[1]]);
          paint.setStrokeJoin([CK.StrokeJoin.Miter, CK.StrokeJoin.Round, CK.StrokeJoin.Bevel][pattern[2]]);
          if (pattern.length >= 5) {
            effect = CK.PathEffect.MakeDash(pattern.subarray(3), pattern[0]);
            if (effect) paint.setPathEffect(effect);
          }
          getCanvas().drawPath(path, paint);
        } finally {
          paint.delete();
          effect?.delete();
          path.delete();
        }
        return;
      }
      fitPathToRect(path, x, y, w, h);
      const p = strokePaint(r, g, b, a, sw); getCanvas().drawPath(path, p); path.delete();
    },
    fillSvgPathInRectLinearGradient(d, x, y, w, h, evenOdd, stops, angleDeg, opacity) {
      const path = cachedSvgPath(d); if (!path) return;
      if (evenOdd) path.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(path, x, y, w, h);
      if (stops.length < 5) { path.delete(); return; }
      const shader = makeLinearGradient(linearGradientPoints(x, y, w, h, angleDeg), stops, opacity);
      if (shader) {
        // shaderPaint always allocates fresh (one-off effect, excluded from
        // the shared cache) — this instance owns its own delete.
        const p = shaderPaint(shader);
        getCanvas().drawPath(path, p);
        p.delete();
        if (shader.delete) shader.delete();
      } else {
        const p = fillPaint(...firstStopColor(stops, opacity));
        getCanvas().drawPath(path, p);
      }
      path.delete();
    },
    fillSvgPathInRectRadialGradient(d, x, y, w, h, evenOdd, stops, cxFrac, cyFrac, radiusFrac, opacity) {
      const path = cachedSvgPath(d); if (!path) return;
      if (evenOdd) path.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(path, x, y, w, h);
      if (stops.length < 5) { path.delete(); return; }
      const shader = makeRadialGradient(x, y, w, h, stops, cxFrac, cyFrac, radiusFrac, opacity);
      if (shader) {
        // shaderPaint always allocates fresh (one-off effect, excluded from
        // the shared cache) — this instance owns its own delete.
        const p = shaderPaint(shader);
        getCanvas().drawPath(path, p);
        p.delete();
        if (shader.delete) shader.delete();
      } else {
        const p = fillPaint(...firstStopColor(stops, opacity));
        getCanvas().drawPath(path, p);
      }
      path.delete();
    },
    fillInnerShadowSvgPath(d, x, y, w, h, evenOdd, offsetX, offsetY, blur, r, g, b, a) {
      const path = cachedSvgPath(d); if (!path) return;
      if (evenOdd) path.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(path, x, y, w, h);
      const offsetPath = cachedSvgPath(d);
      if (!offsetPath) { path.delete(); return; }
      if (evenOdd) offsetPath.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(offsetPath, x, y, w, h);
      offsetPath.transform(CK.Matrix.translated(offsetX, offsetY));

      getCanvas().save();
      getCanvas().clipPath(path, CK.ClipOp.Intersect, true);
      getCanvas().saveLayer(null, CK.LTRBRect(x, y, x + w, y + h));

      const fill = fillPaint(r, g, b, a);
      getCanvas().drawPath(path, fill);

      // Dedicated (allocated + deleted) paint: `cut` carries a one-off blend
      // mode + blur mask filter, so it is excluded from the shared fill-
      // paint cache by design — reusing the cache here would leak DstOut /
      // the blur mask into every later `fillPaint()` caller.
      const cut = allocFillPaint(0, 0, 0, 1);
      cut.setBlendMode(CK.BlendMode.DstOut);
      let mask = null;
      const sigma = blur * 0.5;
      if (sigma > 0 && CK.MaskFilter && CK.MaskFilter.MakeBlur) {
        // Document zoom is already in blur; apply the canvas device scale.
        mask = CK.MaskFilter.MakeBlur(CK.BlurStyle.Normal, sigma, true);
        if (mask) cut.setMaskFilter(mask);
      }
      getCanvas().drawPath(offsetPath, cut);

      cut.delete(); if (mask && mask.delete) mask.delete();
      getCanvas().restore();
      getCanvas().restore();
      offsetPath.delete(); path.delete();
    },
  };
  return {
    draw,
    clipSvgPathInRect(d, x, y, w, h, flags) {
      const path = cachedSvgPath(d);
      if (!path) {
        getCanvas().clipRect(CK.LTRBRect(0, 0, 0, 0), CK.ClipOp.Intersect, true);
        return;
      }
      if (flags & 1) path.setFillType(CK.FillType.EvenOdd);
      fitPathToRect(path, x, y, w, h);
      getCanvas().clipPath(path, flags & 2 ? CK.ClipOp.Difference : CK.ClipOp.Intersect, true);
      path.delete();
    },
  };
}
