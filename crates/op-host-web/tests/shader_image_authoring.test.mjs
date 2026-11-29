import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

import { decodeShaderImage } from '../src/shader_image_authoring.js';

const fixture = await readFile(new URL('../../op-editor-core/tests/fixtures/shader-texture-2x2.png', import.meta.url));

test('the decoder sees only a local immutable Blob and releases the bitmap', async () => {
  const previous = globalThis.createImageBitmap;
  const bytes = Uint8Array.from(fixture);
  let closed = 0;
  globalThis.createImageBitmap = async blob => {
    assert.equal(blob.type, 'image/png');
    bytes.fill(0);
    assert.deepEqual(Buffer.from(await blob.arrayBuffer()), fixture);
    return { width: 2, height: 2, close() { closed++; } };
  };
  try {
    assert.equal(await decodeShaderImage(bytes, 'image/png'), true);
    assert.equal(closed, 1);
  } finally {
    globalThis.createImageBitmap = previous;
  }
});

test('codec rejection is reported as failure instead of committing the selection', async () => {
  const previous = globalThis.createImageBitmap;
  globalThis.createImageBitmap = async () => { throw Error('invalid raster'); };
  try {
    assert.equal(await decodeShaderImage(fixture.subarray(0, 24), 'image/png'), false);
  } finally {
    globalThis.createImageBitmap = previous;
  }
});
