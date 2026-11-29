import assert from 'node:assert/strict';
import test from 'node:test';
import vm from 'node:vm';
import {compactWebWasmImports} from '../../../tools/compact-web-wasm-imports.mjs';

const bridge = './op_host_web_bg.js';
const snippet = './prepare.js';
const first = '__wbg_one_0123456789abcdef';
const second = '__wbg_two_abcdef0123456789';
const header = [0, 97, 115, 109, 1, 0, 0, 0];
const name = value => [value.length, ...Buffer.from(value)];
const section = (id, body) => {
  assert(body.length < 128);
  return [id, body.length, ...body];
};

// Each import has signature () -> i32. The only code adds three calls so
// losing an import index, renaming a snippet or corrupting code is observable.
function fixture(module = bridge) {
  const entry = (mod, key) => [...name(mod), ...name(key), 0, 0];
  return Buffer.from([
    ...header,
    ...section(1, [1, 0x60, 0, 1, 0x7f]),
    ...section(2, [3, ...entry(module, first), ...entry(module, second), ...entry(snippet, 'prepare')]),
    ...section(3, [1, 0]),
    ...section(7, [1, ...name('answer'), 0, 3]),
    ...section(10, [1, 10, 0, 0x10, 0, 0x10, 1, 0x6a, 0x10, 2, 0x6a, 0x0b]),
  ]);
}

const glue = `function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        ${first}: function() { return 1; },
        ${second}: function() { return 40; },
    };
    return {
        "${bridge}": import0,
        "${snippet}": {prepare() { return 1; }},
    };
}
const keep = '${first}';`;

test('short keys link the same functions without touching snippets, code or exports', () => {
  const before = fixture();
  const after = compactWebWasmImports(before, glue);
  assert.equal(after.renamed, 2);
  assert(after.wasm.length < before.length);
  const compiled = new WebAssembly.Module(after.wasm);
  const out = new WebAssembly.Instance(compiled, vm.runInNewContext(`${after.glue}\n__wbg_get_imports();`));
  assert.equal(out.exports.answer(), 42);
  assert.deepEqual(WebAssembly.Module.imports(compiled).map(i => i.name), ['i0', 'i1', 'prepare']);
  assert(before.subarray(-29).equals(after.wasm.subarray(-29)), 'code and export sections changed');
  assert(after.glue.endsWith(`const keep = '${first}';`));
});

test('rejects mixed glue, duplicate keys and an env import', () => {
  assert.throws(() => compactWebWasmImports(fixture(), glue.replace(second, '__mismatch')), /different import keys/);
  assert.throws(() => compactWebWasmImports(fixture(), glue.replace(second, first)), /duplicate/);
  assert.throws(() => compactWebWasmImports(fixture('env'), glue), /cannot import env/);
});

test('no bridge imports means no glue or binary changes', () => {
  const wasm = Buffer.from(header);
  assert.deepEqual(compactWebWasmImports(wasm, ''), {wasm, glue: '', renamed: 0});
});
