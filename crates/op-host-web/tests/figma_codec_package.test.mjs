import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { stampFigmaPair, verifyFigmaPair } from '../../../tools/figma-codec-package.mjs';

const source = await readFile(new URL('../src/figma_temp_worker.js', import.meta.url), 'utf8');
const asModule = value => import('data:text/javascript;base64,' + Buffer.from(value).toString('base64'));
const { createFigmaCodecPreparation, createFigmaCodecActions } = await asModule(source);
const slot = './snippets/op-host-web-test/src/figma_temp_worker.js';
const raw = {
  editor: [
    `import { opPrepareFigmaCodec } from '${slot}';`,
    `import * as import1 from "${slot}"`,
    `let imports = { "${slot}": import1 };`,
  ].join('\n'),
  loader: source,
  glue: [
    'export class FigmaTempWriter {}',
    'export function figmaClipboardSource() {}',
    'function initSync() {}',
    'async function __wbg_init() { return "started"; }',
    'export { initSync, __wbg_init as default };',
  ].join('\n'),
  wasm: Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
};

function deferred() {
  let resolve;
  const promise = new Promise(done => { resolve = done; });
  return { promise, resolve };
}

test('one fixed package pins both import statements without rewriting the Wasm module key', async () => {
  const pair = stampFigmaPair(raw);
  const { id, byteLength } = verifyFigmaPair(pair);
  assert(pair.editor.includes(`from '${slot}?v=${id}'`));
  assert(pair.editor.includes(`from "${slot}?v=${id}"`));
  assert(pair.editor.includes(`{ "${slot}": import1 }`));
  assert.equal(byteLength, pair.wasm.length);
  const sections = WebAssembly.Module.customSections(new WebAssembly.Module(pair.wasm), 'openpencil.figma.codec');
  assert.equal(new TextDecoder().decode(sections[0]), 'openpencil-figma-v1:' + id);
  const glue = await asModule(pair.glue);
  assert.equal(glue.opFigmaCodecBuild, id);
  const worker = await asModule(glue.opFigmaCodecWorkerSource + '\nexport const loader = opInitFigmaCodec;');
  assert.equal(await worker.loader({ module_or_path: pair.wasm }), 'started');
  assert.equal(typeof worker.FigmaTempWriter, 'function');
});

test('mixed package, altered payload, unsupported glue and doubled stamping are rejected', () => {
  const pair = stampFigmaPair(raw);
  const newer = stampFigmaPair({ ...raw, glue: '// another build\n' + raw.glue });
  assert.throws(() => verifyFigmaPair({ ...pair, wasm: newer.wasm }), /build marker/);
  assert.throws(() => verifyFigmaPair({ ...pair, loader: newer.loader }), /pin the same/);
  assert.throws(() => verifyFigmaPair({ ...pair, glue: newer.glue }), /paired Worker glue/);
  const altered = Buffer.from(pair.wasm);
  altered[0] = 1;
  assert.throws(() => verifyFigmaPair({ ...pair, wasm: altered }), /version hash/);
  assert.throws(() => stampFigmaPair(pair), /fresh wasm-bindgen/);
  assert.throws(() => stampFigmaPair({
    ...raw, glue: raw.glue + '\nimport "./another.js";',
  }), /must not need another script/);
});

test('preparation is single-flight, rejects mixed bytes, and retains both assets before first use', async () => {
  const pair = stampFigmaPair(raw);
  const descriptor = verifyFigmaPair(pair);
  const statuses = [], attempts = [];
  let reads = 0, instances = 0;
  const original = await asModule(pair.glue);
  const prepare = createFigmaCodecPreparation(
    descriptor,
    async (id, attempt) => {
      assert.equal(id, descriptor.id);
      attempts.push(attempt);
      return { ...original, default: async () => { instances++; } };
    },
    async id => {
      assert.equal(id, descriptor.id);
      const bytes = Uint8Array.from(pair.wasm);
      if (++reads === 1) bytes[bytes.length - 1] ^= 1;
      if (reads > 2) throw Error('network now unavailable');
      return bytes.buffer;
    },
    (state, bytes) => statuses.push([state, bytes]),
  );
  const first = prepare();
  assert.equal(first, prepare());
  await assert.rejects(first, /does not match/);
  const ready = await prepare();
  assert.equal(await prepare(), ready);
  assert.deepEqual(attempts, [0, 1]);
  assert.deepEqual(statuses.map(([state]) => state), ['pending', 'unavailable', 'pending', 'ready']);
  assert.equal(statuses.at(-1)[1], pair.wasm.length);
  assert.equal(instances, 0);
});

test('fallback uses the prepared codec with no Worker or IDB and only converts live reads', async () => {
  const bytes = new ArrayBuffer(4);
  const read = deferred();
  let instances = 0, writes = 0, frees = 0, current = true;
  const actions = createFigmaCodecActions(async () => ({
    bytes,
    module: {
      async default(options) { assert.equal(options.module_or_path, bytes); },
      FigmaTempWriter: class {
        constructor(input, name) {
          assert.equal(input.length, 4);
          assert.equal(name, 'fallback');
          writes++;
        }
        full_document_json() { return '{"version":"1","children":[]}'; }
        warnings_json() { return '["warning"]'; }
        free() { frees++; }
      },
    },
  }), () => { instances++; });
  const reading = deferred();
  const stale = actions.importLocally({
    arrayBuffer: () => { reading.resolve(); return read.promise; },
  }, 'cancelled', () => current);
  await reading.promise;
  current = false;
  read.resolve(bytes);
  assert.equal(await stale, null);
  assert.equal(writes, 0);
  assert.deepEqual(await actions.importLocally({ arrayBuffer: async () => bytes }, 'fallback', () => true),
    { fullDocumentJson: '{"version":"1","children":[]}', warningsJson: '["warning"]' });
  assert.deepEqual([instances, writes, frees], [1, 1, 1]);
});

test('the main-thread fallback still accepts a File without arrayBuffer', async () => {
  const legacyFile = {};
  const originalReader = globalThis.FileReader;
  const log = [];
  globalThis.FileReader = class {
    readAsArrayBuffer(file) {
      assert.equal(file, legacyFile);
      log.push('reader');
      this.result = Uint8Array.of(37).buffer;
      this.onload();
    }
  };
  try {
    const actions = createFigmaCodecActions(async () => ({
      bytes: new ArrayBuffer(0),
      module: {
        default: async () => {},
        FigmaTempWriter: class {
          constructor(input) { log.push(input[0]); }
          full_document_json() { return '{}'; }
          warnings_json() { return '[]'; }
          free() {}
        },
      },
    }), () => {});
    assert.ok(await actions.importLocally(legacyFile, 'legacy', () => true));
    assert.deepEqual(log, ['reader', 37]);
  } finally {
    if (originalReader === undefined) delete globalThis.FileReader;
    else globalThis.FileReader = originalReader;
  }
});

test('paste queue installs each surviving valid paste in order and swallows null output', async () => {
  const boot = deferred();
  const log = [];
  const actions = createFigmaCodecActions(() => boot.promise, () => log.push('instantiate'));
  const pending = [
    actions.queuePaste('one', () => true, value => log.push(value)),
    actions.queuePaste('two', () => true, value => log.push(value)),
    actions.queuePaste('malformed', () => true, () => log.push('malformed installed')),
    actions.queuePaste('stale', () => false, () => log.push('stale installed')),
  ];
  assert.deepEqual(log, []);
  boot.resolve({
    module: {
      default: async () => {},
      figmaClipboardSource: text => {
        if (text === 'stale') log.push('stale decoded');
        return text === 'malformed' ? undefined : text;
      },
    },
    bytes: new ArrayBuffer(0),
  });
  await Promise.all(pending);
  assert.deepEqual(log, ['instantiate', 'one', 'two']);
});
