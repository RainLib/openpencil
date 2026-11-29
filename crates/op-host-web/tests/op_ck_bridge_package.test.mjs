import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';
import * as entry from '../src/op_ck_bridge.js';
import { bridgeResponses, bridgeSeamOwner, readBridgeGraph, readPackageBridge, tapBridge } from '../../../tools/canvaskit-bridge-sources.mjs';

const entryPath = fileURLToPath(new URL('../src/op_ck_bridge.js', import.meta.url));
const checker = fileURLToPath(new URL('../../../tools/check-canvaskit-bridge-modules.mjs', import.meta.url));
const relative = 'snippets/op-host-web-source-test/src/op_ck_bridge.js';
const base = 'http://127.0.0.1:31837'; // URL construction only. No daemon or requests.

test('wasm-bindgen sibling layout has one complete, real ESM entry graph', async t => {
  // Model only the generated import paths, without a Wasm or product package.
  const scratch = await mkdtemp(join(tmpdir(), 'op-ck-js-layout-'));
  t.after(() => rm(scratch, { recursive: true, force: true }));
  const graph = await readBridgeGraph(entryPath, relative);
  await mkdir(dirname(join(scratch, relative)), { recursive: true });
  const generated = join(scratch, 'op_host_web.js');
  await writeFile(generated, `import { opCkInit } from './${relative}';\nexport { opCkInit };\n`);
  await writeFile(join(scratch, 'package.json'), '{"type":"module"}');
  await Promise.all(graph.files.map(file => writeFile(join(scratch, file.route), file.original)));
  assert.match(execFileSync(process.execPath, [checker, scratch], { encoding: 'utf8' }), /op_ck_bridge_text\.js \d+ lines/);
  const { opCkInit } = await import(pathToFileURL(generated));
  assert.equal(opCkInit.length, 1);
  const staged = await readPackageBridge(scratch);
  assert.deepEqual(Object.keys(await import(pathToFileURL(staged.entry.path))), Object.keys(entry));
  const missing = bridgeSeamOwner(staged, '    measureCanvasEmergencyRanges(t, family, sz, width) {');
  await rm(missing.path);
  await assert.rejects(readPackageBridge(scratch), /ENOENT/);
});

test('probe seams target their owning modules and an overlay serves every source sibling', async () => {
  const graph = await readBridgeGraph(entryPath, relative);
  const register = "      bundledTypefaces.set(key, { tf, family: String(family || '') });";
  const raster = '    return browserTextCtx.measureText(t).width;';
  const frame = '    beginFrame() {\n      // Discard any leaked save / clip / matrix state';
  assert.equal(bridgeSeamOwner(graph, register).route, relative.replace('.js', '_text.js'));
  assert.equal(bridgeSeamOwner(graph, raster).route, relative.replace('.js', '_raster_text.js'));
  assert.equal(bridgeSeamOwner(graph, frame), graph.entry);
  tapBridge(graph, register, seam => seam + '\n      // Test-only registration tap.');
  assert.deepEqual([...bridgeResponses(graph, base).keys()], [new URL('/pkg/' + relative.replace('.js', '_text.js'), base).href]);
  const overlay = bridgeResponses(graph, base, { overlay: true });
  assert.deepEqual([...overlay.keys()].sort(), graph.files.map(file =>
    new URL('/pkg/' + file.route, base).href).sort(), 'a monolithic package needs all the overlay responses');
  for (const file of graph.files) assert.equal(overlay.get(new URL('/pkg/' + file.route, base).href), file.source);
});
