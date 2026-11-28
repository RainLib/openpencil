#!/usr/bin/env node
// Source-only check with an optional generated bundle. No build or staging.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readBridgeGraph, readPackageBridge } from './canvaskit-bridge-sources.mjs';

const [arg, bundle, extra] = process.argv.slice(2);
const layoutOnly = arg === '--layout-only';
assert(layoutOnly ? bundle && !extra : !bundle,
  'Usage: node tools/check-canvaskit-bridge-modules.mjs [PACKAGE | --layout-only PACKAGE]');
const staged = arg && await readPackageBridge(layoutOnly ? bundle : arg);
if (layoutOnly) {
  console.log(`CanvasKit package graph resolves (${staged.files.length} bridge module(s))`);
} else {
  const root = new URL('../crates/op-host-web/src/', import.meta.url);
  const source = await readBridgeGraph(fileURLToPath(new URL('op_ck_bridge.js', root)));
  const names = graph => graph.files.map(file => basename(file.route)).sort();
  const bindings = await readFile(new URL('canvaskit/bindings.rs', root), 'utf8');
  const declarations = [...bindings.matchAll(/#\[wasm_bindgen\(module = "\/src\/(op_ck_bridge(?:_[a-z_]+)?\.js)"\)\]/g)]
    .map(match => match[1]).sort();
  assert.deepEqual(declarations, names(source), 'every bridge module must be emitted explicitly by wasm-bindgen');
  if (staged) assert.deepEqual(names(staged), names(source), 'the generated entry must resolve every source sibling');
  for (const file of source.files) {
    const name = basename(file.route);
    const lines = file.source.replace(/\n$/, '').split('\n').length;
    assert(lines <= 800, `${name} exceeds the 800-line source cap (${lines})`);
    if (staged) assert.equal(staged.files.find(f => basename(f.route) === name).original, file.original,
      `generated snippet ${name} must use the current source`);
    console.log(`${name} ${lines} lines`);
  }
}
