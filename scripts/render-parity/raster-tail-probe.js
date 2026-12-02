// Observe the first synchronous CanvasKit export paint, which precedes the
// encoder loop. Proof requires its final bytes to match the real frame zero.
// No hooks, setters or readbacks are added to the shipped app.
export async function arm() {
  if (globalThis.fxRasterTail) throw new Error('Already armed');
  const CK = await window.CanvasKitInit();
  const events = [];
  const chunks = [];
  const layers = new WeakMap();
  const root = {id: 0, origin: [0, 0]};
  let lastLayer = 0;
  let final = null;
  const frameSize = [384, 240];
  const {RGBA_8888: format} = CK.ColorType;
  const {Premul: alpha} = CK.AlphaType;
  const info = (width, height) => ({width, height, colorType: format, alphaType: alpha, colorSpace: CK.ColorSpace.SRGB});
  function read(input, width, height) {
    const bytes = input.readPixels(0, 0, info(width, height));
    if (!bytes || bytes.length !== width * height * 4) throw new Error('Invalid premultiplied texture raster');
    return new Uint8Array(bytes);
  }
  function layout(target) { return target.traceLayer ?? layers.get(target.surface) ?? root; }
  const probe = {
    active: false,
    enter(raster) {
      if (final || this.active) return false;
      if (raster.width() !== frameSize[0] || raster.height() !== frameSize[1] ||
          raster.reportBackendTypeIsGPU()) throw new Error('Expected frame-zero CPU raster');
      return (this.active = true);
    },
    leave(raster) {
      this.active = false;
      final = read(raster.getCanvas(), ...frameSize);
    },
    begin(target, parentCtm, backdrop) {
      const parent = layout(target.parent);
      const origin = [parent.origin[0] + target.x, parent.origin[1] + target.y];
      target.traceLayer = {id: ++lastLayer, origin};
      layers.set(target.surface, target.traceLayer);
      events.push({stage: 'begin', layer: lastLayer, parent: parent.id, origin,
        offset: [target.x, target.y], backdrop, parentCtm, size: [target.surface.width(), target.surface.height()],
        ctm: target.canvas.getTotalMatrix()});
    },
    record(stage, target, details = null, image = null, origin = layout(target).origin) {
      const f = image ?? target.surface;
      const size = [f.width(), f.height()];
      const file = `${String(events.length).padStart(3, '0')}-${stage}.rgba`;
      const bytes = read(image ?? target.canvas, ...size);
      chunks.push([file, bytes]);
      events.push({stage, layer: layout(target).id, origin, size, file, details});
    },
    unclipped(target, bounds, paint) {
      const surface = target.surface.makeSurface(info(target.surface.width(), target.surface.height()));
      if (!surface) throw new Error('Scratch shader surface');
      try {
        const canvas = surface.getCanvas();
        canvas.clear(CK.TRANSPARENT);
        canvas.concat(target.canvas.getTotalMatrix());
        canvas.drawRect(bounds, paint);
        this.record('shader-unclipped', {surface, canvas, traceLayer: target.traceLayer});
      } finally {
        surface.delete();
      }
    },
    async finish() {
      try {
        if (events.length === 0 || !final) throw new Error('No raster stages captured');
        await fx.save('web-stages/frame0.rgba', final);
        for (const [name, bytes] of chunks) await fx.save('web-stages/' + name, bytes);
        await fx.save('web-stages/trace.json', JSON.stringify(events, null, 2) + '\n');
        return {events: events.length, layers: lastLayer, gpu: false};
      } finally {
        delete globalThis.fxRasterTail;
      }
    },
  };
  globalThis.fxRasterTail = probe;
  return true;
}
