// CanvasKit offscreens always come from the active surface. This shares its
// GrDirectContext under WebGL (and stays raster during offline raster export).
// No browser canvas, readPixels, or texture upload is used for scene captures.
export function createTexturePipeline(CK, api, orderedShadowProgram) {
  const stack = [];
  const top = () => stack.at(-1);
  const rgba = (r, g, b, a) => CK.Color4f(r, g, b, a);
  const alpha = (value) => Math.max(0, Math.min(1, value));
  const rect = (x, y, w, h) => CK.LTRBRect(x, y, x + w, y + h);
  const origin = (x, y) => CK.Matrix.translated(x, y);
  const product = (...matrices) => CK.Matrix.multiply(...matrices);
  const snapshot = (target) => target && !target.legacy.length
    ? target.surface.makeImageSnapshot()
    : null;
  const compatibleSurface = (surface, width, height) => surface.makeSurface({
    width, height, colorType: CK.ColorType.RGBA_8888, alphaType: CK.AlphaType.Premul,
    colorSpace: CK.ColorSpace.SRGB,
  });
  function inDeviceSpace(canvas, draw) {
    const inverse = CK.Matrix.invert(canvas.getTotalMatrix());
    if (!inverse) return false;
    canvas.save();
    try {
      canvas.concat(inverse);
      draw();
    } finally { canvas.restore(); }
    return true;
  }

  function clippedInDeviceSpace(canvas, clip, draw) {
    canvas.save();
    try {
      canvas.clipRect(clip, CK.ClipOp.Intersect, false);
      return inDeviceSpace(canvas, draw);
    } finally { canvas.restore(); }
  }

  function begin(bounded, x, y, w, h, backdrop) {
    const parent = api.target();
    let surface = null;
    let parentPixels = null;
    try {
      const matrix = parent.canvas.getTotalMatrix();
      const [left, topEdge, right, bottom] = parent.canvas.getDeviceClipBounds();
      let clip = [left, topEdge, right, bottom];
      if (bounded) {
        if (!(w > 0 && h > 0) || ![x, y, w, h].every(Number.isFinite)) return false;
        const points = CK.Matrix.mapPoints(matrix, [x, y, x + w, y, x + w, y + h, x, y + h]);
        if (!points.every(Number.isFinite)) return false;
        const xs = [points[0], points[2], points[4], points[6]];
        const ys = [points[1], points[3], points[5], points[7]];
        clip = [Math.max(left, Math.floor(Math.min(...xs))), Math.max(topEdge, Math.floor(Math.min(...ys))),
          Math.min(right, Math.ceil(Math.max(...xs))), Math.min(bottom, Math.ceil(Math.max(...ys)))];
      }
      const width = clip[2] - clip[0];
      const height = clip[3] - clip[1];
      if (!(width > 0 && height > 0) || width * height > 16_777_216) return false;
      surface = compatibleSurface(parent.surface, width, height);
      if (!surface) return false;
      if (backdrop) parentPixels = snapshot(top());
      const canvas = surface.getCanvas();
      canvas.clear(CK.TRANSPARENT);
      canvas.concat(product(origin(-clip[0], -clip[1]), matrix));
      const capture = { surface, canvas, parent, parentPixels, x: clip[0], y: clip[1], legacy: [] };
      stack.push(capture);
      api.useTarget(capture);
      return true;
    } catch (_error) {
      for (const owned of [parentPixels, surface]) {
        try { owned?.delete(); } catch (_error) {}
      }
      return false;
    }
  }

  function finish(opacity, blend, mask) {
    const target = stack.pop();
    if (!target) return;
    const { parent, surface, parentPixels, x, y } = target;
    api.useTarget(parent);
    let image = null;
    let paint = null;
    let luma = null;
    try {
      image = surface.makeImageSnapshot();
      if (!image) return;
      paint = new CK.Paint();
      if (mask) {
        paint.setBlendMode(CK.BlendMode.DstIn);
        if (mask === 2) {
          luma = CK.ColorFilter.MakeLuma();
          if (luma) paint.setColorFilter(luma);
        }
      } else {
        paint.setAlphaf(alpha(opacity));
        api.setColorBlend(paint, blend);
      }
      inDeviceSpace(parent.canvas, () => parent.canvas.drawImage(image, x, y, paint));
    } catch (_error) {
      // A lost capture has no pixels to composite. Subsequent operations
      // still address the parent target restored above.
    } finally {
      for (const owned of [paint, luma, image, parentPixels, surface]) {
        try { owned?.delete(); } catch (_error) {}
      }
    }
  }

  function drawShader(x, y, w, h, zoom, sksl, names, values, arities, inputs, opacity, blend, textureExtents = [], field = null) {
    const active = api.target();
    const candidate = top();
    const target = candidate && candidate.canvas === active.canvas && candidate.surface === active.surface
      && !candidate.legacy.length ? candidate : null;
    // The ordinary entry point still requires a texture layer. A generated
    // field (with optional bitmap children) does not sample the destination.
    if ((!field && !target) || (field && !field.live())) return false;
    const { canvas } = active;
    const local = [zoom, 0, x, 0, zoom, y, 0, 0, 1];
    const toDevice = product(canvas.getTotalMatrix(), local);
    const children = [];
    const extentNames = [];
    const extentValues = [];
    let source = null;
    let shader = null;
    let paint = null;
    try {
      for (let i = 0; i < inputs.length; i += 3) {
        const [kind, lo, hi] = inputs.subarray(i, i + 3);
        let image;
        let matrix;
        if (kind === 3 && field) {
          image = field.image;
          matrix = field.matrix;
        } else if (kind === 0) {
          if (!target) return false;
          source ??= snapshot(target);
          image = source;
          matrix = CK.Matrix.invert(toDevice);
        } else if (kind === 1) {
          if (!target) return false;
          image = target.parentPixels;
          matrix = CK.Matrix.invert(product(origin(target.x, target.y), toDevice));
        } else if (kind === 2) {
          image = api.image(lo, hi);
          if (image) matrix = CK.Matrix.scaled(w / (zoom * image.width()), h / (zoom * image.height()));
        } else return false;
        if (!image || !matrix) return false;
        const slot = textureExtents[i / 3];
        // The shared FieldBinding already supplies its virtual extent.
        if (slot && kind !== 3) {
          extentNames.push(slot);
          if (kind === 2) extentValues.push(image.width(), image.height());
          else extentValues.push(
            Math.max(1, Math.round(w / zoom * Math.hypot(toDevice[0], toDevice[3]))),
            Math.max(1, Math.round(h / zoom * Math.hypot(toDevice[1], toDevice[4]))),
          );
        }
        // R224 allocates the signed F16 field with the target's color-space
        // metadata. CanvasKit has no raw shader entry point, so an identical
        // color space and opaque alpha are essential to preserving the data.
        const tile = kind === 3 ? CK.TileMode.Clamp : CK.TileMode.Decal;
        const child = image.makeShaderOptions(tile, tile,
          CK.FilterMode.Linear, CK.MipmapMode.None, matrix);
        if (!child) return false;
        children.push(child);
      }
      shader = extentNames.length
        ? api.shader(sksl, [...names, ...extentNames], Float32Array.from([...values, ...extentValues]),
            Uint32Array.from([...arities, ...extentNames.map(() => 2)]), local, children, !!field)
        : api.shader(sksl, names, values, arities, local, children, !!field);
      if (!shader) return false;
      paint = new CK.Paint();
      paint.setShader(shader);
      paint.setAlphaf(alpha(opacity));
      paint.setAntiAlias(true);
      if (blend < 0) paint.setBlendMode(CK.BlendMode.Src);
      else if (api.setColorBlend(paint, blend, !!field) === false) return false;
      if (field && !field.live()) return false;
      canvas.drawRect(rect(x, y, w, h), paint);
      return true;
    } catch (_error) {
      return false;
    } finally {
      // Loss on one JS handle must not prevent releasing the others.
      for (const owned of [paint, shader, ...children, source]) {
        try { owned?.delete(); } catch (_error) {}
      }
    }
  }

  function blendedShadow(target, source, clip, offsetX, offsetY, sx, sy, ink, mode) {
    let blender = null, filter = null, scratch = null, shadow = null, program = null, paint = null;
    const children = [];
    try {
      if (!orderedShadowProgram || !target.parentPixels) return false;
      const blend = api.makeColorBlender(mode);
      if (!blend?.blender) return false;
      // Bind the built-in mode as a real SkBlender child. Reading the mask
      // and parent in device pixels prevents resampling shifted content.
      blender = blend.blender;
      filter = CK.ImageFilter.MakeDropShadowOnly(offsetX, offsetY, sx, sy, ink, null);
      if (!filter) return false;
      const width = source.width(), height = source.height();
      scratch = compatibleSurface(target.surface, width, height);
      if (!scratch) return false;
      const shadowCanvas = scratch.getCanvas();
      shadowCanvas.clear(CK.TRANSPARENT);
      paint = new CK.Paint();
      paint.setImageFilter(filter);
      shadowCanvas.drawImage(source, 0, 0, paint);
      shadow = scratch.makeImageSnapshot();
      if (!shadow) return false;
      for (const [image, matrix] of [[source, null], [shadow, null], [target.parentPixels, origin(-target.x, -target.y)]]) {
        const child = image.makeShaderOptions(CK.TileMode.Decal, CK.TileMode.Decal,
          CK.FilterMode.Nearest, CK.MipmapMode.None, matrix);
        if (!child) return false;
        children.push(child);
      }
      program = api.shader(orderedShadowProgram, ['additive'], Float32Array.of(blend.additive ? 1 : 0),
        Uint32Array.of(1), null, [...children, blender]);
      if (!program) return false;
      paint.setImageFilter(null);
      paint.setShader(program);
      paint.setBlendMode(CK.BlendMode.Src);
      return clippedInDeviceSpace(target.canvas, clip, () => target.canvas.drawRect(rect(0, 0, width, height), paint));
    } catch (_error) {
      return false;
    } finally {
      paint?.delete();
      program?.delete();
      for (const child of children) child.delete();
      blender?.delete();
      shadow?.delete();
      scratch?.delete();
      filter?.delete();
    }
  }

  function filter(x, y, w, h, kind, sigma, dx, dy, r, g, b, a, mode = 0) {
    const target = top();
    if (!target || target.legacy.length) return;
    const { canvas, parentPixels } = target;
    const m = canvas.getTotalMatrix();
    const sx = Math.min(sigma * Math.hypot(m[0], m[3]), 128);
    const sy = Math.min(sigma * Math.hypot(m[1], m[4]), 128);
    const source = kind === 1 ? parentPixels : snapshot(target);
    if (!source) return;
    let filter = null;
    let paint = null;
    try {
      const offsetX = m[0] * dx + m[1] * dy, offsetY = m[3] * dx + m[4] * dy;
      const clip = rect(x, y, w, h);
      if (kind === 2 && mode && blendedShadow(target, source, clip, offsetX, offsetY, sx, sy, rgba(r, g, b, a), mode)) return;
      filter = kind === 2
        ? CK.ImageFilter.MakeDropShadow(offsetX, offsetY, sx, sy, rgba(r, g, b, a), null)
        : CK.ImageFilter.MakeBlur(sx, sy, CK.TileMode.Decal, null);
      if (!filter) return;
      paint = new CK.Paint();
      paint.setImageFilter(filter);
      paint.setBlendMode(kind === 1 ? CK.BlendMode.DstOver : CK.BlendMode.Src);
      clippedInDeviceSpace(canvas, clip, () => canvas.drawImage(source,
        kind === 1 ? -target.x : 0, kind === 1 ? -target.y : 0, paint));
    } finally {
      paint?.delete();
      filter?.delete();
      if (kind !== 1) source.delete();
    }
  }

  function legacyLayer() {
    const target = top();
    if (target && target.canvas === api.target().canvas) target.legacy.push(target.canvas.getSaveCount());
  }
  function beforeRestore() {
    const target = top();
    if (target && target.canvas === api.target().canvas && target.legacy.at(-1) === target.canvas.getSaveCount()) {
      target.legacy.pop();
    }
  }
  return { begin, finish, drawShader, filter, legacyLayer, beforeRestore };
}

export function texturePipelineFactory() { return createTexturePipeline; }
