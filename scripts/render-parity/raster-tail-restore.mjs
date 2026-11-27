// Microscope for the observed restore: same CPU RGBA inputs, actual clip,
// same CanvasKit public primitives as finish() in op_ck_texture_pipeline.js.
// Never used as encoder input or substituted for the full product export.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = process.env.OP_MP4_ATTRIBUTION_DIR;
assert.ok(root);
// Optional release variant only in this diagnostic. No product loader reads it.
const candidate = process.env.OP_R20_CANVASKIT_DIR;
const variant = process.env.OP_R20_WEB_VARIANT ?? '';
assert.match(variant, /^(?:[a-z0-9-]+)?$/);
assert.equal(Boolean(candidate), Boolean(variant));
const assets = candidate ? pathToFileURL(resolve(candidate) + sep)
  : new URL('../../crates/op-host-web/assets/canvaskit/', import.meta.url);
const require = createRequire(import.meta.url);
const loader = new URL('canvaskit.js', assets);
const wasmBinary = await readFile(new URL('canvaskit.wasm', assets));
const CK = await require(fileURLToPath(loader))({wasmBinary});
const info = (width, height) => ({width, height, colorType: CK.ColorType.RGBA_8888,
  alphaType: CK.AlphaType.Premul, colorSpace: CK.ColorSpace.SRGB});
const out = join(root, variant ? `restore-web-${variant}` : 'restore-web');
await mkdir(out, {recursive: true});
const sha = data => createHash('sha256').update(data).digest('hex');
await writeFile(join(out, 'artifact.json'), JSON.stringify({
  variant: variant || 'vendored', loader: fileURLToPath(loader), jsSha256: sha(await readFile(loader)),
  wasmSha256: sha(wasmBinary), bytes: wasmBinary.length, node: process.version, hostArch: process.arch,
  platform: process.platform, pixelFormat: 'sRGB RGBA8888 premultiplied',
}, null, 2) + '\n');
const cases = JSON.parse(await readFile(join(root, 'restore-inputs.json'), 'utf8'));
for (const c of cases) {
  const parent = await readFile(join(root, c.parentFile));
  const child = await readFile(join(root, c.childFile));
  const [w, h] = c.parentSize;
  const [sw, sh] = c.childSize;
  assert.equal(parent.length, w * h * 4);
  assert.equal(child.length, sw * sh * 4);
  for (const mode of ['aa', 'hard', 'none', 'coverage']) {
    if (c.modes && !c.modes.includes(mode)) continue;
    const memory = CK.Malloc(Uint8Array, parent.length);
    const destination = mode === 'coverage' ? new Uint8Array(parent.length) : Uint8Array.from(parent);
    memory.toTypedArray().set(destination);
    const surface = CK.MakeRasterDirectSurface(info(w, h), memory, w * 4);
    assert.ok(surface && !surface.reportBackendTypeIsGPU());
    const source = mode === 'coverage' ? new Uint8Array(child.length).fill(255) : Uint8Array.from(child);
    const image = CK.MakeImage(info(sw, sh), source, 4 * sw);
    const paint = new CK.Paint();
    try {
      assert.equal(Buffer.compare(memory.toTypedArray(), destination), 0, 'destination bytes');
      assert.equal(Buffer.compare(image.readPixels(0, 0, info(sw, sh)), source), 0, 'source bytes');
      const canvas = surface.getCanvas();
      canvas.concat(c.parentCtm);
      if (mode !== 'none') {
        const clip = CK.RRectXY(CK.LTRBRect(...c.clip), c.radius, c.radius);
        canvas.clipRRect(clip, CK.ClipOp.Intersect, mode !== 'hard');
      }
      canvas.concat(CK.Matrix.invert(canvas.getTotalMatrix()));
      assert.deepEqual(canvas.getTotalMatrix(), c.webDeviceCtm);
      paint.setAlphaf(1);
      paint.setBlendMode(mode !== 'coverage' && c.blend === 'destination-in'
        ? CK.BlendMode.DstIn : CK.BlendMode.SrcOver);
      canvas.drawImage(image, ...c.offset, paint);
      surface.flush();
      await writeFile(join(out, `${c.name}-${mode}.rgba`), memory.toTypedArray());
    } finally {
      paint.delete();
      image.delete();
      surface.delete();
      CK.Free(memory);
    }
  }
}
