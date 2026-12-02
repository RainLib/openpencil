#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {inputs} from './cases.mjs';
import {ink} from '../r69-slides-framing/optics.mjs';

const [dir, mode] = process.argv.slice(2);
assert(dir && (!mode || mode === '--strict'), 'Usage: analyze.mjs receipts [--strict]');
const sides = mode ? ['pen', 'before', 'after'] : ['pen', 'before'];
const model = (packets, professional) => packets.reduce(([x, y], [dx, dy]) => {
  const scale = professional ? Math.min(1.5, 120 / Math.hypot(dx, dy)) : 1;
  return [x - dx * scale, y - dy * scale];
}, [0, 0]);
const difference = (p, q) => Math.max(...p.map((v, i) => Math.abs(v - q[i])));
const near = (p, q, tolerance) => p && q && p.length === q.length && difference(p, q) <= tolerance;
const evidence = await Promise.all(['wide', 'narrow'].map(async lane => {
  const runs = await Promise.all(sides.map(async side => {
    const path = join(dir, side + '-' + lane);
    const trace = JSON.parse(await readFile(join(path, 'complete.json'), 'utf8'));
    if (side === 'pen') assert(trace.offline, 'anonymous scratch document was offline');
    else {
      assert(trace.contexts.some(q => q.canvas === 'op' && q.kind === 'webgl2' && q.ok));
      assert(trace.wasm.some(q => q.includes('canvaskit.wasm')));
    }
    // Retained compositor proofs cross-check the physical board decoder.
    const samples = lane === 'wide' ? ['small-after', 'rapid-clear', 'rapid-stage', 'optical-clear', 'optical-stage'] : ['small-after'];
    for (const tag of samples) {
      const p = trace.phases[tag];
      const measured = ink(await readFile(join(path, tag + '.png')), trace.view, p.mask);
      assert.deepEqual(measured, p.plates, side + ' ' + tag + ' matches PNG');
    }
    return [side, trace.measures];
  }));
  let qualified = 0;
  const maximumModelError = Object.fromEntries(sides.map(s => [s, 0]));
  const maximumCandidateDelta = {x: 0, y: 0};
  const measurements = inputs.map(([tag]) => {
    const states = Object.fromEntries(runs.map(([side, run]) => [side, run.states[tag]]));
    const target = states.pen;
    for (const side of sides) {
      assert.deepEqual(states[side].received, target.received, tag + ' equal delivered deltas');
      assert.equal(states[side].zoom, target.zoom);
    }
    const qualifiedAxes = [0, 1].filter(i => {
      // On narrow, a long horizontal scroll can move C behind the tool
      // track itself. Its visible crop is not a trustworthy X edge.
      if (lane === 'narrow' && tag === 'horizontal' && i === 0) return false;
      return sides.every(s => states[s].measured[i] !== null);
    });
    if (lane === 'wide') assert.deepEqual(qualifiedAxes, [0, 1]);
    for (const i of qualifiedAxes) {
      qualified++;
      for (const side of sides) {
        const expected = model(states[side].received, side !== 'before')[i];
        const error = Math.abs(states[side].measured[i] - expected);
        assert(error <= 1, JSON.stringify({side, lane, tag, axis: i, error}));
        maximumModelError[side] = Math.max(maximumModelError[side], error);
      }
      if (states.after) {
        const residual = Math.abs(states.after.measured[i] - states.pen.measured[i]);
        assert(residual <= 1, lane + ' ' + tag + ' matches Pen pixel motion');
        const axis = ['x', 'y'][i];
        maximumCandidateDelta[axis] = Math.max(maximumCandidateDelta[axis], residual);
      }
    }
    return {tag, states, qualifiedAxes};
  });
  assert(qualified >= (lane === 'wide' ? 16 : 12));
  const launches = Object.fromEntries(runs.map(([side, run]) => [side, run.launches]));
  if (lane === 'wide') {
    const {pen, before, after} = launches;
    assert.equal(pen.rapid.largest, 'C');
    assert.equal(before.rapid.largest, 'B');
    for (const side of sides) {
      const {optical, rapid} = launches[side];
      assert(near(rapid.received.flat(), pen.rapid.received.flat(), 0.01));
      assert(near(optical.measured, optical.aim, 1));
      assert.equal(optical.largest, 'C');
      assert(near(optical.beforeStage.C?.bounds, pen.optical.beforeStage.C?.bounds, 1.5));
      assert.equal(optical.exitZoom, pen.optical.exitZoom);
    }
    if (after) {
      assert.equal(after.rapid.largest, 'C');
      assert.deepEqual(after.rapid.selected, pen.rapid.selected);
      assert.equal(after.rapid.exitZoom, pen.rapid.exitZoom);
      assert(near(after.rapid.measured, pen.rapid.measured, 1));
      assert(near(after.rapid.beforeStage.C?.bounds, pen.rapid.beforeStage.C?.bounds, 1.5));
    }
  }
  return {lane, qualified, maximumModelError, maximumCandidateDelta: mode ? maximumCandidateDelta : null,
    measurements, launches};
}));
console.log('[\n' + evidence.map(item => JSON.stringify(item)).join(',\n') + '\n]');
