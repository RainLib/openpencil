// Read-only pinning and one in-memory derivative of the synthetic Kiwi fixture.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile, realpath} from 'node:fs/promises';
import {join, dirname, basename, relative, isAbsolute, resolve, sep} from 'node:path';
import {inflateRawSync, deflateRawSync} from 'node:zlib';
import {verifyFigmaPair} from '../../../tools/figma-codec-package.mjs';

export const sha = bytes => createHash('sha256').update(bytes).digest('hex');
export const clipboard = bytes =>
  '<span data-metadata="e30=" data-buffer="' + bytes.toString('base64') + '">Fig fixture</span>';
export const malformed = '<span data-buffer="%%invalid%%">malformed Figma fixture</span>';
export const paths = {
  editor: '/pkg/op_host_web.js',
  editorWasm: '/pkg/op_host_web_bg.wasm',
  glue: '/pkg/op_web_figma_codec.js',
  wasm: '/pkg/op_web_figma_codec_bg.wasm',
};

function within(parent, child) {
  const path = relative(parent, child);
  return path === '' || (!isAbsolute(path) && path !== '..' && !path.startsWith('..' + sep));
}

// The native fixture test emits two raw-deflated chunks, which themselves
// need no reconstruction of a user Figma file. Change only the known name
// in the second chunk so two real clipboard events have distinguishable
// output. Neither the original fixture nor the package is written.
export function secondClipboardFig(plain) {
  assert(plain.length < 1024 && plain.subarray(0, 8).toString() === 'fig-kiwi');
  const schemaEnd = 16 + plain.readUInt32LE(12);
  assert(schemaEnd + 4 < plain.length);
  const payloadEnd = schemaEnd + 4 + plain.readUInt32LE(schemaEnd);
  assert.equal(payloadEnd, plain.length, 'two-chunk synthetic Kiwi');
  const data = inflateRawSync(plain.subarray(schemaEnd + 4), {maxOutputLength: 4096});
  const first = data.indexOf('Box\0');
  assert(first >= 0);
  assert.equal(data.indexOf('Box\0', first + 4), -1, 'one synthetic label');
  data.write('Two\0', first);
  const compressed = deflateRawSync(data);
  const length = Buffer.alloc(4);
  length.writeUInt32LE(compressed.length);
  return Buffer.concat([plain.subarray(0, schemaEnd), length, compressed]);
}

export async function readFixtures(directory) {
  const names = ['fixture.fig', 'fixture-zipped.fig', 'fixture-clipboard.html',
    'fixture-expected.op', 'fixture-warnings.json'];
  const root = await realpath(directory);
  const files = names.map(name => join(root, name));
  for (const file of files) assert.equal(await realpath(file), file, 'fixture must not be a symlink');
  const buffers = await Promise.all(files.map(file => readFile(file)));
  const [plain, zipped, html, authored, warnings] = buffers;
  const second = secondClipboardFig(plain);
  assert.equal(zipped.readUInt32LE(0), 0x04034b50);
  assert(zipped.length < 2048 && zipped.includes(plain), 'stored synthetic .fig ZIP');
  assert.equal(html.toString('utf8'), clipboard(plain));
  const expected = JSON.parse(authored);
  assert.deepEqual(expected, {version: '1', name: 'fixture', pages: [{
    id: 'figma-page-0', name: 'Page 1', children: [{
      type: 'rectangle', id: 'fig_1', name: 'Box', x: 10, y: 20, width: 100, height: 50,
    }],
  }], children: []}, 'synthetic direct-Preserve oracle');
  assert.deepEqual(JSON.parse(warnings), [], 'this fixture has no conversion warnings');
  return {
    root,
    plain: files[0], zipped: files[1], expected, clip: {
      first: clipboard(plain), second: clipboard(second), malformed,
      firstData: plain.toString('base64'), secondData: second.toString('base64'),
    },
    hashes: Object.fromEntries(names.map((name, index) => [name, sha(buffers[index])])),
  };
}

export async function readBundle(directory) {
  const root = await realpath(directory);
  const read = (path, encoding) => readFile(join(root, path.slice(5)), encoding);
  const [editor, editorWasm, glue, wasm] = await Promise.all([
    read(paths.editor, 'utf8'), read(paths.editorWasm), read(paths.glue, 'utf8'), read(paths.wasm),
  ]);
  const route = editor.match(/from ['"]\.\/(snippets\/[^/'"]+\/src\/figma_temp_worker\.js)\?v=([a-f0-9]{64})['"]/);
  assert(route, 'candidate must be the staged split package');
  const driver = '/pkg/' + route[1];
  const loader = await read(driver, 'utf8');
  const descriptor = verifyFigmaPair({editor, loader, glue, wasm});
  return {
    root, driver, descriptor,
    hashes: {
      [paths.editor]: sha(editor), [paths.editorWasm]: sha(editorWasm),
      [paths.glue]: sha(glue), [paths.wasm]: sha(wasm), [driver]: sha(loader),
    },
  };
}

export async function pathsForRun(args) {
  assert(args.length === 4, 'node replay.mjs PACKAGE DAEMON SYNTHETIC_FIXTURES NEW_OUTPUT');
  const [pkg, daemon, fixtures, target] = args;
  const [bundle, source, server] = await Promise.all([readBundle(pkg), readFixtures(fixtures), realpath(daemon)]);
  const requested = resolve(target);
  const out = join(await realpath(dirname(requested)), basename(requested));
  assert(![bundle.root, source.root].some(root => within(root, out) || within(out, root)),
    'evidence directory must not overlap the package or fixtures');
  return {bundle, source, server, out, daemonSha: sha(await readFile(server))};
}
