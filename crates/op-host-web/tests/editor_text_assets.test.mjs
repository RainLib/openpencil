import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const cwd = new URL('../../..', import.meta.url);

test('the staged editor module carries the exact synchronous English fallback', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'op-editor-text-'));
  try {
    const assets = join(directory, 'pkg', 'assets');
    execFileSync('bash', ['tools/stage-web-assets.sh', assets], { cwd });
    const source = await readFile(join(assets, 'editor-text-assets.js'));
    const { canvasKitShaderSource, englishFallbackV1, htmlPrototypeRuntime, motionPresetSource, shadcnKitJson } =
      await import('data:text/javascript;base64,' + source.toString('base64'));
    const packed = englishFallbackV1();
    assert(packed instanceof Uint8Array, 'wasm-bindgen expects a synchronous Uint8Array');
    const bytes = Buffer.from(packed);
    const index = bytes.subarray(8, 8 + bytes.readUInt32LE(0));
    const text = bytes.subarray(8 + index.length);
    const keys = text.subarray(0, bytes.readUInt32LE(4));
    const values = text.subarray(keys.length);

    const reference = execFileSync('python3', ['-B', '-c',
      'import json, runpy; print(json.dumps(runpy.run_path("tools/export-i18n-catalogs.py")["load_catalogs"]()["en"]))'],
    { cwd, encoding: 'utf8' });
    const entries = Object.entries(JSON.parse(reference)).sort(([a], [b]) => a < b ? -1 : Number(a > b));
    const expected = [[], []];
    const lengths = [0, 0];
    entries.forEach((entry, ordinal) => {
      if (ordinal % 16 === 0) {
        const block = ordinal / 16;
        assert.equal(index.readUInt32LE(block * 8), lengths[0], `key block ${block}`);
        assert.equal(index.readUInt32LE(block * 8 + 4), lengths[1], `value block ${block}`);
      }
      entry.forEach((value, pool) => {
        expected[pool].push(value + '\0');
        lengths[pool] += Buffer.byteLength(value) + 1;
      });
    });
    assert.equal(index.length, Math.ceil(entries.length / 16) * 8);
    assert.deepEqual(keys, Buffer.from(expected[0].join('')));
    assert.deepEqual(values, Buffer.from(expected[1].join('')));

    // Adding English must not change any prior output of the shared module.
    const read = path => readFile(new URL(path, cwd), 'utf8');
    assert.equal(shadcnKitJson(), await read('crates/op-editor-core/assets/shadcn-kit.json'));
    assert.equal(htmlPrototypeRuntime(),
      await read('crates/op-codegen/src/html_prototype/expression.js') +
      await read('crates/op-codegen/src/codegen_html_prototype.js'));
    for (const [i, name] of ['candlesticks', 'spark_burst', 'iridescent_glass'].entries()) {
      assert.equal(motionPresetSource(i), await read(`crates/op-pen-loader/src/shader_motion/${name}.sksl`));
    }
    const sdf = 'crates/op-editor-ui/src/pen_sdf';
    const coordinates = await read(`${sdf}/coordinates.sksl`);
    for (const name of ['analytic', 'seed', 'jump', 'distance', 'gaussian', 'scharr']) {
      const prefix = ['seed', 'jump', 'distance'].includes(name) ? coordinates : '';
      assert.equal(canvasKitShaderSource(name), prefix + await read(`${sdf}/${name}.sksl`));
    }
    for (const name of ['adaptive_contrast', 'linear_burn', 'ordered_shadow_blend']) {
      assert.equal(canvasKitShaderSource(name), await read(`crates/op-editor-core/src/${name}.sksl`));
    }
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
