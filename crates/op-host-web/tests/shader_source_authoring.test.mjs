import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = require(fileURLToPath(new URL('canvaskit.js', assets)));
const wasmBinary = await readFile(new URL('canvaskit.wasm', assets));
const autoroute = await readFile(new URL('../src/shader_source_authoring.js', import.meta.url));
const editor = await import('data:text/javascript;base64,' + autoroute.toString('base64'));

test('source validation uses the pinned CanvasKit compiler and reports rejected drafts', async () => {
  let starts = 0;
  globalThis.CanvasKitInit = () => {
    starts++;
    return init({ wasmBinary });
  };
  const valid = 'uniform float gain; half4 main(float2 p) { return half4(gain); }';
  assert.equal(editor.validateShaderSource(valid), 'pending');
  await editor.prepareShaderCompiler();
  assert.equal(editor.validateShaderSource(valid), '');
  assert.match(editor.validateShaderSource('half4 main(float2 p) { return unknown; }'), /unknown/);
  assert.equal(editor.validateShaderSource('uniform shader child; half4 main(float2 p) { return child.eval(p); }'), '');
  assert.match(editor.validateShaderSource('uniform shader child; half4 main(float2 p) { return child.eval(unknown); }'), /unknown/);
  assert.equal(starts, 1);
});
