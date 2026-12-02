import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const dir = process.argv[2];
assert.ok(dir, 'Pass the OP_R283_OUTPUT capture directory.');
const names = ['rest', 'drag-input', 'drag-half', 'drop-input', 'drop-half', 'finished', 'idle'];
const frames = Object.fromEntries(await Promise.all(names.map(async name => {
  const bytes = await readFile(join(dir, `${name}.png`));
  const frame = screenPng(bytes.toString('base64'));
  assert.equal(frame.width, 2560);
  assert.equal(frame.height, 2260);
  return [name, {frame, sha256: createHash('sha256').update(bytes).digest('hex')}];
})));

function compare(from, to) {
  const a = frames[from].frame;
  const b = frames[to].frame;
  let changed = 0;
  let maxY = -1;
  for (let y = 0; y < a.height; y++) {
    for (let x = 0; x < a.width; x++) {
      if (a.pixel(x, y).equals(b.pixel(x, y)) && a.alpha(x, y) === b.alpha(x, y)) continue;
      changed++;
      maxY = y;
    }
  }
  assert.ok(maxY < 112, `${from} → ${to}: changes must stay above y = 56 logical.`);
  return {from, to, changed, maxDeviceY: maxY};
}

const motion = names.slice(1, -1).map((name, i) => compare(names[i], name));
for (const sample of motion) {
  assert.ok(sample.changed > 0, `${sample.from} → ${sample.to} must visibly change.`);
}
const idle = compare('finished', 'idle');
assert.equal(idle.changed, 0, 'The idle frame must match the finished frame.');
console.log(JSON.stringify({
  viewport: [1280, 1130],
  dpr: 2,
  motion,
  idle,
  sha256: Object.fromEntries(names.map(name => [name, frames[name].sha256])),
}, null, 2));
