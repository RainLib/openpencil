// Shorten internal wasm-bindgen keys without reserializing code or exports.
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const BRIDGE = './op_host_web_bg.js';

function readU32(bytes, cursor, end) {
  let value = 0;
  for (let shift = 0; shift < 35; shift += 7) {
    assert(cursor.at < end, 'truncated Wasm integer');
    const byte = bytes[cursor.at++];
    assert(shift < 28 || byte < 16, 'invalid Wasm u32');
    value += (byte & 127) * 2 ** shift;
    if (byte < 128) return value;
  }
  throw new Error('invalid Wasm integer');
}

function writeU32(value) {
  const out = [];
  for (; value >= 128; value >>>= 7) out.push((value & 127) | 128);
  out.push(value);
  return Buffer.from(out);
}

function readName(bytes, cursor, end) {
  const len = readU32(bytes, cursor, end);
  const from = cursor.at;
  cursor.at += len;
  assert(cursor.at <= end, 'truncated Wasm name');
  return bytes.toString('utf8', from, cursor.at);
}

function renameImports(bytes, imports, nameFor) {
  const cursor = {at: 8};
  while (cursor.at < bytes.length) {
    const start = cursor.at;
    const id = bytes[cursor.at++];
    const size = readU32(bytes, cursor, bytes.length);
    const end = cursor.at + size;
    assert(end <= bytes.length, 'invalid Wasm section length');
    if (id !== 2) {
      cursor.at = end;
      continue;
    }
    const count = readU32(bytes, cursor, end);
    assert.equal(count, imports.length, 'Wasm import count');
    const body = [writeU32(count)];
    for (const {module, name} of imports) {
      const entry = cursor.at;
      assert.equal(readName(bytes, cursor, end), module);
      const nameFrom = cursor.at;
      assert.equal(readName(bytes, cursor, end), name);
      const descFrom = cursor.at;
      assert(cursor.at < end && bytes[cursor.at++] === 0, 'expected a function import');
      readU32(bytes, cursor, end); // Keep the function type index byte-for-byte.
      const short = module === BRIDGE && nameFor.get(name);
      if (short) {
        body.push(bytes.subarray(entry, nameFrom), writeU32(short.length), Buffer.from(short),
          bytes.subarray(descFrom, cursor.at));
      } else {
        body.push(bytes.subarray(entry, cursor.at));
      }
    }
    assert.equal(cursor.at, end, 'unexpected bytes after the Wasm imports');
    const payload = Buffer.concat(body);
    return Buffer.concat([bytes.subarray(0, start + 1), writeU32(payload.length), payload, bytes.subarray(end)]);
  }
  throw new Error('Wasm imports missing from the binary');
}

function renameGlue(source, nameFor) {
  // wasm-bindgen 0.2.117 emits this import factory. Restrict the rename to
  // its private object; snippet keys, function bodies and public JS are untouched.
  const start = /^function __wbg_get_imports\(\) \{\r?\n    const import0 = \{\r?\n/m.exec(source);
  assert(start, 'unsupported wasm-bindgen import factory');
  const from = start.index + start[0].length;
  const end = /^    \};\r?\n    return \{\r?\n/m.exec(source.slice(from));
  assert(end, 'unterminated wasm-bindgen import object');
  const to = from + end.index;
  const factoryEnd = source.indexOf('\n}', to);
  assert(factoryEnd !== -1 && source.slice(to, factoryEnd).includes(`"${BRIDGE}": import0,`),
    'wasm-bindgen import module no longer points at the private object');
  const used = new Set();
  const object = source.slice(from, to);
  assert(!/^[ \t]+i[0-9a-z]+[ \t]*:/m.test(object), 'wasm-bindgen object already has short keys');
  const compacted = object.replace(/^([ \t]+)(__[A-Za-z0-9_]+)(: function\()/gm,
    (match, indent, key, rest) => {
      const alias = nameFor.get(key);
      if (!alias) return match;
      assert(!used.has(key), `duplicate wasm-bindgen glue key ${key}`);
      used.add(key);
      return `${indent}${alias}${rest}`;
    });
  assert.equal(used.size, nameFor.size, 'wasm-bindgen glue and Wasm have different import keys');
  return source.slice(0, from) + compacted + source.slice(to);
}

export function compactWebWasmImports(wasm, glue) {
  const original = new WebAssembly.Module(wasm);
  const imports = WebAssembly.Module.imports(original);
  assert(!imports.some(i => i.module === 'env'), 'editor cannot import env.*');
  const local = imports.filter(i => i.module === BRIDGE);
  if (!local.length || imports.some(i => i.kind !== 'function')) {
    return {wasm, glue, renamed: 0};
  }
  assert(local.every(i => /^__[A-Za-z0-9_]+$/.test(i.name)), 'unexpected wasm-bindgen import names');
  const nameFor = new Map(local.map(({name}, index) => [name, `i${index.toString(36)}`]));
  assert.equal(nameFor.size, local.length, 'duplicate wasm-bindgen import names');
  const compactWasm = renameImports(wasm, imports, nameFor);
  const compactGlue = renameGlue(glue, nameFor);
  const compiled = new WebAssembly.Module(compactWasm);
  assert.deepEqual(WebAssembly.Module.exports(compiled), WebAssembly.Module.exports(original));
  assert.deepEqual(WebAssembly.Module.imports(compiled), imports.map(i =>
    i.module === BRIDGE ? {...i, name: nameFor.get(i.name)} : i));
  return {wasm: compactWasm, glue: compactGlue, renamed: nameFor.size};
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [stagedWasm, originalGlue, stagedGlue] = process.argv.slice(2);
  assert(stagedWasm && originalGlue && stagedGlue,
    'node compact-web-wasm-imports.mjs STAGED_WASM ORIGINAL_GLUE STAGED_GLUE');
  const wasm = readFileSync(stagedWasm);
  const result = compactWebWasmImports(wasm, readFileSync(originalGlue, 'utf8'));
  writeFileSync(stagedWasm, result.wasm);
  writeFileSync(stagedGlue, result.glue);
  console.log(`  compacted ${result.renamed} private Wasm imports (${wasm.length - result.wasm.length} bytes)`);
}
