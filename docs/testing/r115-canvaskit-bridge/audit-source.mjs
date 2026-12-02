// R115 mechanical split audit. No Cargo, wasm-bindgen, package or browser.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { readBridgeGraph } from '../../../tools/canvaskit-bridge-sources.mjs';

const base = process.argv[2] ?? '058d9a6f6';
const host = new URL('../../../crates/op-host-web/', import.meta.url);
const repo = fileURLToPath(new URL('../../../', import.meta.url));
const atBase = path => execFileSync('git', ['show', `${base}:crates/op-host-web/${path}`], { cwd: repo, encoding: 'utf8' });
const read = path => readFile(new URL(path, host), 'utf8');

const before = atBase('src/op_ck_bridge.js');
const after = await readBridgeGraph(fileURLToPath(new URL('src/op_ck_bridge.js', host)));
const layout = after.files.map(file => file.source.replaceAll('getCanvas().', 'canvas.'));
const names = [...before.matchAll(/^    (\w+)\([^;\n]*\) \{.*$/gm)].map(match => match[1]);
const method = (source, name) => {
  const start = new RegExp(`^    ${name}\\([^;\\n]*\\) \\{.*$`, 'm').exec(source);
  if (!start) return undefined;
  if (start[0].trimEnd().endsWith('},')) return start[0].trimEnd();
  const end = source.indexOf('\n    },', start.index + start[0].length);
  assert(end >= 0, `method closing brace ${name}`);
  return source.slice(start.index, end + '\n    },'.length);
};
assert.equal(new Set(names).size, 78);
for (const name of names) {
  assert.deepEqual(layout.map(source => method(source, name)).filter(Boolean), [method(before, name)], name);
}

const externs = source => [...source.matchAll(/(?:^    #\[[^\n]+\]\n)+    pub\(super\) fn\s+\w+\([^;]*;/gm)]
  .map(match => match[0]).sort();
const bindingPath = 'src/canvaskit/bindings.rs';
const originalBindings = externs(atBase(bindingPath));
assert.equal(originalBindings.length, 84);
assert.deepEqual(externs(await read(bindingPath)), originalBindings);
console.log('78 JS method signatures and bodies match after normalizing live-canvas access; 84 Rust FFI signatures and attributes match.');

for (const kind of ['font_stack_resolution', 'gradient_bridge', 'shader_fill_bridge']) {
  const source = await read(`tests/${kind}.rs`);
  const blocks = [...source.matchAll(/r#"([\s\S]*?)"#/g)].map(match => match[1]);
  const input = blocks.slice(0, kind === 'shader_fill_bridge' ? 2 : 1).join('\n');
  assert(input.includes('from "./src/op_ck_bridge.js"'), `real ESM load in ${kind}`);
  execFileSync(process.execPath, ['--input-type=module'], { cwd: fileURLToPath(host), input, stdio: ['pipe', 'inherit', 'inherit'] });
  console.log(`Native Web test's Node probe passed: ${kind}`);
}
