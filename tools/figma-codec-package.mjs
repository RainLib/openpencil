#!/usr/bin/env node
// Stamp a matched editor/codec pair in an already selected wasm-bindgen output.
// No build, target selection or package directory creation happens here.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const CODEC = 'op_web_figma_codec';
const LOADER = /(\bfrom[ \t]+)(['"])(\.\/snippets\/[a-zA-Z0-9_-]+\/src\/figma_temp_worker\.js)(?:\?v=([a-f0-9]{64}))?\2/g;
const DESCRIPTOR = /^(const PACKAGE = )(.+)(; \/\/ @op-figma-codec-package)$/m;
const FOOTER = '\n// OpenPencil packaged Figma codec\n';
const TAG_PREFIX = 'openpencil-figma-v1:';

function uleb(value) {
  const result = [];
  do {
    const next = value & 127;
    value >>>= 7;
    result.push(next | (value ? 128 : 0));
  } while (value);
  return Buffer.from(result);
}

function customSection(id) {
  const name = Buffer.from('openpencil.figma.codec');
  const body = Buffer.concat([uleb(name.length), name, Buffer.from(TAG_PREFIX + id)]);
  return Buffer.concat([Buffer.from([0]), uleb(body.length), body]);
}

function codecFooter(glue, id) {
  // Normal Worker already runs a Blob module. Reuse its entry point with
  // the standalone bindgen source, so it does not fetch another script and
  // the main-thread fallback can still use a same-origin ESM import.
  const workerSource = glue + '\nconst opInitFigmaCodec = __wbg_init;\n';
  return FOOTER
    + 'export const opFigmaCodecBuild = ' + JSON.stringify(id) + ';\n'
    + 'export const opFigmaCodecWorkerSource = ' + JSON.stringify(workerSource) + ';\n';
}

function entryImports(editor) {
  const imports = [...editor.matchAll(LOADER)];
  assert(imports.length, 'missing editor Figma driver: build both modules');
  assert.equal(new Set(imports.map(row => row[3])).size, 1, 'one editor Figma driver');
  return imports;
}

function assertStandalone(glue) {
  // These are the pinned wasm-bindgen web-mode shapes used in the Worker
  // source. Fail on toolchain drift or newly imported module snippets.
  assert.match(glue, /^export \{ initSync, __wbg_init as default \};$/m);
  assert.match(glue, /^export class FigmaTempWriter\b/m);
  assert.match(glue, /^export function figmaClipboardSource\b/m);
  assert.doesNotMatch(glue, /^\s*(?:import\s+|export\s+[^\n]+\sfrom\s)/m,
    'the Figma Worker glue must not need another script');
}

function buildId(glue, wasm) {
  return createHash('sha256').update(glue).update('\0').update(wasm).digest('hex');
}

export function stampFigmaPair({ editor, loader, glue, wasm }) {
  assertStandalone(glue);
  assert(!glue.includes(FOOTER), 'use fresh wasm-bindgen outputs');
  assert.equal(loader.match(DESCRIPTOR)?.[2], 'null', 'expected unstamped Figma driver');
  assert(entryImports(editor).every(row => row[4] === undefined), 'expected unstamped editor imports');
  const id = buildId(glue, wasm);
  const bytes = Buffer.concat([wasm, customSection(id)]);
  const descriptor = { id, byteLength: bytes.length };
  return {
    editor: editor.replace(LOADER, (_full, keyword, quote, route) =>
      keyword + quote + route + '?v=' + id + quote),
    loader: loader.replace(DESCRIPTOR, (_full, prefix, _value, suffix) =>
      prefix + JSON.stringify(descriptor) + suffix),
    glue: glue + codecFooter(glue, id),
    wasm: bytes,
  };
}

export function verifyFigmaPair({ editor, loader, glue, wasm }) {
  const descriptor = JSON.parse(loader.match(DESCRIPTOR)?.[2] ?? 'null');
  assert(descriptor && /^[a-f0-9]{64}$/.test(descriptor.id), 'missing Figma package descriptor');
  assert(entryImports(editor).every(row => row[4] === descriptor.id),
    'entry and loader must pin the same codec');
  const section = customSection(descriptor.id);
  assert.equal(wasm.length, descriptor.byteLength, 'companion Wasm length');
  assert(wasm.subarray(-section.length).equals(section), 'companion Wasm build marker');
  const offset = glue.indexOf(FOOTER);
  assert(offset >= 0, 'missing packaged glue');
  const standalone = glue.slice(0, offset);
  assertStandalone(standalone);
  assert.equal(glue.slice(offset), codecFooter(standalone, descriptor.id), 'paired Worker glue');
  assert.equal(buildId(standalone, wasm.subarray(0, -section.length)), descriptor.id,
    'version hash of both raw inputs');
  return descriptor;
}

async function main([mode, directory, extra]) {
  assert(['stamp', 'verify'].includes(mode) && directory && !extra,
    'Usage: node tools/figma-codec-package.mjs stamp|verify EXISTING_PKG');
  const editorPath = join(directory, 'op_host_web.js');
  const gluePath = join(directory, CODEC + '.js');
  const wasmPath = join(directory, CODEC + '_bg.wasm');
  const editor = await readFile(editorPath, 'utf8');
  const loaderPath = join(directory, entryImports(editor)[0][3]);
  const [loader, glue, wasm] = await Promise.all([
    readFile(loaderPath, 'utf8'), readFile(gluePath, 'utf8'), readFile(wasmPath),
  ]);
  const inputs = { editor, loader, glue, wasm };
  const pair = mode === 'stamp' ? stampFigmaPair(inputs) : inputs;
  const { id, byteLength } = verifyFigmaPair(pair);
  const codecModule = await WebAssembly.compile(pair.wasm);
  const imports = WebAssembly.Module.imports(codecModule);
  assert(!imports.some(item => item.module === 'env'), 'Figma codec has env.* imports');
  const codecExports = WebAssembly.Module.exports(codecModule).map(item => item.name);
  assert(codecExports.includes('figmatempwriter_new') && codecExports.includes('figmaClipboardSource'),
    'codec must own file and clipboard conversion');
  const mainModule = await WebAssembly.compile(await readFile(join(directory, 'op_host_web_bg.wasm')));
  assert(!WebAssembly.Module.imports(mainModule).some(item => item.module === 'env'),
    'editor has env.* imports');
  assert(!WebAssembly.Module.exports(mainModule).some(item =>
    /figmatempwriter|figmaClipboardSource/i.test(item.name)), 'editor still exports the codec');
  if (mode === 'stamp') {
    // Publish the editor import pin last. The enclosing deployable package
    // is assembled and published as a unit by the shared release recipe.
    await Promise.all([
      writeFile(loaderPath, pair.loader),
      writeFile(gluePath, pair.glue),
      writeFile(wasmPath, pair.wasm),
    ]);
    await writeFile(editorPath, pair.editor);
  }
  console.log('Figma package ' + id + ' (' + byteLength
    + ' prepared Wasm bytes); 0 env.* imports in both modules');
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  await main(process.argv.slice(2));
}
