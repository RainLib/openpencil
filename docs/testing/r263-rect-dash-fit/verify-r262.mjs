// Re-read Pen's PNGs and compare the straight-edge masks with the side-fit model.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [root] = process.argv.slice(2);
assert(root, 'pass the directory containing the R262 receipt and rect/');
const readJson = async path => JSON.parse(await readFile(join(root, path), 'utf8'));
const [compact, raw] = await Promise.all([readJson('receipt.json'), readJson('rect/receipt.json')]);
assert.equal(raw.kind, 'Rectangle');
assert.equal(raw.dpr, 2);
assert.equal(raw.zoom, '100%');
assert.deepEqual(Object.keys(raw.paint), ['137x91', '154x103', 'rounded-154x103']);

for (const [name, paint] of Object.entries(raw.paint)) {
  const {geometry, crop, radius, straightEdgeMargin: margin} = paint;
  const state = raw.states[name];
  assert.deepEqual([state.pos, state.cap, state.join, state.weight], ['Center', 'None', 'Miter', 6]);
  assert.deepEqual(state.dash, [17, 10]);
  assert.deepEqual([state.geometry, state.radius], [geometry, radius]);
  const [x, y, w, h] = geometry;
  const [cropX, cropY] = crop;
  const [dash, gap] = state.dash;
  const cycle = dash + gap;
  const halfArc = Math.PI * radius / 4;
  const length = [w, h].map(side => side - 2 * radius + 2 * halfArc);
  const count = length.map(side => Math.max(1, Math.round(side / cycle)));
  const pitch = length.map((side, i) => side / count[i]);
  const png = await readFile(join(root, 'rect', `canvas-${name}.png`));
  const {width, height, pixel} = screenPng(png.toString('base64'));
  const mask = Buffer.alloc(width * height);
  for (let row = 0; row < height; row++) {
    for (let col = 0; col < width; col++) {
      const rgb = pixel(col, row);
      mask[row * width + col] = Number([242, 73, 25].every((c, i) => Math.abs(c - rgb[i]) <= 3));
    }
  }
  assert.equal(createHash('sha256').update(mask).digest('hex'), paint.maskSha256);
  assert.equal(mask.reduce((sum, on) => sum + on, 0), paint.matchedPixels);
  const on = (px, py) => Boolean(mask[(py - cropY) * 2 * width + (px - cropX) * 2]);

  let mismatched = 0;
  let samples = 0;
  const scans = [pos => on(pos, y), pos => on(x + w, pos), pos => on(pos, y + h), pos => on(x, pos)];
  for (const [side, key] of ['top', 'right', 'bottom', 'left'].entries()) {
    const axis = side % 2;
    const base = [x, y][axis];
    const size = [w, h][axis];
    const period = pitch[axis];
    for (let pos = base + margin; pos < base + size - margin; pos += 0.5) {
      const observed = scans[side](pos);
      assert.equal(observed, paint[key].straight.some(([a, b]) => a <= pos && pos < b));
      const distance = pos + 0.25 - base - radius + halfArc;
      const fitted = Math.abs(distance - Math.round(distance / period) * period) < period * dash / cycle / 2;
      mismatched += Number(observed !== fitted);
      samples++;
    }
  }
  const pose = compact.nativeRectangle.poses[name];
  for (const [i, key] of ['top', 'right'].entries()) {
    assert(Math.abs(pitch[i] - pose[key].measuredMeanPitch) <= 0.2);
    if (!radius) assert.equal(count[i], pose[key].cornerToCornerIntervals);
  }
  if (!radius) {
    assert.equal(samples, pose.fixedFit.samples);
    assert.equal(mismatched, pose.fixedFit.observedPerSidePitchCornerCentered.mismatched);
  } else {
    assert.deepEqual(count, [paint.top.straight.length + 1, paint.right.straight.length + 1]);
    assert(mismatched <= 16);
    assert.deepEqual(pose.cornerTopRight.find(([scan]) => scan === 254), [254, [[516, 524]]]);
    assert(on(520, 254) && !on(515.5, 254) && !on(524, 254));
  }
  console.log(`${name}: ${count.join('/')} intervals, ${pitch.map(v => v.toFixed(3)).join('/')} px pitch, ${mismatched}/${samples} straight samples differ`);
}
