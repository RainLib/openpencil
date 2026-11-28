#!/usr/bin/env node
// Extract board poses from real compositor PNGs, independently of the app clock.
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { firstBoardOrigin, screenPng } from '../../../tools/replay-editor-pixels.mjs';

const rnd = (n, d = 3) => Number(n.toFixed(d));
const jsonFile = async p => JSON.parse(await readFile(p, 'utf8'));
const cache = new Map();

export async function board(file, [cssWidth, cssHeight]) {
  const bytes = await readFile(file);
  const key = cssWidth + ',' + cssHeight + ':' + bytes.toString('base64');
  if (cache.has(key)) return cache.get(key);
  const { width: w, height: h, pixel } = screenPng(bytes);
  const [sx, sy] = [cssWidth / w, cssHeight / h];
  const [cx, cy] = [w >> 1, h >> 1];
  const white = p => Math.min(...p) >= 248 && Math.max(...p) - Math.min(...p) < 3;
  const gray = p => p.every(v => Math.abs(v - 204) <= 2);
  const span = (center, limit, sample) => {
    let lo = center, hi = center + 1;
    while (lo && white(sample(lo - 1))) --lo;
    while (hi < limit && white(sample(hi))) ++hi;
    return [lo, hi];
  };
  // The pure-white center and a full straight top band identify the 640×420 board.
  // Reject editor/context/toolbar frames rather than recovering paths from product state.
  if (!white(pixel(cx, cy))) return null;
  const [t, b] = span(cy, h, y => pixel(cx, y));
  const cap = t + Math.floor((b - t) / 10);
  const [l, r] = span(cx, w, x => pixel(x, cap));
  const [bw, bh] = [(r - l) * sx, (b - t) * sy];
  if (Math.min(bw, bh) < 120 || Math.abs(bw / bh - 640 / 420) > .035) return null;
  const at = (x, y) => pixel(Math.floor(l + (r - l) * x / 640), Math.floor(t + (b - t) * y / 420));
  const [a, c] = [at(168, 140), at(472, 255)];
  const slide = gray(a) && white(c) ? 'A' : white(a) && gray(c) ? 'B' : null;
  const result = slide ? {
    edge: [l * sx, t * sy, r * sx, b * sy].map(n => rnd(n)),
    center: [(l + r) * sx / 2, (t + b) * sy / 2].map(n => rnd(n)),
    scale: rnd((640 * bw + 420 * bh) / (640 ** 2 + 420 ** 2), 6),
    slide,
  } : null;
  cache.set(key, result);
  return result;
}

function median(xs) {
  const sorted = xs.toSorted((a, b) => a - b), mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

async function measure(run) {
  const env = await jsonFile(join(run, 'environment.json'));
  const fit = await board(join(run, 'to-fit-1.png'), env.view);
  const actual = await board(join(run, 'to-actual-1.png'), env.view);
  assert(fit && actual && fit.slide === actual.slide && fit.scale > actual.scale,
    JSON.stringify({ fit, actual }));
  const cases = {}, ends = [[], []];
  for (const entry of (await readdir(run, { withFileTypes: true })).filter(e => e.isDirectory())) {
    const data = await jsonFile(join(run, entry.name, 'trace.json'));
    const pointer = env.lane === 'pen' ? 'click' : 'mouseup';
    const inputs = data.events.filter(e => e.trusted && (e.type === pointer || e.type === 'keydown'));
    assert(inputs.length, entry.name + ': no trusted activation event');
    const t0 = inputs[0].timestamp;
    const poses = [];
    for (const png of data.screencast) {
      if (!png.timestamp) continue;
      const p = await board(join(run, entry.name, png.path), env.view);
      if (p) poses.push([rnd(png.timestamp * 1000 - data.origin - t0), p.scale, p.slide, ...p.center, png.path]);
    }
    const settled = await board(join(run, entry.name + '.png'), env.view);
    cases[entry.name] = {
      input: inputs.map(e => [rnd(e.timestamp - t0), e.type, e.x ?? null, e.y ?? null, e.key ?? null]),
      frames: data.screencast.length, settled, poses,
    };
    if (/^to-(actual|fit)-/.test(entry.name)) {
      const start = entry.name.startsWith('to-actual-') ? 0 : 1;
      ends[start].push(...poses.filter(([t]) => t < 0).map(p => p[1]));
    }
  }
  // Compare within the cast's resolution. Full-DPR settled captures are
  // checked separately, as the downsampled cast can inset the white edge.
  const [lo, hi] = ends.map((samples, i) => samples.length ? median(samples) : [fit, actual][i].scale);
  assert(lo > hi);
  for (const c of Object.values(cases)) {
    c.poses = c.poses.map(([t, scale, ...rest]) => [t, rnd((scale - lo) / (hi - lo), 4), ...rest]);
  }
  const editor = [];
  if (env.lane === 'op') {
    for (const name of ['editor-before', 'escape-mid-zoom']) {
      editor.push(firstBoardOrigin(await readFile(join(run, name + '.png')), env.view[2]));
    }
    assert(editor.every(Boolean), 'no original/returned white frame edge to compare');
    assert.deepEqual(editor[0], editor[1], 'Escape did not restore the editor artwork placement');
  }
  return { environment: env, fit, actual, castFitAndActual: [lo, hi], editor, cases };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const runs = process.argv.slice(2);
  assert(runs.length, 'Usage: node measure.mjs /raw-run [/another-raw-run]');
  const result = {};
  for (const run of runs) {
    result[basename(run)] = await measure(run);
    cache.clear();
  }
  console.log(JSON.stringify(result));
}
