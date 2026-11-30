// Compare two steady native renders, excluding the separately recorded
// initial appearance of font-backed UI on the first window-sized frame.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const dir = process.argv[2];
assert.ok(dir, 'Pass the OP_R282_OUTPUT capture directory.');

function changed(before, after) {
  const bounds = [before.width, before.height, -1, -1];
  let total = 0;
  let belowCapsules = 0;
  for (let y = 0; y < before.height; y++) {
    for (let x = 0; x < before.width; x++) {
      if (before.pixel(x, y).equals(after.pixel(x, y))
        && before.alpha(x, y) === after.alpha(x, y)) continue;
      total++;
      if (y >= 112) belowCapsules++;
      bounds[0] = Math.min(bounds[0], x);
      bounds[1] = Math.min(bounds[1], y);
      bounds[2] = Math.max(bounds[2], x);
      bounds[3] = Math.max(bounds[3], y);
    }
  }
  return {total, inclusiveDeviceBounds: total ? bounds : null, belowCapsules};
}

const samples = [];
for (const [width, height] of [[1280, 1130], [820, 760]]) {
  const images = await Promise.all(['warm', 'rest', 'scrolled'].map(kind =>
    readFile(join(dir, `library-${width}-${kind}.png`))));
  const [warm, rest, scrolled] = images.map(bytes => screenPng(bytes.toString('base64')));
  for (const frame of [warm, rest, scrolled]) {
    assert.equal(frame.width, width * 2);
    assert.equal(frame.height, height * 2);
  }
  const delta = changed(rest, scrolled);
  assert.ok(delta.total > 0, 'The label strip must visibly move.');
  assert.equal(delta.belowCapsules, 0, 'Scrolling must not change the canvas or either panel.');
  samples.push({
    viewport: [width, height],
    dpr: 2,
    initialWarmup: changed(warm, rest),
    scroll: delta,
    scrolledPngSha256: createHash('sha256').update(images[2]).digest('hex'),
  });
}
console.log(JSON.stringify({samples}, null, 2));
