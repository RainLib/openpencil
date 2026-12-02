// CanvasKit offscreens always come from the active surface. This shares its
// GrDirectContext under WebGL (and stays raster during offline raster export).
// No browser canvas, readPixels, or texture upload is used for scene captures.
export function createTexturePipeline(CK, api, orderedShadowProgram) {
  const stack = [];
  const top = () => stack.at(-1);
  const legacy = new WeakMap();
  const hasLegacy = (canvas) => !!legacy.get(canvas)?.length;
  const rgba = (r, g, b, a) => CK.Color4f(r, g, b, a);
  const alpha = (value) => Math.max(0, Math.min(1, value));
  const rect = (x, y, w, h) => CK.LTRBRect(x, y, x + w, y + h);
  const origin = (x, y) => CK.Matrix.translated(x, y);
  const product = (...matrices) => CK.Matrix.multiply(...matrices);
  const sameTarget = (a, b) => a?.canvas === b.canvas && a.surface === b.surface;
  const activeCapture = (active) => sameTarget(top(), active) ? top() : null;
  const snapshot = (target) => target && !hasLegacy(target.canvas)
    ? target.surface.makeImageSnapshot()
    : null;
  const compatibleSurface = (surface, width, height) => surface.makeSurface({
    width, height, colorType: CK.ColorType.RGBA_8888, alphaType: CK.AlphaType.Premul,
    colorSpace: CK.ColorSpace.SRGB,
  });
  const release = (owned) => { try { owned?.delete(); } catch (_error) {} };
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

  function deviceRegion(canvas, bounded, x, y, w, h) {
    const matrix = canvas.getTotalMatrix();
    const [left, topEdge, right, bottom] = canvas.getDeviceClipBounds();
    let clip = [left, topEdge, right, bottom];
    if (bounded) {
      if (!(w > 0 && h > 0) || ![x, y, w, h].every(Number.isFinite)) return null;
      const points = CK.Matrix.mapPoints(matrix, [x, y, x + w, y, x + w, y + h, x, y + h]);
      if (!points.every(Number.isFinite)) return null;
      const xs = [points[0], points[2], points[4], points[6]];
      const ys = [points[1], points[3], points[5], points[7]];
      clip = [Math.max(left, Math.floor(Math.min(...xs))), Math.max(topEdge, Math.floor(Math.min(...ys))),
        Math.min(right, Math.ceil(Math.max(...xs))), Math.min(bottom, Math.ceil(Math.max(...ys)))];
    }
    const width = clip[2] - clip[0];
    const height = clip[3] - clip[1];
    if (!(width > 0 && height > 0) || width * height > 16_777_216) return null;
    return { width, height, x: clip[0], y: clip[1], matrix };
  }

  function begin(bounded, x, y, w, h, backdrop) {
    const parent = api.target();
    let surface = null;
    let parentPixels = null;
    try {
      const region = deviceRegion(parent.canvas, bounded, x, y, w, h);
      if (!region) return false;
      surface = compatibleSurface(parent.surface, region.width, region.height);
      if (!surface) return false;
      if (backdrop) parentPixels = snapshot(activeCapture(parent));
      const canvas = surface.getCanvas();
      canvas.clear(CK.TRANSPARENT);
      canvas.concat(product(origin(-region.x, -region.y), region.matrix));
      const capture = { surface, canvas, parent, parentPixels, x: region.x, y: region.y };
      stack.push(capture);
      api.useTarget(capture);
      return true;
    } catch (_error) {
      release(parentPixels);
      release(surface);
      return false;
    }
  }

  function finish(opacity, blend, mask) {
    if (!activeCapture(api.target())) return;
    const target = stack.pop();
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
      for (const owned of [paint, luma, image, parentPixels, surface]) release(owned);
    }
  }

  function prepareShader(pass, local, bind, strict) {
    const { sksl, names, values, arities, inputs, textureExtents } = pass;
    const children = [];
    const extentNames = [];
    const extentValues = [];
    try {
      for (let i = 0; i < inputs.length; i += 3) {
        const [kind, lo, hi] = inputs.subarray(i, i + 3);
        const slot = textureExtents[i / 3];
        const childInput = bind(kind, lo, hi, slot);
        if (!childInput?.image || !childInput.matrix) return null;
        const { image, matrix, extent } = childInput;
        if (slot && extent) {
          extentNames.push(slot);
          extentValues.push(...extent);
        }
        // R224 allocates the signed F16 field with the target's color-space
        // metadata. CanvasKit has no raw shader entry point, so an identical
        // color space and opaque alpha are essential to preserving the data.
        const tile = kind === 3 ? CK.TileMode.Clamp : CK.TileMode.Decal;
        const child = image.makeShaderOptions(tile, tile,
          CK.FilterMode.Linear, CK.MipmapMode.None, matrix);
        if (!child) return null;
        children.push(child);
      }
      return extentNames.length
        ? api.shader(sksl, [...names, ...extentNames], Float32Array.from([...values, ...extentValues]),
            Uint32Array.from([...arities, ...extentNames.map(() => 2)]), local, children, strict)
        : api.shader(sksl, names, values, arities, local, children, strict);
    } finally {
      // RuntimeEffect retains the child shaders that it binds.
      for (const child of children) release(child);
    }
  }

  function bitmapInput(width, height, lo, hi) {
    const image = api.image(lo, hi);
    if (!image) return null;
    const extent = [image.width(), image.height()];
    if (!extent.every((side) => Number.isSafeInteger(side) && side > 0)) return null;
    return { image, extent, matrix: CK.Matrix.scaled(width / extent[0], height / extent[1]) };
  }

  function drawShader(x, y, w, h, zoom, sksl, names, values, arities, inputs, opacity, blend, textureExtents = [], field = null) {
    const active = api.target();
    const { canvas } = active;
    const target = !hasLegacy(canvas) && activeCapture(active);
    // The ordinary entry point still requires a texture layer. A generated
    // field (with optional bitmap children) does not sample the destination.
    if ((!field && !target) || (field && !field.live())) return false;
    const local = [zoom, 0, x, 0, zoom, y, 0, 0, 1];
    let source = null;
    let shader = null;
    let paint = null;
    try {
      const toDevice = product(canvas.getTotalMatrix(), local);
      const bind = (kind, lo, hi, extentSlot) => {
        if (kind === 3) return field;
        if (kind === 2) return bitmapInput(w / zoom, h / zoom, lo, hi);
        if (!target || (kind !== 0 && kind !== 1)) return null;
        if (kind === 0) source ??= snapshot(target);
        const image = kind === 0 ? source : target.parentPixels;
        const matrix = CK.Matrix.invert(kind === 0 ? toDevice : product(origin(target.x, target.y), toDevice));
        const extent = extentSlot && [
          Math.max(1, Math.round(w / zoom * Math.hypot(toDevice[0], toDevice[3]))),
          Math.max(1, Math.round(h / zoom * Math.hypot(toDevice[1], toDevice[4]))),
        ];
        return { image, matrix, extent };
      };
      shader = prepareShader({sksl, names, values, arities, inputs, textureExtents}, local, bind, !!field);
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
      for (const owned of [paint, shader, source]) release(owned);
    }
  }

  const fragmentMatrix = (p) => [p.zoom, 0, p.logicalOrigin[0], 0, p.zoom, p.logicalOrigin[1], 0, 0, 1];

  // Lease the receiver's actual lower scene, not whatever target is
  // currently active when an earlier cut first asks for it.
  function lowerScene(receiver, pass) {
    if (hasLegacy(receiver.canvas)) return null;
    const matrix = CK.Matrix.invert(product(receiver.canvas.getTotalMatrix(), fragmentMatrix(pass)));
    if (!matrix) return null;
    let image = null;
    return {
      matrix,
      getImage: () => image ??= snapshot(receiver),
      dispose: () => { release(image); image = null; },
    };
  }

  // A throwing or unbalanced Rust replay must not leave an ordinary layer
  // on this pipeline's stack or accidentally composite it into the parent.
  function withScratchTarget(target, replay) {
    const parent = api.target();
    const depth = stack.length;
    const saves = target.canvas.getSaveCount();
    api.useTarget(target);
    try {
      return replay() !== false && stack.length === depth
        && sameTarget(target, api.target()) && target.canvas.getSaveCount() === saves;
    } finally {
      while (stack.length > depth) {
        const abandoned = stack.pop();
        release(abandoned.parentPixels);
        release(abandoned.surface);
      }
      api.useTarget(parent);
    }
  }

  function drawPenEffect(pass, resources) {
    const active = api.target(), {canvas} = active;
    const { object, field, lower, live, size, clipBackdrop, clipTarget, makeStage } = resources;
    const output = rect(...pass.bounds);
    let shader, ink, composite, stage, image, blurPaint, blur;
    try {
      if (!live()) return false;
      shader = prepareShader(pass, fragmentMatrix(pass), (kind, lo, hi) => {
        if (kind === 0) return object;
        if (kind === 3) return field;
        if (kind === 2) return bitmapInput(size[0], size[1], lo, hi);
        const image = lower?.getImage();
        return image && { image, matrix: lower.matrix, extent: [image.width(), image.height()] };
      }, true);
      if (!shader) return false;
      ink = new CK.Paint();
      ink.setShader(shader);
      ink.setAlphaf(pass.opacity);
      ink.setAntiAlias(true);
      if (!pass.outer) {
        if (!live()) return false;
        // The earlier cut paints its own transparent Object, without the
        // outer receiving node's compositor.
        canvas.drawRect(output, ink);
        return true;
      }
      composite = new CK.Paint();
      composite.setAlphaf(pass.rootOpacity);
      if (api.setColorBlend(composite, pass.rootBlend, true) === false) return false;
      const crop = deviceRegion(canvas, true, ...pass.bounds);
      if (!crop || !live()) return false;
      stage = makeStage(active.surface, crop.width, crop.height);
      if (!stage) return false;
      const scratch = stage.getCanvas();
      scratch.clear(CK.TRANSPARENT);
      scratch.concat(product(origin(-crop.x, -crop.y), crop.matrix));
      if (pass.backdropSigma > 0) {
        const actualLower = lower?.getImage();
        if (!actualLower) return false;
        const sx = pass.backdropSigma * Math.hypot(crop.matrix[0], crop.matrix[3]);
        const sy = pass.backdropSigma * Math.hypot(crop.matrix[1], crop.matrix[4]);
        if (![sx, sy].every((axis) => Number.isFinite(axis) && axis > 0)) return false;
        blur = CK.ImageFilter.MakeBlur(sx, sy, CK.TileMode.Decal, null);
        if (!blur) return false;
        blurPaint = new CK.Paint();
        blurPaint.setImageFilter(blur);
        scratch.save();
        try {
          if (!clipTarget({surface: stage, canvas: scratch}, clipBackdrop) || !live()) return false;
          if (!inDeviceSpace(scratch, () => scratch.drawImage(actualLower, -crop.x, -crop.y, blurPaint))) return false;
        } finally { scratch.restore(); }
      }
      if (!live()) return false;
      scratch.drawRect(output, ink);
      image = stage.makeImageSnapshot();
      if (!image || !live()) return false;
      // The active ancestor clip applies here, once. Its scissor did not
      // constrain Object, and the backdrop-only silhouette is gone.
      return inDeviceSpace(canvas, () => canvas.drawImage(image, crop.x, crop.y, composite));
    } catch (_error) {
      return false;
    } finally {
      for (const owned of [image, blurPaint, blur, composite, ink, shader, stage]) release(owned);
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
    const target = activeCapture(api.target());
    if (!target || hasLegacy(target.canvas)) return;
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
    const {canvas} = api.target();
    if (!legacy.has(canvas)) legacy.set(canvas, []);
    legacy.get(canvas).push(canvas.getSaveCount());
  }
  function beforeRestore() {
    const {canvas} = api.target();
    const depths = legacy.get(canvas);
    if (depths?.length && depths.at(-1) === canvas.getSaveCount()) depths.pop();
  }
  const resetLegacy = () => legacy.delete(api.target().canvas);
  return { begin, finish, drawShader, drawPenEffect, lowerScene, withScratchTarget,
    filter, legacyLayer, beforeRestore, resetLegacy };
}

export function texturePipelineFactory() { return createTexturePipeline; }
