import { createPenSdfMaterializer } from './op_ck_pen_sdf.js';
import { proveOffsetCapture } from './offset-capture.mjs';

function check(condition, message) {
  if (!condition) throw new Error(message);
}

const loadText = async (path) => {
  const response = await fetch(path);
  check(response.ok, `load ${path}`);
  return response.text();
};

function same(actual, expected, message) {
  check(JSON.stringify(actual) === JSON.stringify(expected), `${message} (${actual} != ${expected})`);
}

export async function verify(dpr) {
  const CK = await CanvasKitInit({ locateFile: (name) => '/canvaskit/' + name });
  const witness = JSON.parse(await loadText('/witness.json'));
  const prefix = await loadText('/sksl/coordinates');
  const descriptors = Object.fromEntries(await Promise.all([
    ['analytic', 8, []], ['seed', 2, ['coverage']], ['jump', 1, ['seeds']],
    ['distance', 2, ['seeds', 'coverage']], ['gaussian', 2, ['distanceLayer']],
    ['scharr', 0, ['distanceLayer']],
  ].map(async ([name, uniformFloats, children]) => [
    name, {
      source: (['seed', 'jump', 'distance'].includes(name) ? prefix : '') + await loadText(`/sksl/${name}`),
      uniformFloats, children,
    },
  ])));

  const element = document.getElementById('fixture');
  const active = CK.MakeWebGLCanvasSurface(element);
  const gl = element.getContext('webgl2') || element.getContext('webgl');
  check(gl && active?.reportBackendTypeIsGPU(), 'CanvasKit active surface must be WebGL GPU-backed');
  check(devicePixelRatio === dpr, `Chrome reports DPR ${devicePixelRatio}, requested ${dpr}`);
  check(globalThis.Float16Array, 'Chrome Float16Array required for verification');
  const device = gl.getExtension('WEBGL_debug_renderer_info');
  const evidence = {
    chrome: navigator.userAgent.match(/(?:Headless)?Chrome\/[\d.]+/)?.[0],
    dpr,
    gl: gl.getParameter(gl.VERSION),
    vendor: gl.getParameter(device?.UNMASKED_VENDOR_WEBGL ?? gl.VENDOR),
    renderer: gl.getParameter(device?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER),
    colorBufferFloat: !!gl.getExtension('EXT_color_buffer_float'),
    activeGpu: active.reportBackendTypeIsGPU(),
  };
  const isContextLost = () => gl.isContextLost();
  const [width, height] = witness.size.map((n) => n * dpr);
  const f16 = CK.ColorType.RGBA_F16;
  const premul = CK.AlphaType.Premul;
  const { colorSpace } = active.imageInfo();
  const stats = {
    attempts: 0, gpuF16Surfaces: 0, releasedSurfaces: 0,
    snapshots: 0, releasedSnapshots: 0, compiles: 0, releasedEffects: 0,
  };
  // Inspect owned scratch surfaces, without substituting a renderer or image.
  function wrappedActive(inject = () => undefined, afterSnapshot = () => {}) {
    return {
      reportBackendTypeIsGPU: () => active.reportBackendTypeIsGPU(),
      imageInfo: () => active.imageInfo(),
      makeSurface(info) {
        const override = inject(++stats.attempts, info);
        if (override !== undefined) return override;
        const surface = active.makeSurface(info);
        check(surface?.reportBackendTypeIsGPU(), 'field scratch surface not GPU-backed');
        const actual = surface.imageInfo();
        try {
          check(actual.colorType === f16, 'scratch was silently downgraded from RGBA_F16');
          stats.gpuF16Surfaces++;
        } finally { actual.colorSpace?.delete(); }
        const dispose = surface.delete.bind(surface);
        surface.delete = () => { dispose(); stats.releasedSurfaces++; };
        const snapshot = surface.makeImageSnapshot.bind(surface);
        surface.makeImageSnapshot = (...args) => {
          const image = snapshot(...args);
          if (image) {
            stats.snapshots++;
            const drop = image.delete.bind(image);
            image.delete = () => { drop(); stats.releasedSnapshots++; };
            afterSnapshot();
          }
          return image;
        };
        return surface;
      },
    };
  }

  const monitoredCK = Object.create(CK);
  monitoredCK.RuntimeEffect = {
    Make(...args) {
      stats.compiles++;
      const effect = CK.RuntimeEffect.Make(...args);
      if (effect) {
        const drop = effect.delete.bind(effect);
        effect.delete = () => { drop(); stats.releasedEffects++; };
      }
      return effect;
    },
  };
  const session = createPenSdfMaterializer(monitoredCK, descriptors);
  const target = wrappedActive();
  const requests = { width, height, isContextLost };
  const analytic = { ...requests, analytic: [18, 22.5, 12, 14.5, 1 / dpr, 1 / dpr, 0, 0] };
  const requestCoverage = (image, mipmapped = false) => ({
    ...requests, coverage: { image, mipmapped, distanceUniforms: [1 / dpr, Math.hypot(width, height) / dpr] },
  });

  function covered(shift = 0, hole = false, scale = dpr) {
    const [w, h] = witness.size.map((n) => n * scale);
    const surface = active.makeSurface({
      width: w, height: h, colorType: CK.ColorType.RGBA_8888, alphaType: premul, colorSpace,
    });
    check(surface?.reportBackendTypeIsGPU(), 'coverage capture must also be GPU-backed');
    const paint = new CK.Paint();
    const canvas = surface.getCanvas();
    canvas.clear(CK.TRANSPARENT);
    canvas.scale(scale, scale);
    paint.setAntiAlias(true);
    if (hole) canvas.clipRect(witness.hole, CK.ClipOp.Difference, true);
    const [left, ...rect] = witness.rect;
    const primary = [[left + shift, ...rect], 1];
    for (const [bounds, a] of hole ? [primary] : [primary, witness.secondary, witness.belowThreshold]) {
      paint.setColor(CK.Color4f(0.6, 0.2, 0.8, a));
      canvas.drawRect(bounds, paint);
    }
    const image = surface.makeImageSnapshot();
    paint.delete();
    surface.delete();
    return image;
  }

  // Readback belongs only to this proof. The product helper never calls it.
  function readField(image) {
    check(image, 'materializer did not return a field');
    const info = image.getImageInfo();
    try {
      check(info.colorType === f16 && info.alphaType === premul, 'expected signed premul F16 snapshot');
      same([info.width, info.height], [width, height], 'field dimensions');
    } finally { info.colorSpace?.delete(); }
    const buffer = image.readPixels(0, 0, { width, height, colorType: f16, alphaType: premul, colorSpace });
    check(buffer?.byteLength === 8 * width * height, 'could not read raw signed F16 from CanvasKit GL');
    const pixels = new Float16Array(buffer.buffer, buffer.byteOffset, buffer.byteLength / 2);
    for (let i = 0; i < pixels.length; i++) {
      check(i % 4 === 3 ? pixels[i] === 1 : Number.isFinite(pixels[i]), `non-data channel at ${i}`);
    }
    return ([x, y]) => [...pixels.subarray(4 * (y * width + x), 4 * (y * width + x + 1))];
  }

  function measure(sample, cases, tolerance, name) {
    const max = [0, 0, 0, 0];
    for (const [xy, expected] of cases) {
      const actual = sample(xy);
      for (let i = 0; i < 4; i++) max[i] = Math.max(max[i], Math.abs(actual[i] - expected[i]));
    }
    check(max.every((n, i) => n <= tolerance[i]), `${name} error ${max} > ${tolerance}`);
    return { points: cases.length, max, lastSample: sample(cases.at(-1)[0]) };
  }
  function consumeField(image) {
    const info = { width: 3, height: 1, colorType: f16, alphaType: premul, colorSpace };
    const tile = active.makeSurface(info);
    const effect = CK.RuntimeEffect.Make(`
      uniform shader field;
      uniform float dpr;
      half4 main(float2 p) {
        float x = p.x < 1.0 ? -2.0 : (p.x < 2.0 ? 6.0 : 30.0);
        return field.eval(float2(x, 22.5) * dpr);
      }
    `);
    const child = image.makeShaderOptions(CK.TileMode.Clamp, CK.TileMode.Clamp,
      CK.FilterMode.Linear, CK.MipmapMode.None);
    const shader = effect.makeShaderWithChildren(new Float32Array([dpr]), [child]);
    const paint = new CK.Paint();
    paint.setShader(shader);
    paint.setBlendMode(CK.BlendMode.Src);
    const canvas = tile.getCanvas();
    canvas.drawPaint(paint);
    const bytes = canvas.readPixels(0, 0, info);
    const pixels = new Float16Array(bytes.buffer, bytes.byteOffset, bytes.byteLength / 2);
    for (const resource of [paint, shader, child, effect, tile]) resource.delete();
    return Array.from({ length: 3 }, (_, i) => Array.from(pixels.subarray(4 * i, 4 * i + 4)));
  }
  const destination = active.getCanvas();
  const destinationPixel = () => Array.from(destination.readPixels(0, 0, {
    width: 1, height: 1, colorType: CK.ColorType.RGBA_8888, alphaType: premul, colorSpace,
  }));
  destination.clear(CK.Color4f(0.125, 0.25, 0.5, 1));
  const unchanged = destinationPixel();
  const own = [];
  const retain = (x) => { own.push(x); return x; };
  try {
    const fill = readField(retain(session.materialize(target, analytic)));
    same(stats.compiles, 1, 'analytic path does not compile the alpha passes');
    evidence.fill = measure(fill, witness[`fill${dpr}x`], [0, 0, 0, 0], 'analytic');
    const input = retain(covered());
    const effect = readField(retain(session.materialize(target, requestCoverage(input))));
    const alphaTol = [0.05, 0.01, 0.01, 0];
    evidence.alpha = measure(effect, witness[`alpha${dpr}x`],
      dpr === 1 ? alphaTol : [0.002, 0.002, 0.002, 0], 'alpha');
    const at = (sample, x, y) => sample([x * dpr, y * dpr]);
    evidence.signed = Object.fromEntries([['left', 5, 22], ['right', 30, 22], ['top', 18, 6], ['bottom', 18, 39]]
      .map(([key, x, y]) => [key, at(effect, x, y)]));
    const { left, right, top, bottom } = evidence.signed;
    check(left[0] < 0 && right[0] < 0 && left[1] > 0 && right[1] < 0
      && top[2] < 0 && bottom[2] > 0, 'signed alpha distance and both gradient axes');
    check(at(effect, 49, 12)[0] > 0 && at(effect, 49, 36)[0] < 0, 'alpha threshold');
    if (dpr === 1) {
      const shifted = retain(covered(0.25));
      const hole = retain(covered(0, true));
      evidence.fractional = measure(readField(retain(session.materialize(target, requestCoverage(shifted)))),
        witness.fractional1x, alphaTol, 'fractional edge');
      evidence.hole = measure(readField(retain(session.materialize(target, requestCoverage(hole)))),
        witness.hole1x, alphaTol, 'difference clip');
      const larger = retain(covered(0, false, 2));
      evidence.resampled = measure(readField(retain(session.materialize(target, requestCoverage(larger)))),
        witness.alpha1x, alphaTol, 'linear resampling from 2×');
      const mip = larger.makeCopyWithDefaultMipmaps();
      check(mip, 'make 2× coverage mipmaps');
      retain(mip);
      evidence.mipNormalized = measure(readField(retain(session.materialize(target, requestCoverage(mip, true)))),
        witness.alpha1x, alphaTol, 'normalize mipped 2× coverage before seeds');
      const start = { ...stats };
      const mipAllocationFailure = wrappedActive((n) => n === start.attempts + 3 ? null : undefined);
      same(session.materialize(mipAllocationFailure, requestCoverage(mip, true)), null, 'mip allocation failed');
      same([stats.attempts - start.attempts, stats.releasedSurfaces - start.releasedSurfaces], [3, 2],
        'mip allocation rollback releases both ping-pong surfaces');
    }
    same(stats.compiles, 6, 'all six effects compiled once despite multiple JFA steps');
    same(stats.gpuF16Surfaces, stats.releasedSurfaces, 'helper releases all scratch surfaces');

    const before = stats.attempts;
    same(session.materialize(target, { ...analytic, width: 1025 }), null, 'reject oversized tile');
    same(session.materialize(target, { ...analytic, isContextLost: undefined }), null, 'GL needs a live context guard');
    same(stats.attempts, before, 'validate before allocation');

    const start = { ...stats };
    const allocationFailure = wrappedActive((n) => n === start.attempts + 2 ? null : undefined);
    same(session.materialize(allocationFailure, requestCoverage(input)), null, 'second allocation returned null');
    same([stats.attempts - start.attempts, stats.releasedSurfaces - start.releasedSurfaces],
      [2, 1], 'release first allocation on second allocation failure');
    same(input.width(), width, 'input coverage image not consumed on failure');
    same(session.materialize(wrappedActive(() => { throw new Error('test allocation failure'); }), analytic),
      null, 'allocation throw is fail-closed');
    let wrongFormat;
    same(session.materialize(wrappedActive((_, info) => {
      wrongFormat = active.makeSurface({ ...info, colorType: CK.ColorType.RGBA_8888 });
      return wrongFormat;
    }), analytic), null, 'cannot silently quantize the F16 field to RGBA8');
    check(wrongFormat.isDeleted(), 'mismatched GPU surface was released');
    const rasterRoot = CK.MakeSurface(1, 1);
    try {
      same(session.materialize(wrappedActive((_, info) => rasterRoot.makeSurface(info)), analytic),
        null, 'never silently replace GL scratch with raster');
      measure(readField(retain(session.materialize(rasterRoot, { ...analytic, isContextLost: undefined }))),
        witness[`fill${dpr}x`], [0, 0, 0, 0], 'explicit raster target fallback');
    } finally { rasterRoot.delete(); }
    evidence.allocationRollback = 'partial allocation releases prior surfaces, throw, format and raster downgrade rejected';
    same(destinationPixel(), unchanged, 'active destination remains untouched');

    // An owned F16 image outlives its released scratch surfaces and programs.
    const kept = retain(session.materialize(target, analytic));
    session.dispose();
    session.dispose();
    same(stats.releasedEffects, 6, 'compiled effects released exactly once');
    same(session.materialize(target, analytic), null, 'disposed cache is closed');
    measure(readField(kept), witness[`fill${dpr}x`], [0, 0, 0, 0], 'returned image survives disposal');
    evidence.consumer = consumeField(kept);
    same(evidence.consumer, [
      [-6 + 0.5 / dpr, 1 / dpr, 0, 1], [0, 1 / dpr, 0, 1], [0, -1 / dpr, 0, 1],
    ], 'a real image child clamps outside and linearly crosses zero at both edges');

    evidence.offsetCapture = proveOffsetCapture(CK, active, descriptors, dpr, isContextLost);
    same(destinationPixel(), unchanged, 'detached capture does not touch its clipped parent');

    // Lose actual WebGL after the seed pass has returned its first snapshot.
    const extension = gl.getExtension('WEBGL_lose_context');
    check(extension, 'WEBGL_lose_context unavailable');
    const lost = new Promise((resolve) => element.addEventListener('webglcontextlost', resolve, { once: true }));
    const lostSession = createPenSdfMaterializer(CK, descriptors);
    try {
      const start = { ...stats };
      const losingTarget = wrappedActive(undefined, () => extension.loseContext());
      same(lostSession.materialize(losingTarget, requestCoverage(input)), null, 'discard in-flight result on loss');
      same([stats.releasedSurfaces - start.releasedSurfaces, stats.releasedSnapshots - start.releasedSnapshots],
        [2, 1], 'lost context releases both allocated scratch surfaces and the seed snapshot');
      await lost;
      check(isContextLost(), 'actual WebGL context must be lost');
      const attempt = stats.attempts;
      same(lostSession.materialize(target, analytic), null, 'lost context returns null');
      same(stats.attempts, attempt, 'lost context allocates nothing');
      evidence.contextLoss = 'actual loss after seed releases both surfaces and snapshot, next request allocates nothing';
    } finally { lostSession.dispose(); }
    evidence.stats = stats;
    return evidence;
  } finally {
    session.dispose();
    for (const item of own) item?.delete();
    colorSpace?.delete();
    active.delete();
  }
}
