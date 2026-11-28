#!/usr/bin/env node
// Summarize live captures, or gate a new integration package against them.
import assert from 'node:assert/strict';
import {join} from 'node:path';
import {readFile, writeFile} from 'node:fs/promises';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [mode, left, right, output] = process.argv.slice(2);
assert(left && right && (mode === 'verify' || (mode === 'record' && output)),
  'Usage: evidence.mjs record PEN_DIR BASELINE_DIR SUMMARY.json | verify SUMMARY.json CANDIDATE_DIR');
const json = async path => JSON.parse(await readFile(path, 'utf8'));
const deltas = (a, b) => a.map((c, i) => Math.abs(c - b[i]));
const near = (a, b, label, tolerance = 1) => assert(deltas(a, b).every(d => d <= tolerance),
  `${label}: ${a} vs ${b}`);
const laneNames = ['wide', 'narrow'];
const read = dir => json(join(dir, 'measurements.json'));
const names = view => view.slots.map(({name}) => name === 'Sticky Note' ? 'Comment mode' : name);
function checkGeometry(a, b) {
  assert.deepEqual(a.view, b.view);
  assert.deepEqual(a.rail, b.rail);
  assert.deepEqual(a.expandedRail, b.expandedRail);
  assert.deepEqual(names(a), names(b));
  for (const set of ['slots', 'expandedSlots', 'rows']) {
    assert.deepEqual(a[set].map(e => e.box), b[set].map(e => e.box), set);
  }
  assert.deepEqual(a.menu.box, b.menu.box);
  assert.deepEqual(a.quiet, b.quiet);
  assert.deepEqual(a.focusReturns, b.focusReturns);
}

function compact(v) {
  return {
    ...Object.fromEntries(['view', 'rail', 'expandedRail', 'quiet', 'paint', 'outsideCanvas', 'regions',
      'focusReturns', 'captures'].map(k => [k, v[k]])),
    slots: v.slots.map(({name, box}) => ({name, box})),
    expandedSlots: v.expandedSlots.map(({box}) => ({box})),
    menu: {box: v.menu.box},
    rows: v.rows.map(({name, box, checked}) => ({name, box, checked})),
    trustedEvents: v.inputs.filter(e => e.trusted).length,
    relevantInput: v.inputs.filter(e => e.key || (e.type === 'pointerdown' &&
      v.quiet.some(([x, y]) => Math.abs(e.x - x) <= 0.5 && Math.abs(e.y - y) <= 0.5))),
  };
}

async function glyphs(dir, view) {
  const pics = {};
  const read = async name => pics[name] ??= screenPng(await readFile(join(dir, `light-narrow-${name}.png`)));
  const box = label => view.slots.find(e => e.name === label).box;
  const spec = [
    ['Sidebar', 'move', box('Sidebar'), 16, view.paint.body],
    ['Move', 'move', box('Move'), 16, view.paint.move],
    ['Scale', 'scale', view.scale?.box ?? box('Move'), 16, view.paint.scale],
    ['Move Tools', 'move', box('Move Tools'), 12, view.paint.body],
    ['Text', 'move', box('Text'), 16, view.paint.body],
    ['Frame', 'move', box('Frame'), 16, view.paint.body],
    ['Hand', 'move', box('Hand'), 16, view.paint.body],
    ['Variables', 'move', box('Variables'), 16, view.paint.body],
    ['Menu Check', 'menu', [59, 337, 16, 12], null, view.paint.menuBody],
    ['Menu Move', 'menu', [77, 335, 16, 16], null, view.paint.menuBody],
    ['Menu Scale', 'menu', [77, 363, 16, 16], null, view.paint.menuBody],
  ];
  const result = {};
  for (const [label, file, [x, y, w, h], size, bg] of spec) {
    const {pixel} = await read(file);
    const [ox, oy] = size ? [x + (w - size) / 2, y + (h - size) / 2] : [x, y];
    const [width, height] = size ? [size * 2, size * 2] : [w * 2, h * 2];
    const pixels = Array.from({length: width * height}, (_, i) =>
      [...pixel(2 * ox + i % width, 2 * oy + Math.floor(i / width))]);
    const ink = pixels.reduce((a, b) => a[0] < b[0] ? a : b, bg);
    const coverage = pixels.map(p => Math.round(255 * Math.max(0, bg[0] - p[0]) / (bg[0] - ink[0])));
    const active = coverage.flatMap((value, i) => value >= 64 ? [[i % width, Math.floor(i / width)]] : []);
    const xs = active.map(p => p[0]), ys = active.map(p => p[1]);
    const bbox = [Math.min(...xs), Math.min(...ys), Math.max(...xs) + 1, Math.max(...ys) + 1];
    result[label] = {
      ink,
      bounds: [bbox[0], bbox[1], bbox[2] - bbox[0], bbox[3] - bbox[1]].map(v => v / 2),
      area: +(coverage.reduce((sum, v) => sum + v, 0) / (255 * 4)).toFixed(2),
      mask: Buffer.from(coverage).toString('base64'),
    };
  }
  return result;
}

function errors(expected, measured) {
  return Object.fromEntries(Object.keys(expected).map(name => {
    const a = Buffer.from(expected[name].mask, 'base64'), b = Buffer.from(measured[name].mask, 'base64');
    assert.equal(a.length, b.length);
    let error = 0;
    for (let i = 0; i < a.length; i++) error += Math.abs(a[i] - b[i]) / 255;
    return [name, +(error / 4).toFixed(2)];
  }));
}

// Keep the measured fields scannable without expanding each RGB or slot to
// several lines. Raw per-input replay receipts stay in the temporary output.
function format(value, depth = 0) {
  if (depth >= 4 || !value || typeof value !== 'object' || Array.isArray(value)) {
    return JSON.stringify(value);
  }
  const pad = '  '.repeat(depth);
  const fields = Object.entries(value).filter(([, item]) => item !== undefined).map(([key, item]) =>
    `${pad}  ${JSON.stringify(key)}: ${format(item, depth + 1)}`);
  return fields.length ? `{\n${fields.join(',\n')}\n${pad}}` : '{}';
}

if (mode === 'record') {
  const pen = await read(left);
  const base = await read(right);
  for (const lane of laneNames) checkGeometry(pen.views['light-' + lane], base.views['light-' + lane]);
  const penGlyphs = await glyphs(left, pen.views['light-narrow']);
  const baseGlyphs = await glyphs(right, base.views['light-narrow']);
  const summary = (run, gl, document) => ({
    browser: run.browser, wasmSha256: run.wasmSha256, document,
    views: Object.fromEntries(Object.entries(run.views).map(([key, val]) => [key, compact(val)])),
    glyphs: gl,
  });
  await writeFile(output, format({
    pen: summary(pen, penGlyphs, 'Anonymous untitled.pen, offline after initial public load'),
    baseline: summary(base, baseGlyphs, 'Isolated synthetic empty daemon document'),
    baselineGlyphErrorCssPx2: errors(penGlyphs, baseGlyphs),
  }) + '\n');
} else {
  const {pen, baseline, baselineGlyphErrorCssPx2} = await json(left);
  const candidate = await read(right);
  assert.notEqual(candidate.wasmSha256, baseline.wasmSha256, 'candidate is not the baseline bundle');
  for (const lane of laneNames) {
    const light = candidate.views['light-' + lane], dark = candidate.views['dark-' + lane];
    const target = pen.views['light-' + lane], beforeDark = baseline.views['dark-' + lane];
    checkGeometry(target, light);
    checkGeometry(beforeDark, dark);
    assert.deepEqual(dark.regions, beforeDark.regions, 'unchanged dark rail and selector pixels (' + lane + ')');
    assert.deepEqual(light.outsideCanvas, baseline.views['light-' + lane].outsideCanvas, 'unchanged canvas color');
    for (const [key, rgb] of Object.entries(target.paint)) near(light.paint[key], rgb, lane + ' ' + key);
  }
  const actualGlyphs = await glyphs(right, candidate.views['light-narrow']);
  const actualErrors = errors(pen.glyphs, actualGlyphs);
  for (const name of ['Move', 'Frame', 'Hand', 'Move Tools', 'Menu Move']) {
    assert(actualErrors[name] < baselineGlyphErrorCssPx2[name], name + ' should be closer to Pen');
  }
  for (const name of ['Sidebar', 'Move', 'Scale', 'Move Tools', 'Frame', 'Menu Move', 'Menu Scale']) {
    near(actualGlyphs[name].ink, pen.glyphs[name].ink, name + ' glyph ink', 2);
  }
  const visibleStats = Object.fromEntries(Object.entries(actualGlyphs).map(([name, {ink, bounds, area}]) =>
    [name, {ink, bounds, area}]));
  console.log(JSON.stringify({
    candidateWasmSha256: candidate.wasmSha256, preservedDarkRegionsPerLane: 7,
    baselineGlyphErrorCssPx2, candidateGlyphErrorCssPx2: actualErrors, glyphs: visibleStats,
  }, null, 2));
}
