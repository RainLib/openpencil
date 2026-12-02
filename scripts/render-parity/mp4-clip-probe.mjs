// Run only the vendored CanvasKit raster primitives against the same
// literal f32 matrix and colours as the native diagnostic.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const output = process.env.OP_MP4_ATTRIBUTION_DIR;
assert.ok(output, 'OP_MP4_ATTRIBUTION_DIR is required');
const root = new URL('../../', import.meta.url);
const assets = new URL('crates/op-host-web/assets/canvaskit/', root);
const require = createRequire(import.meta.url);
const CK = await require(fileURLToPath(new URL('canvaskit.js', assets)))({
  wasmBinary: await readFile(new URL('canvaskit.wasm', assets)),
});
const p = JSON.parse(await readFile(new URL('crates/op-render-export/tests/fixtures/mp4-clip-probe.json', root)));
const [width, height] = p.size;
const info = { width, height, colorType: CK.ColorType.RGBA_8888,
  alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB };
const rgb = ([r, g, b]) => CK.Color(r, g, b, 1);
const makeRaster = () => {
  const memory = CK.Malloc(Uint8Array, width * height * 4);
  const surface = CK.MakeRasterDirectSurface(info, memory, width * 4);
  assert.ok(surface && !surface.reportBackendTypeIsGPU());
  return { surface, memory, canvas: surface.getCanvas() };
};
const offscreen = makeRaster();
const board = makeRaster();
const fill = new CK.Paint();
const composite = new CK.Paint();
try {
  offscreen.canvas.clear(CK.TRANSPARENT);
  offscreen.canvas.concat(Float32Array.from(p.matrix));
  const clip = CK.RRectXY(CK.LTRBRect(...p.clipLtrb), p.radius, p.radius);
  fill.setAntiAlias(true);
  fill.setColor(rgb(p.layerRgb));
  offscreen.canvas.drawRRect(clip, fill);
  offscreen.canvas.clipRRect(clip, CK.ClipOp.Intersect, true);
  fill.setColor(rgb(p.subjectRgb));
  offscreen.canvas.drawRect(CK.LTRBRect(...p.subjectLtrb), fill);
  offscreen.surface.flush();
  await writeFile(join(output, 'web-clip-probe.rgba'), offscreen.memory.toTypedArray());
  board.canvas.clear(rgb(p.boardRgb));
  composite.setAlphaf(p.opacity);
  const image = offscreen.surface.makeImageSnapshot();
  try {
    board.canvas.drawImage(image, 0, 0, composite);
  } finally {
    image.delete();
  }
  board.surface.flush();
  await writeFile(join(output, 'web-composite-probe.rgba'), board.memory.toTypedArray());
} finally {
  fill.delete();
  composite.delete();
  for (const raster of [offscreen, board]) {
    raster.surface.delete();
    CK.Free(raster.memory);
  }
}
