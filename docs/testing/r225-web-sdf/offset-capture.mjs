import { capturePenContent, createPenSdfMaterializer } from './op_ck_pen_sdf.js';

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

export function proveOffsetCapture(CK, active, descriptors, dpr, isContextLost) {
  const width = 80 * dpr, height = 60 * dpr;
  const zoom = 4, [x0, y0] = [92, 144];
  const [left, top] = [-11, -7];
  const scale = dpr / zoom;
  // Exact FragmentDomain witness in binding.rs. It does not inherit an
  // absolute scene/camera transform from the canvas being composited.
  const input = { width, height, isContextLost,
    paintToCapture: [scale, scale, -x0 * scale - left * dpr, -y0 * scale - top * dpr] };
  const sx = (x) => x0 + x * zoom;
  const sy = (y) => y0 + y * zoom;
  const box = (x, y, r, b) => [sx(x), sy(y), sx(r), sy(b)];
  const activeCanvas = active.getCanvas();
  const session = createPenSdfMaterializer(CK, descriptors);
  const owned = [];
  const retain = (item) => {
    assert(item, 'expected a real CanvasKit resource');
    owned.push(item);
    return item;
  };
  activeCanvas.save();
  activeCanvas.clipRect([0, 0, 2, 3], CK.ClipOp.Intersect, false);
  activeCanvas.translate(301, -179);
  activeCanvas.rotate(33, 0, 0);
  try {
    const paint = retain(new CK.Paint());
    const content = retain(capturePenContent(CK, active, input, (canvas, target) => {
      assert(target.reportBackendTypeIsGPU(), 'detached content did not inherit the GPU');
      for (const [rect, alpha] of [
        [box(6, 8, 30, 37), 1], [box(41, 5, 58, 19), 0.75],
        [box(41, 30, 58, 43), 0.25], [box(-9, 19, -2, 37), 0.85],
      ]) {
        paint.setColor(CK.Color4f(0.1, 0.3, 0.8, alpha));
        canvas.drawRect(rect, paint);
      }
    }));
    assert(content.width() === width && content.height() === height, 'full local capture size');
    const field = retain(session.materialize(active, { width, height, isContextLost,
      coverage: { image: content, distanceUniforms: [1 / dpr, Math.hypot(80, 60)] } }));
    const tileToLocal = [1 / dpr, 0, left, 0, 1 / dpr, top, 0, 0, 1];
    const sampler = (image, mode) => retain(image.makeShaderOptions(mode, mode,
      CK.FilterMode.Linear, CK.MipmapMode.None, tileToLocal));
    const shader = retain(CK.RuntimeEffect.Make(`
        uniform shader field;
        uniform shader content;
        half4 main(float2 point) {
          float2 local = (point - float2(92.0, 144.0)) * 0.25;
          half4 f = field.eval(local);
          return half4(f.r > 0.0 ? 1.0 : 0.0, content.eval(local).a, f.a, 1.0);
        }`));
    const compiled = retain(shader.makeShaderWithChildren(new Float32Array(), [
      sampler(field, CK.TileMode.Clamp), sampler(content, CK.TileMode.Decal),
    ]));
    const output = retain(capturePenContent(CK, active, input, (canvas) => {
      paint.setColor(CK.WHITE);
      paint.setBlendMode(CK.BlendMode.Src);
      paint.setShader(compiled);
      canvas.drawRect(box(left, top, 69, 53), paint);
    }));
    // Readback is restricted to the hardware witness.
    const bytes = output.readPixels(0, 0, { width, height, colorType: CK.ColorType.RGBA_8888,
      alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB });
    assert(bytes?.length === width * height * 4, 'real rendered destination');
    const cases = [
      [12, 22, [255, 255, 255, 255]], [49, 12, [255, 191, 255, 255]],
      [49, 36, [0, 64, 255, 255]], [-5, 27, [255, 217, 255, 255]],
      [37, 27, [0, 0, 255, 255]],
    ];
    const samples = cases.map(([x, y, expected]) => {
      const offset = ((y - top) * dpr * width + (x - left) * dpr) * 4;
      const rgba = [...bytes.subarray(offset, offset + 4)];
      assert(rgba.every((value, i) => Math.abs(value - expected[i]) <= 1),
        `visual-relative output (${x},${y}) ${rgba} != ${expected}`);
      return { xy: [x, y], rgba };
    });
    assert(capturePenContent(CK, active, { ...input, width: 2049 }, () => {}) === null,
      'invalid local capture extent is rejected before painting');
    return { size: [width, height], samples };
  } finally {
    activeCanvas.restore();
    session.dispose();
    for (const item of owned.reverse()) item.delete();
  }
}
