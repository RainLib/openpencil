// R224's Rust descriptors own the SkSL. This helper only materializes tiles
// on the active CanvasKit context, with no document or fragment coordinates.

const MAX_EDGE = 1024;
const PASS_LAYOUT = {
  analytic: [8, []],
  seed: [2, ['coverage']],
  jump: [1, ['seeds']],
  distance: [2, ['seeds', 'coverage']],
  gaussian: [2, ['distanceLayer']],
  scharr: [0, ['distanceLayer']],
};

function release(resource) {
  // A context failure must not prevent the remaining owned objects releasing.
  try { resource?.delete(); } catch (_error) {}
}

function uniformData(values, count) {
  if (values?.length !== count) return null;
  const data = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    if (!Number.isFinite(values[i])) return null;
    data[i] = values[i];
    if (!Number.isFinite(data[i])) return null;
  }
  return data;
}

function matchesImageInfo(CK, actual, expected) {
  const actualSpace = actual.colorSpace;
  try {
    const matchedSpace = actualSpace === expected.colorSpace
      || (actualSpace && expected.colorSpace && CK.ColorSpace.Equals(actualSpace, expected.colorSpace));
    return matchedSpace && actual.width === expected.width && actual.height === expected.height
      && actual.colorType === expected.colorType && actual.alphaType === expected.alphaType;
  } finally {
    // CanvasKit 0.40 ImageInfo returns an owned color-space reference.
    if (actualSpace !== expected.colorSpace) release(actualSpace);
  }
}

function surfaceFor(active, CK, info, gpu) {
  let surface = active.makeSurface(info);
  if (!surface) return null;
  try {
    if (surface.reportBackendTypeIsGPU() !== gpu || !matchesImageInfo(CK, surface.imageInfo(), info)) return null;
    const result = surface;
    surface = null;
    return result;
  } finally {
    release(surface);
  }
}

/** Capture a full, node-local source before the consuming shader runs.
 * The four transform floats come from ContentCapture::painter_to_capture
 * as [sx, sy, tx, ty]. Retain the allocated colour-space tag. The replay
 * paints only the subtree/geometry into this canvas, without inheriting
 * the active canvas matrix, viewport clip, backdrop or root opacity.
 * Success transfers an owned compatible RGBA8888 image to the caller.
 */
export function capturePenContent(CK, active, request, replay) {
  const { width, height, paintToCapture, isContextLost } = request;
  if (![width, height].every((side) => Number.isSafeInteger(side) && side > 0 && side <= 2048)
      || typeof replay !== 'function') return null;
  const map = uniformData(paintToCapture, 4);
  if (!map || map[0] <= 0 || map[1] <= 0) return null;
  let target = null;
  let image = null;
  let colorSpace = null;
  try {
    const gpu = active.reportBackendTypeIsGPU();
    if ((gpu && typeof isContextLost !== 'function') || isContextLost?.()) return null;
    colorSpace = active.imageInfo().colorSpace;
    const info = { width, height, colorSpace, colorType: CK.ColorType.RGBA_8888,
      alphaType: CK.AlphaType.Premul };
    target = surfaceFor(active, CK, info, gpu);
    if (!target) return null;
    const [sx, sy, tx, ty] = map;
    const canvas = target.getCanvas();
    canvas.clear(CK.TRANSPARENT);
    canvas.concat([sx, 0, tx, 0, sy, ty, 0, 0, 1]);
    if (replay(canvas, target) === false || isContextLost?.()) return null;
    image = target.makeImageSnapshot();
    if (!image || !matchesImageInfo(CK, {
      ...image.getImageInfo(), colorSpace: image.getColorSpace(),
    }, info) || isContextLost?.()) return null;
    const result = image;
    image = null;
    return result;
  } catch (_error) {
    return null;
  } finally {
    release(image);
    release(target);
    release(colorSpace);
  }
}

function normalizeCoverage(CK, surface, image, sourceWidth, sourceHeight, width, height, live) {
  let paint = null;
  try {
    if (!live()) return null;
    paint = new CK.Paint();
    paint.setAlphaf(1);
    paint.setBlendMode(CK.BlendMode.Src);
    // Implicit RuntimeEffect mip sampling shifted the R224 witness on GL.
    // Resolve minification once via Skia's normal image draw so the two
    // coverage-sampling stages read the same texel-aligned alpha.
    surface.getCanvas().drawImageRectOptions(image, [0, 0, sourceWidth, sourceHeight],
      [0, 0, width, height], CK.FilterMode.Linear, CK.MipmapMode.Linear, paint);
    return live() ? surface.makeImageSnapshot() : null;
  } finally {
    release(paint);
  }
}

/**
 * Create a session-local cache. Each R224 kernel descriptor supplies
 * { source, uniformFloats, children }. Snapshot these descriptors once.
 *
 * materialize(activeSurface, { width, height, analytic, isContextLost })
 * materialize(activeSurface, { width, height, coverage, isContextLost })
 *
 * analytic is the eight prepared f32s from AnalyticField::uniforms.
 * coverage is { image, distanceUniforms, mipmapped? }. The image is
 * borrowed, covers the whole requested local crop and belongs to the
 * active backend. distanceUniforms is FieldTile::distance_uniforms.
 * With mipmapped=true, a minified input gets one on-context resample.
 *
 * Supply the active GL context's isContextLost predicate on the GPU path.
 * A matching raster active surface is also supported for raster output.
 * Success transfers an owned RGBA_F16 snapshot to the caller. Failure
 * returns null and never paints the active target or consumes its input.
 * dispose() closes the session and releases compiled effects, not images
 * already returned. Create a new session after context restoration.
 */
export function createPenSdfMaterializer(CK, descriptors) {
  const specs = new Map();
  for (const [name, [uniformFloats, children]] of Object.entries(PASS_LAYOUT)) {
    const desc = descriptors?.[name];
    if (typeof desc?.source === 'string' && desc.source.length > 0
        && desc.uniformFloats === uniformFloats && Array.isArray(desc.children)
        && desc.children.length === children.length
        && children.every((child, i) => child === desc.children[i])) {
      specs.set(name, desc.source);
    }
  }

  const compiled = new Map();
  let disposed = false;

  function program(name) {
    if (compiled.has(name)) return compiled.get(name);
    let effect = null;
    try {
      const source = specs.get(name);
      if (source) effect = CK.RuntimeEffect.Make(source, () => {});
      if (effect?.getUniformFloatCount() !== PASS_LAYOUT[name][0]) {
        release(effect);
        effect = null;
      }
    } catch (_error) {
      release(effect);
      effect = null;
    }
    // There are at most six entries. Bad immutable source stays bad until
    // the bridge constructs a new materializer.
    compiled.set(name, effect);
    return effect;
  }

  function pass(target, name, uniforms, inputs, live) {
    if (!live()) return null;
    const effect = program(name);
    if (!effect) return null;
    const children = [];
    let shader = null;
    let paint = null;
    try {
      for (const { image, filter, mip, matrix } of inputs) {
        const child = image.makeShaderOptions(CK.TileMode.Clamp, CK.TileMode.Clamp, filter, mip, matrix);
        if (!child) return null;
        children.push(child);
      }
      shader = children.length
        ? effect.makeShaderWithChildren(uniforms, children)
        : effect.makeShader(uniforms);
      if (!shader || !live()) return null;
      paint = new CK.Paint();
      paint.setAlphaf(1);
      paint.setBlendMode(CK.BlendMode.Src);
      paint.setShader(shader);
      // A compatible offscreen starts at identity with a full clip. No
      // transform, extra half texel, or pixel transfer is required here.
      target.getCanvas().drawPaint(paint);
      return live() ? target.makeImageSnapshot() : null;
    } finally {
      release(paint);
      release(shader);
      for (const child of children) release(child);
    }
  }

  function materialize(activeSurface, request) {
    const surfaces = [];
    let colorSpace = null;
    let current = null;
    let normalized = null;
    try {
      const { width, height, analytic, coverage, isContextLost } = request;
      if (disposed || !activeSurface || !CK.ColorType.RGBA_F16
          || !Number.isSafeInteger(width) || width < 1 || width > MAX_EDGE
          || !Number.isSafeInteger(height) || height < 1 || height > MAX_EDGE
          || (analytic == null) === (coverage == null)) return null;
      const gpu = activeSurface.reportBackendTypeIsGPU();
      if (gpu && typeof isContextLost !== 'function') return null;
      const live = () => !(isContextLost?.() ?? false) && !disposed;
      if (!live()) return null;
      const data = analytic == null
        ? uniformData(coverage.distanceUniforms, 2)
        : uniformData(analytic, 8);
      if (!data || (coverage && !(data[0] > 0 && data[1] > 0 && data[1] <= 65504))) return null;

      let mask = null;
      let sourceWidth = 0;
      let sourceHeight = 0;
      if (coverage) {
        const image = coverage.image;
        sourceWidth = image.width();
        sourceHeight = image.height();
        if (!Number.isSafeInteger(sourceWidth) || sourceWidth <= 0
            || !Number.isSafeInteger(sourceHeight) || sourceHeight <= 0) return null;
        mask = {
          image,
          filter: CK.FilterMode.Linear,
          mip: CK.MipmapMode.None,
          matrix: CK.Matrix.scaled(width / sourceWidth, height / sourceHeight),
        };
      }

      const needed = coverage ? ['seed', 'jump', 'distance', 'gaussian', 'scharr'] : ['analytic'];
      if (!needed.every((name) => program(name))) return null;
      colorSpace = activeSurface.imageInfo().colorSpace;
      const info = {
        width, height, colorSpace,
        colorType: CK.ColorType.RGBA_F16,
        alphaType: CK.AlphaType.Premul,
      };
      for (let i = 0; i < (coverage ? 2 : 1); i++) {
        if (!live()) return null;
        const surface = surfaceFor(activeSurface, CK, info, gpu);
        if (!surface) return null;
        surfaces.push(surface);
      }
      if (coverage?.mipmapped && (sourceWidth > width || sourceHeight > height)) {
        if (!live()) return null;
        const tile = surfaceFor(activeSurface, CK, info, gpu);
        if (!tile) return null;
        try {
          normalized = normalizeCoverage(CK, tile, mask.image, sourceWidth, sourceHeight, width, height, live);
          if (!normalized) return null;
          mask = { ...mask, image: normalized, matrix: undefined };
        } finally { release(tile); }
      }

      let next = 0;
      function step(name, uniforms, tail = []) {
        const inputs = current
          ? [{ image: current, filter: CK.FilterMode.Nearest, mip: CK.MipmapMode.None }, ...tail]
          : tail;
        const image = pass(surfaces[next], name, uniforms, inputs, live);
        if (!image) return false;
        release(current);
        current = image;
        next ^= 1;
        return true;
      }

      if (coverage) {
        if (!step('seed', new Float32Array([width, height]), [mask])) return null;
        for (let jump = 1 << (31 - Math.clz32(Math.max(width, height))); jump; jump >>= 1) {
          if (!step('jump', new Float32Array([jump]))) return null;
        }
        if (!step('distance', data, [mask])) return null;
        release(normalized);
        normalized = null;
        if (!step('gaussian', new Float32Array([1, 0]))
            || !step('gaussian', new Float32Array([0, 1]))
            || !step('scharr', new Float32Array(0))) return null;
      } else if (!step('analytic', data)) {
        return null;
      }
      if (!live() || !matchesImageInfo(CK, {
        ...current.getImageInfo(), colorSpace: current.getColorSpace(),
      }, info)) return null;
      const result = current;
      current = null;
      return result;
    } catch (_error) {
      return null;
    } finally {
      release(current);
      release(normalized);
      for (const surface of surfaces) release(surface);
      release(colorSpace);
    }
  }

  function dispose() {
    if (disposed) return;
    disposed = true;
    for (const effect of compiled.values()) release(effect);
    compiled.clear();
    specs.clear();
  }

  return { materialize, dispose };
}

// The Pen packets extend the ordinary positional texture ABI.
// CanvasKit cannot reflect child names, so check the translated declarations
// before constructing any positional child shader. Numeric uniforms are
// checked again against the reflected effect by the shared shader binder.
function shaderUniforms(pass) {
  if (!Array.isArray(pass.slots) || !Array.isArray(pass.textureExtents)
      || !(pass.inputs instanceof Uint32Array) || pass.inputs.length !== pass.slots.length * 3
      || pass.textureExtents.length !== pass.slots.length) return null;
  const emitted = pass.sksl.replace(/\/\*[\s\S]*?\*\/|\/\/[^\r\n]*/g, ' ');
  const declared = Array.from(emitted.matchAll(/\buniform\s+shader\s+([A-Za-z_]\w*)\s*;/g), (m) => m[1]);
  if (declared.length !== pass.slots.length || !declared.every((slot, i) => slot === pass.slots[i])) return null;
  for (const [i, slot] of pass.slots.entries()) {
    const extent = pass.textureExtents[i];
    if (pass.inputs[3 * i] > 3 || (extent != null && extent !== `${slot}_texelExtent`)) return null;
  }
  if (!Array.isArray(pass.names) || !(pass.values instanceof Float32Array)
      || !(pass.arities instanceof Uint32Array) || pass.arities.length !== pass.names.length
      || !pass.values.every(Number.isFinite)) return null;
  const uniforms = new Map();
  let cursor = 0;
  for (const [i, name] of pass.names.entries()) {
    const count = pass.arities[i];
    if (typeof name !== 'string' || uniforms.has(name) || !count || cursor + count > pass.values.length) return null;
    uniforms.set(name, pass.values.subarray(cursor, cursor + count));
    cursor += count;
  }
  return cursor === pass.values.length ? uniforms : null;
}

const inside = (n, limit) => Number.isFinite(n) && n >= 0 && n <= limit;
const blendCode = (n) => Number.isInteger(n) && inside(n, 17);
const tileSize = (v, max) => v instanceof Uint32Array && v.length === 2 && v.every(n => n > 0 && n <= max);
const near = (a, b) => Math.abs(a - b) <= 1e-5 * Math.max(1, Math.abs(b));
const positiveMap = (v) => uniformData(v, 4) && v[0] > 0 && v[1] > 0;
const asMatrix = ([sx, sy, tx, ty]) => [sx, 0, tx, 0, sy, ty, 0, 0, 1];
function validDraw(pass) {
  return pass && typeof pass.sksl === 'string' && Number.isFinite(pass.zoom) && pass.zoom > 0
    && Number.isFinite(pass.opacity) && uniformData(pass.bounds, 4) && pass.bounds[2] > 0 && pass.bounds[3] > 0;
}

function fillPacket(pass) {
  if (!validDraw(pass) || !blendCode(pass.blend) || !tileSize(pass.tile, MAX_EDGE)
      || !positiveMap(pass.fieldToFragment) || !positiveMap(pass.paintToCapture)) return false;
  const {bounds, fieldToFragment: map, paintToCapture: coverageMap} = pass;
  const uniforms = shaderUniforms(pass);
  const size = uniforms?.get('size');
  if (size?.length !== 2 || !size.every((length, axis) => length > 0
      && near(length * pass.zoom, bounds[axis + 2]) && near(map[axis] * pass.tile[axis], length))
      || !size.every((length, axis) => near(coverageMap[axis] * length, pass.tile[axis]))) return false;
  let generated = false;
  for (const [i, slot] of pass.slots.entries()) {
    const kind = pass.inputs[3 * i];
    const extent = pass.textureExtents[i];
    if (kind === 3) {
      generated = true;
      // A fill's full logical and visual rects coincide. R240 supplies the
      // realized field dimensions, never those of a clipped color target.
      if (extent != null) {
        const named = uniforms.get(extent);
        if (named?.length !== 2 || !named.every((size, axis) => size === pass.tile[axis])) return false;
      }
    }
  }
  return generated;
}

function effectPacket(pass, replay, clip) {
  if (!validDraw(pass) || !inside(pass.opacity, 1) || typeof pass.receiver !== 'string' || !pass.receiver
      || !Number.isSafeInteger(pass.cutIndex) || pass.cutIndex < 0 || typeof pass.outer !== 'boolean'
      || !inside(pass.rootOpacity, 1) || !blendCode(pass.rootBlend)
      || !Number.isFinite(pass.backdropSigma) || pass.backdropSigma < 0
      || (!pass.outer && (pass.backdropSigma !== 0 || pass.rootOpacity !== 1 || pass.rootBlend !== 0))
      || (pass.backdropSigma > 0) !== (typeof clip === 'function')
      || !uniformData(pass.logicalOrigin, 2) || !tileSize(pass.captureTile, 2048)
      || !positiveMap(pass.paintToCapture) || !positiveMap(pass.objectToFragment)) return null;
  const uniforms = shaderUniforms(pass);
  const size = uniforms?.get('size');
  if (size?.length !== 2 || !size.every(n => n > 0)) return null;
  let needsSource = false, needsField = false, needsLower = pass.backdropSigma > 0;
  for (const [i, extent] of pass.textureExtents.entries()) {
    const kind = pass.inputs[3 * i];
    needsSource ||= kind === 0 || kind === 3;
    needsField ||= kind === 3;
    needsLower ||= kind === 1;
    if (extent != null && (kind === 0 || kind === 3)) {
      // Rust supplies the virtual logical extent, which need not equal the
      // storage extent (or even round to a nonzero value on a thin axis).
      const named = uniforms.get(extent);
      if (named?.length !== 2 || !named.every(n => Number.isInteger(n) && inside(n, 1 << 24))) return null;
    }
  }
  if (needsSource !== (typeof replay === 'function')) return null;
  if (needsField && (!tileSize(pass.tile, MAX_EDGE) || !positiveMap(pass.fieldToFragment)
      || !uniformData(pass.distanceUniforms, 2))) return null;
  return { size, needsSource, needsField, needsLower };
}

const sameNumbers = (a, b) => a.length === b.length && a.every((n, i) => n === b[i]);
const sameDomain = (child, parent) => child.zoom === parent.zoom
  && sameNumbers(child.bounds, parent.bounds) && sameNumbers(child.logicalOrigin, parent.logicalOrigin)
  && sameNumbers(child.captureTile, parent.captureTile) && sameNumbers(child.paintToCapture, parent.paintToCapture)
  && sameNumbers(child.objectToFragment, parent.objectToFragment);

// Mounted bridge integration. A token is valid only for the exact live
// surface/canvas on which it was minted. Replay briefly switches the same
// bridge so Rust's real vector/text Painter methods address the new target.
export function createPenSdfFillRenderer(CK, api, descriptors) {
  const targets = new WeakMap();
  const replays = [];
  let materializer = null;
  let context = null;
  let epoch = 0;
  let replaying = false;
  let disposed = false;

  function invalidate() {
    epoch++;
    materializer?.dispose();
    materializer = null;
    context = null;
    api.clearShaders();
  }

  function target(kind = 'fill') {
    if (disposed || replaying || !api.hasColorTarget()) return null;
    const gl = api.context();
    const active = api.target();
    if (!gl || gl.isContextLost()) {
      if (context) invalidate();
      return null;
    }
    if ((kind === 'fill' && !CK.ColorType.RGBA_F16) || !active.surface?.reportBackendTypeIsGPU()) return null;
    if (context && context !== gl) invalidate();
    context = gl;
    const token = {};
    targets.set(token, { ...active, gl, epoch, kind });
    return token;
  }

  const contextLive = (saved) => saved.epoch === epoch && saved.gl === context && !saved.gl.isContextLost();
  function isActive(saved) {
    const active = api.target();
    return contextLive(saved) && api.hasColorTarget()
      && active.surface === saved.surface && active.canvas === saved.canvas;
  }
  function withoutCapability(run) {
    replaying = true;
    try { return run(); }
    finally { replaying = false; }
  }
  function materialize(surface, request) {
    materializer ??= createPenSdfMaterializer(CK, descriptors);
    return materializer.materialize(surface, request);
  }
  function makeStage(surface, width, height) {
    const colorSpace = surface.imageInfo().colorSpace;
    try {
      return surfaceFor(surface, CK, {width, height, colorSpace,
        colorType: CK.ColorType.RGBA_8888, alphaType: CK.AlphaType.Premul}, true);
    } finally { release(colorSpace); }
  }

  function draw(token, pass, replay) {
    const saved = targets.get(token);
    if (saved?.kind !== 'fill' || disposed || replaying) return false;
    const live = () => isActive(saved);
    let coverage = null;
    let field = null;
    try {
      if (!live() || !fillPacket(pass)) return false;
      const [width, height] = pass.tile;
      const request = { width, height, isContextLost: () => !contextLive(saved) };
      if (pass.analytic != null) {
        request.analytic = pass.analytic;
      } else {
        if (typeof replay !== 'function') return false;
        coverage = capturePenContent(CK, saved.surface, {
          ...request, paintToCapture: pass.paintToCapture,
        }, (canvas, surface) => api.withScratchTarget({surface, canvas}, () => withoutCapability(replay)));
        if (!coverage || !live()) return false;
        request.coverage = { image: coverage, distanceUniforms: pass.distanceUniforms };
      }
      field = materialize(saved.surface, request);
      if (!field || !live()) return false;
      return api.draw(pass, { image: field, matrix: asMatrix(pass.fieldToFragment), live });
    } catch (_error) {
      return false;
    } finally {
      release(field);
      release(coverage);
      if (saved.epoch === epoch && saved.gl.isContextLost()) invalidate();
    }
  }

  function drawEffect(token, pass, replay, clip) {
    const saved = targets.get(token);
    if (saved?.kind !== 'effect' || disposed || replaying) return false;
    const live = () => isActive(saved);
    const isContextLost = () => !contextLive(saved);
    let lower = null, ownsLower = false, object = null, field = null;
    try {
      if (!live()) return false;
      const checked = effectPacket(pass, replay, clip);
      if (!checked) return false;
      const frame = replays.at(-1);
      if (!pass.outer) {
        if (frame?.surface !== saved.surface || frame.canvas !== saved.canvas
            || frame.pass.receiver !== pass.receiver || frame.pass.cutIndex <= pass.cutIndex
            || !sameDomain(pass, frame.pass)) return false;
        lower = frame.lower;
      } else if (!frame) {
        lower = api.lowerScene(saved, pass);
        ownsLower = true;
      }
      // An unrelated descendant inside Object has no independent visible
      // lower scene. It cannot borrow the enclosing receiver's backdrop.
      if (checked.needsLower && !lower?.getImage()) return false;
      if (checked.needsSource) {
        const [width, height] = pass.captureTile;
        object = capturePenContent(CK, saved.surface, {
          width, height, paintToCapture: pass.paintToCapture, isContextLost,
        }, (canvas, surface) => {
          replays.push({canvas, surface, pass, lower});
          try {
            return api.withScratchTarget({canvas, surface}, () => replay() === true);
          } finally { replays.pop(); }
        });
        if (!object || !live()) return false;
      }
      if (checked.needsField) {
        const [width, height] = pass.tile;
        field = materialize(saved.surface, {width, height, isContextLost,
          coverage: {image: object, distanceUniforms: pass.distanceUniforms, mipmapped: true},
        });
        if (!field || !live()) return false;
      }
      return api.drawEffect(pass, {
        size: checked.size, lower, live,
        object: object && {image: object, matrix: asMatrix(pass.objectToFragment)},
        field: field && {image: field, matrix: asMatrix(pass.fieldToFragment)},
        clipBackdrop: clip && (() => withoutCapability(clip)),
        clipTarget: api.withScratchTarget,
        makeStage,
      });
    } catch (_error) {
      return false;
    } finally {
      release(field);
      release(object);
      if (ownsLower) lower?.dispose();
      if (saved.epoch === epoch && saved.gl.isContextLost()) invalidate();
    }
  }

  function dispose() {
    disposed = true;
    invalidate();
  }

  return { target, draw, drawEffect, invalidate, dispose };
}

export function penSdfFillFactory() { return createPenSdfFillRenderer; }
