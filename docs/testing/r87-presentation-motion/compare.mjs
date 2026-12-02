#!/usr/bin/env node
// Validate the two live reference lanes and the old product. --strict also
// requires a candidate to reach the zoom target on its first incoming frame.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { gunzipSync } from 'node:zlib';

const args = process.argv.slice(2);
const strict = args.includes('--strict');
const files = args.filter(arg => arg !== '--strict');
assert(files.length, 'Usage: node compare.mjs [--strict] measured.json[.gz] ...');
const all = {};
for (const file of files) {
  const bytes = await readFile(file);
  Object.assign(all, JSON.parse(file.endsWith('.gz') ? gunzipSync(bytes) : bytes));
}

const rnd = n => Number(n.toFixed(2));
const median = ns => {
  assert(ns.length && ns.every(Number.isFinite), JSON.stringify(ns));
  const s = ns.toSorted((a, b) => a - b), m = s.length >> 1;
  return rnd(s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2);
};
const exceeds = (a, b, tol) => Math.abs(a - b) > tol;
const summary = {};
const within = (a, b, tol) => assert(!exceeds(a, b, tol), `${a} vs. ${b} (±${tol})`);
const pose = ([t, amount, slide, x, y, png]) => ({ t, amount, slide, center: [x, y], png });

function directions(run, tol) {
  const result = {};
  for (const [dir, target] of [['actual', 1], ['fit', 0]]) {
    const series = Object.entries(run.cases).filter(([name]) => name.startsWith('to-' + dir + '-'));
    assert(series.length >= 4);
    const columns = series.map(([name, c]) => {
      assert.equal(c.settled?.slide, 'A', name);
      const after = c.poses.filter(([t, , slide]) => t >= 0 && slide === 'A');
      const gap = p => Math.abs(target - p[1]);
      const moving = after.filter(p => gap(p) > tol && gap(p) < 1 - tol);
      const first = moving[0]?.[0], last = moving.at(-1)?.[0];
      const halfway = after.find(p => gap(p) <= .5)?.[0];
      const near = after.find(p => gap(p) <= tol)?.[0];
      assert(moving.length >= 4, name + ': same-slide zoom lost its motion');
      return [first, halfway, last, near];
    });
    result[dir] = {
      firstIntermediateMs: median(columns.map(v => v[0])),
      firstHalfwayMs: median(columns.map(v => v[1])),
      lastIntermediateMs: median(columns.map(v => v[2])),
      firstNearTargetMs: median(columns.map(v => v[3])),
    };
  }
  return result;
}

function reversals(run, tol) {
  const result = {};
  for (const [name, c] of Object.entries(run.cases)) {
    if (!name.startsWith('reverse-')) continue;
    assert.equal(c.input.length, 2, name);
    const t = c.input[1][0], target = name.startsWith('reverse-to-actual') ? 1 : 0;
    const middle = c.poses.filter(([p, a]) => p >= 0 && Math.abs(a - target) > tol);
    assert(middle.length >= 4 && c.settled?.slide === 'A');
    const [farthest] = middle.toSorted((a, b) => Math.abs(b[1] - target) - Math.abs(a[1] - target));
    if (name.endsWith('-72')) assert(Math.abs(farthest[1] - target) < .85, name + ': snapped on reversal');
    assert(middle.some(([p]) => p > t + 60), name + ': no live return motion');
    const back = c.poses.find(([p, a]) => p > t && p > farthest[0] && !exceeds(a, target, tol));
    assert(back, name + ': no return to its requested zoom');
    result[name] = { secondReleaseMs: t, turningPose: pose(farthest), backNearTargetAfterSecondMs: rnd(back[0] - t) };
  }
  assert.equal(Object.keys(result).length, 6);
  return result;
}

function navigation(run, tol, expectCut) {
  const result = {};
  for (const [dir, target, from, to, key] of [
    ['actual', 1, 'A', 'B', 'ArrowRight'], ['fit', 0, 'B', 'A', 'ArrowLeft'],
  ]) {
    const c = run.cases['page-mid-to-' + dir];
    assert.equal(c.input.length, 2);
    const change = c.input[1][0];
    assert.equal(c.input[1][4], key);
    assert(change > 137 && change < 170, 'interrupt was not delivered in its intended window');
    const incoming = c.poses.filter(([t, , slide]) => t >= change && slide === to);
    const first = incoming[0];
    assert(first && first[0] - change < 85, dir + ': no timely incoming board');
    assert(!c.poses.some(([t, , slide]) => t > first[0] && slide === from), dir + ': old board returned');
    const outgoing = c.poses.findLast(([t, , slide]) => t < first[0] && slide === from);
    assert(outgoing && outgoing[0] - change > -65 && outgoing[1] > tol && outgoing[1] < 1 - tol,
      dir + ': did not see the outgoing board mid-zoom');
    assert.equal(c.settled?.slide, to);
    const targetView = target ? run.actual : run.fit;
    c.settled.edge.forEach((v, i) => within(v, targetView.edge[i], 1));
    // The initial projection is the key comparison. A capture on either
    // side does not count if it simply skipped straight to the quiet tail.
    const intermediate = incoming.filter(([, a]) => exceeds(a, target, tol));
    if (expectCut) assert.equal(intermediate.length, 0, dir + ': outgoing zoom carried onto the incoming board');
    else assert(intermediate.length >= 2, dir + ': baseline did not show a moving incoming board');
    const near = incoming.find(([, a]) => !exceeds(a, target, tol));
    assert(near, dir + ': no measured endpoint on the incoming board');
    result[dir] = {
      secondInputMs: change, lastOutgoing: pose(outgoing), firstIncoming: pose(first),
      firstIncomingAfterKeyMs: rnd(first[0] - change), firstNearTargetAfterKeyMs: rnd(near[0] - change),
      incomingIntermediateFrames: intermediate.length,
    };
  }
  return result;
}

function reduced(run) {
  assert(run.environment.reduced);
  const tol = run.environment.view[0] > 1000 ? .012 : .035;
  for (const [name, c] of Object.entries(run.cases)) {
    if (!/^to-(actual|fit)-/.test(name)) continue;
    const target = name.startsWith('to-actual-') ? 1 : 0;
    assert(c.poses.some(([t, a]) => t >= 0 && !exceeds(a, target, tol)), name + ': no reduced endpoint');
    assert(!c.poses.some(([, a]) => a > tol && a < 1 - tol), name + ': unexpected reduced zoom motion');
  }
  assert.equal(run.cases['page-right-reduced'].settled?.slide, 'B');
  assert.equal(run.cases['page-left-reduced'].settled?.slide, 'A');
  return { actual: run.actual.edge, fit: run.fit.edge, editor: run.editor[1] };
}

for (const size of ['wide', 'narrow']) {
  const pen = all['pen-' + size], base = all['baseline-' + size];
  const candidate = strict && all['candidate-' + size];
  assert(pen && base && (!strict || candidate), 'missing lanes for ' + size);
  assert.equal(pen.environment.offline, true);
  assert.equal(base.environment.lane, 'op');
  const [w, h] = pen.environment.view;
  const tol = size === 'wide' ? .012 : .035;
  const row = { viewport: pen.environment.view, browser: pen.environment.browser, tolerance: tol };
  for (const [name, run] of [['pen', pen], ['baseline', base], ...(strict ? [['candidate', candidate]] : [])]) {
    assert.deepEqual(run.environment.view, pen.environment.view);
    assert.equal(run.environment.browser, pen.environment.browser);
    assert.deepEqual(run.environment.zoomPoint, pen.environment.zoomPoint);
    if (name !== 'pen') assert.deepEqual(run.environment.selectionBefore, ['r27-card-a']);
    assert.equal(run.environment.originalDocumentSha256, base.environment.originalDocumentSha256);
    assert.equal(run.cases['escape-mid-zoom'].input.at(-1)[4], 'Escape');
    // Entry/exit can project outside centered Play framing. Only the pure
    // zoom cases contribute to this center bound.
    const zoom = Object.entries(run.cases).filter(([caseName]) => /^(to-|reverse-)/.test(caseName));
    const centerErr = zoom.flatMap(([, c]) => c.poses);
    const maxZoomCenterOffset = [
      Math.max(...centerErr.map(([, , , x]) => Math.abs(x - w / 2))),
      Math.max(...centerErr.map(([, , , , y]) => Math.abs(y - h / 2))),
    ].map(rnd);
    assert(maxZoomCenterOffset.every(v => v < 2), 'unexpected off-center zoom');
    for (const preset of ['actual', 'fit']) run[preset].edge.forEach((v, i) => within(v, pen[preset].edge[i], 1.5));
    row[name] = { zoomControl: run.environment.zoomPoint, wasmSha256: run.environment.wasmSha256,
      bounds: { actual: run.actual.edge, fit: run.fit.edge }, editorEdgesBeforeAfter: run.editor, maxZoomCenterOffset,
      curve: directions(run, tol), reverse: reversals(run, tol), page: navigation(run, tol, name !== 'baseline') };
  }
  const reducedRun = all['reduced-' + size];
  if (strict) assert(reducedRun, 'missing reduced-motion candidate for ' + size);
  if (all['baseline-reduced-' + size]) row.baselineReduced = reduced(all['baseline-reduced-' + size]);
  if (reducedRun) row.reduced = reduced(reducedRun);
  summary[size] = row;
}
console.log(JSON.stringify(summary, null, 2));
