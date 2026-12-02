#!/usr/bin/env node
// Trusted Chrome input into the shipped CanvasKit document/editor path.
// Output timestamps originate in the page except the separate driver series.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { loadavg, totalmem } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from './cdp.mjs';

const [originArg, outputArg, ...options] = process.argv.slice(2);
const origin = new URL(originArg ?? 'http://127.0.0.1:18979');
if (origin.protocol !== 'http:' || origin.hostname !== '127.0.0.1' || !outputArg) {
  throw new Error('Usage: node replay.mjs http://127.0.0.1:PORT /output [--smoke --scene=NAME --no-play | --play-only | --active-pixels]');
}
const output = resolve(outputArg);
const workload = JSON.parse(await readFile(new URL('./workload.json', import.meta.url), 'utf8'));
const sceneOnly = options.find(s => s.startsWith('--scene='))?.split('=')[1];
const playOnly = options.includes('--play-only');
const activePixelsOnly = options.includes('--active-pixels');
assert(!playOnly || (!sceneOnly && !options.includes('--no-play')),
  '--play-only cannot be combined with --scene or --no-play');
assert(!activePixelsOnly || (!sceneOnly && !playOnly), '--active-pixels has its own cases');
const scenes = activePixelsOnly ? ['ordinary-effects', 'glass-masks']
  : playOnly ? ['routed'] : sceneOnly ? [sceneOnly] : Object.keys(workload.scenes);
const smoke = options.includes('--smoke');
const repetitions = smoke ? 1 : workload.repetitions;
const ticks = smoke ? 30 : workload.ticks;
const play = !options.includes('--no-play') && scenes.includes('routed');
const executable = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const folder = label => join(output, label);
const save = (path, data) => writeFile(path, `${JSON.stringify(data, null, 2)}\n`);
const legend = process.platform === 'darwin' ? {
  os: execFileSync('sw_vers', { encoding: 'utf8' }).trim(),
  cpu: execFileSync('sysctl', ['-n', 'machdep.cpu.brand_string'], { encoding: 'utf8' }).trim(),
  ramBytes: totalmem(), loadAverageAtStart: loadavg(),
  powerAtStart: execFileSync('pmset', ['-g', 'batt'], { encoding: 'utf8' }).trim(),
} : { os: process.platform, cpu: process.arch };

for (const name of scenes) assert(workload.scenes[name], `Unknown scene ${name}`);
await mkdir(output, { recursive: true });
const browser = await openChrome(executable, output);

async function evaluate(expression) {
  const value = await browser.call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (value.exceptionDetails) throw new Error(value.exceptionDetails.exception?.description ?? value.exceptionDetails.text);
  return value.result.value;
}
const call = (name, ...args) => evaluate(`r11.${name}(${args.map(v => JSON.stringify(v)).join(',')})`);
const mouse = (type, [x, y], others) => browser.call('Input.dispatchMouseEvent', { type, x, y, ...others });
const chooseButton = mode => mode === 'pan' ? ['middle', 4] : ['left', 1];
const down = (mode, point) => {
  const [button, buttons] = chooseButton(mode);
  return mouse('mousePressed', point, { button, buttons, clickCount: 1 });
};
const up = (mode, point) => {
  const [button] = chooseButton(mode);
  return mouse('mouseReleased', point, { button, buttons: 0, clickCount: 1 });
};
async function click(point) {
  await mouse('mouseMoved', point, { button: 'none', buttons: 0 });
  await down('drag', point);
  await up('drag', point);
}
function rgb(hex) { return [0, 2, 4].map(i => Number.parseInt(hex.slice(i, i + 2), 16)); }
function closeTo(actual, expected, max) {
  return actual !== null && actual.every((v, i) => Math.abs(v - expected[i]) <= max);
}

async function shot(path, scene) {
  const { data } = await browser.call('Page.captureScreenshot', {
    format: 'png', fromSurface: true, captureBeyondViewport: false,
  });
  if (path) await writeFile(path, Buffer.from(data, 'base64'));
  return Array.isArray(scene) ? call('pixelsFromImage', data, scene)
    : scene ? call('inspectImage', data, scene) : undefined;
}

async function reset(name) {
  await call('load', name);
  // Reload authored state after a drag, then let lazy local fonts and editor
  // chrome settle. These waits, PNG reads, and output files are unmeasured.
  await sleep(620);
}

async function drive(mode, start, n, hold = false) {
  const period = 1000 / workload.hz;
  if (mode === 'idle') { await sleep(n * period); return []; }
  const pointers = mode === 'pan' || mode === 'drag';
  const delta = mode === 'pan' ? workload.panDelta : workload.dragDelta;
  const [, buttons] = chooseButton(mode);
  if (pointers) await down(mode, start);
  const offset = performance.now();
  const journal = [];
  const sent = [];
  for (let i = 0; i < n; ++i) {
    const ideal = offset + (i + 1) * period;
    const remaining = ideal - performance.now();
    if (remaining > 0) await sleep(remaining);
    const point = pointers ? start.map((v, j) => v + delta[j] * (i + 1) / n) : start;
    const dy = i % workload.zoomPeriod < workload.zoomInTicks ? -1 : 1;
    const input = { tick: i, idealMs: ideal, dispatchMs: performance.now(), point,
      wheelDelta: mode === 'zoom' ? [0, dy] : undefined };
    journal.push(input);
    const promise = pointers
      ? mouse('mouseMoved', point, { buttons, button: 'none' })
      : mouse('mouseWheel', point, { deltaX: 0, deltaY: dy, modifiers: 2 });
    // Responses are captured separately, not used as paint times. A slow
    // surface can coalesce inputs. Awaiting each reply would change the load.
    sent.push(promise.then(() => { input.ackMs = performance.now(); }, error => { input.error = String(error); }));
  }
  await Promise.all(sent);
  if (pointers && !hold) await up(mode, start.map((v, i) => v + delta[i]));
  assert(journal.every(i => !i.error), `${mode}: input dispatch failed`);
  return journal;
}

function validate(mode, scene, before, after, trace) {
  const out = [];
  for (const [part, data] of [['pre', before], ['post', after]]) {
    for (const check of data.checks) {
      if (!closeTo(check.observed, check.rgb, 5)) {
        out.push(`${part} ${check.label}: ${check.observed} vs ${check.rgb}`);
      }
    }
  }
  const dx = after.origin[0] - before.origin[0];
  const dy = after.origin[1] - before.origin[1];
  const drift = Math.max(Math.abs(dx), Math.abs(dy));
  const scaleRatio = after.scale / before.scale;
  if (mode === 'pan' && (Math.abs(dx - workload.panDelta[0]) > 4 || Math.abs(dy - workload.panDelta[1]) > 4)) {
    out.push(`pan did not move camera by the intended delta: ${dx}, ${dy}`);
  }
  if (mode === 'zoom' && scaleRatio <= 1.015) out.push(`wheel did not zoom in: ratio ${scaleRatio}`);
  if ((mode === 'drag' && !scene.drag.movesBoard || mode === 'idle') && drift > 4) {
    out.push(`the registered board moved by ${drift}`);
  }
  if (mode === 'drag') {
    const target = rgb(scene.drag.rgb);
    // A backdrop refracts whatever lies underneath its new position; its old
    // borrowed green pixel need not follow the layer like an opaque fill does.
    const moved = scene.drag.movesBoard
      ? Math.abs(dx - workload.dragDelta[0]) <= 4 && Math.abs(dy - workload.dragDelta[1]) <= 4
        && closeTo(after.dragRgb, target, 5)
      : scene.drag.oldBackground ? closeTo(after.dragRgb, rgb(scene.drag.oldBackground), 5)
      : closeTo(after.translatedDragRgb, target, 5) && !closeTo(after.dragRgb, target, 5);
    if (!closeTo(before.dragRgb, target, 5) || !moved) {
      out.push(`drag marker ${scene.drag.id}: before ${before.dragRgb}, after old/new ${after.dragRgb}/${after.translatedDragRgb}`);
    }
  }
  if (trace.inputs.some(input => !input.trusted)) out.push('untrusted editor input in the measured segment');
  if (mode !== 'idle' && trace.draws.length < 2) out.push('no consecutive real target draws');
  return out;
}

async function trial(name, mode, rep) {
  const scene = workload.scenes[name];
  const key = `${name}-${mode}-${rep}`;
  const dir = folder(key);
  await mkdir(dir, { recursive: true });
  await reset(name);
  const before = await shot(join(dir, 'before.png'), scene);
  const point = mode === 'drag' ? before.dragPoint : mode === 'zoom' ? workload.zoomAnchor : workload.panStart;
  await mouse('mouseMoved', point, { buttons: 0, button: 'none' });
  await sleep(220);
  await call('begin', key);
  const driver = await drive(mode, point, ticks);
  await sleep(100);
  const trace = await call('end');
  // The inspector overlays the authoring viewport when a node is selected.
  // Deselect outside the traced interval so endpoint pixels compare content,
  // not its blue selection outline and the inspector covering the stage.
  if (mode === 'drag') {
    await shot(join(dir, 'drag-selected.png'));
    await click([780, 163]);
  }
  await sleep(420);
  const after = await shot(join(dir, 'after.png'), mode === 'drag' ? { ...scene, screenDragDelta: workload.dragDelta } : scene);
  const failures = validate(mode, scene, before, after, trace);
  await save(join(dir, 'trace.json'), { name, mode, rep, ticks, hz: workload.hz, driver, trace, before, after, failures });
  console.log(key, JSON.stringify({ raf: trace.raf.length, drawn: trace.draws.length, events: trace.inputs.length, failures }));
  assert.equal(failures.length, 0, `${key} failed: ${failures.join('; ')}`);
}

async function warmup(name) {
  const scene = workload.scenes[name];
  for (const mode of ['pan', 'drag', 'zoom']) {
    await reset(name);
    const before = await shot(null, scene);
    const point = mode === 'drag' ? before.dragPoint : mode === 'zoom' ? workload.zoomAnchor : workload.panStart;
    await drive(mode, point, 30);
  }
}

async function latency(name, rep) {
  const scene = workload.scenes[name];
  const dir = folder(`${name}-pixel-latency-${rep}`);
  await mkdir(dir, { recursive: true });
  await reset(name);
  const before = await shot(join(dir, 'before.png'), scene);
  const [left, top, right, bottom] = before.bounds;
  const sample = [left + Math.min(5, (right - left) / 4), top + Math.min(28, (bottom - top) / 2)];
  const [startingPixel] = await shot(null, [sample]);
  assert(closeTo(startingPixel, rgb(scene.anchor.rgb), 3), `${dir}: invalid pre-input pixel probe ${startingPixel}`);
  await down('pan', workload.panStart);
  await sleep(100);
  await call('begin', 'one pan move with instrumented GPU readback');
  await call('armProbe', ...sample, startingPixel);
  const end = workload.panStart.map((v, i) => v + workload.panDelta[i]);
  await mouse('mouseMoved', end, { button: 'none', buttons: 4 });
  await sleep(170);
  const pixels = await call('takeProbe');
  const trace = await call('end');
  await up('pan', end);
  await sleep(220);
  const after = await shot(join(dir, 'after.png'), scene);
  await save(join(dir, 'trace.json'), { name, mode: 'pixel-latency', rep, trace, pixels, sample, startingPixel, before, after });
  assert(pixels.changed && trace.inputs.some(i => i.trusted && i.type === 'mousemove'), `${dir}: no first changed pixel`);
  console.log(`${name}-pixel-latency-${rep}`, 'target pixel changed');
}

async function activePixels(name) {
  const scene = workload.scenes[name];
  const probes = scene.checks.map(p => name === 'ordinary-effects' && p.label === 'nested alpha exterior'
    ? { ...p, at: [510, 370] } : p);
  if (name === 'ordinary-effects') probes.push({ label: 'outside the layer blur', at: [28, 192] });
  for (const mode of ['pan', 'drag', 'zoom']) {
    const dir = folder(`${name}-${mode}`);
    await mkdir(dir, { recursive: true });
    await reset(name);
    const before = await shot(join(dir, 'before.png'), scene);
    const cssPoints = pose => probes.map(p => p.at.map((v, i) => pose.origin[i] + v * pose.scale));
    const original = await shot(null, cssPoints(before));
    const start = mode === 'drag' ? before.dragPoint : mode === 'zoom' ? workload.zoomAnchor : workload.panStart;
    await drive(mode, start, 60, true);
    // For a child drag, the camera is unchanged; don't use a registration
    // board clipped by the foreground Inspector to infer the zoom.
    const pose = mode === 'drag' ? before : await shot(null, scene);
    const sampled = await shot(join(dir, 'active.png'), cssPoints(pose));
    if (mode !== 'zoom') {
      const delta = mode === 'pan' ? workload.panDelta : workload.dragDelta;
      await up(mode, start.map((v, i) => v + delta[i]));
    }
    await save(join(dir, 'pixels.json'), { name, mode, probes, original, sampled, points: cssPoints(pose) });
    for (const [i, p] of probes.entries()) {
      if (p.rgb) assert(closeTo(sampled[i], p.rgb, 5), `${name}-${mode}: ${p.label} ${sampled[i]}`);
      else assert(!closeTo(sampled[i], [16, 21, 34], 15), `${name}-${mode}: blur halo absent`);
    }
    console.log(`${name}-${mode}`, 'active effect pixels passed outside the timing runs');
  }
}

async function openPlay() {
  await reset('routed');
  await click([1264, 26]);
  await waitFor(async () => (await call('controls')).includes('Exit preview'), 'Play did not open');
  await sleep(1600); // finish the initial device entrance and A's mount
}

async function closePlay() {
  await click([26, 1003]);
  await waitFor(async () => !(await call('controls')).includes('Exit preview'), 'Play did not exit');
}

async function warmPlay() {
  // Exercise both authored pipelines before timing. The PNGs and file I/O
  // deliberately belong to this untimed verification pass, not to the traces.
  const dir = folder('play-warmup');
  await mkdir(dir, { recursive: true });
  await openPlay();
  const aProbes = [[649, 271], [565, 357.5]];
  const aSettled = await shot(join(dir, 'a-settled.png'), aProbes);
  await click([1240, 1003]);
  await sleep(75);
  const aReplay = await shot(join(dir, 'a-replay.png'), aProbes);
  await sleep(820);
  const bProbes = [[503, 244], [649, 395]];
  await click([649, 557]);
  await sleep(350);
  const bFade = await shot(join(dir, 'b-fade.png'), bProbes);
  await sleep(1100);
  const bSettled = await shot(join(dir, 'b-settled.png'), bProbes);
  await click([649, 557]);
  await sleep(875);
  const aReturn = await shot(join(dir, 'a-returned.png'), bProbes);
  await closePlay();
  await save(join(dir, 'pixels.json'), { aProbes, aSettled, aReplay, bProbes, bFade, bSettled, aReturn });
  assert(!closeTo(aSettled[0], aReplay[0], 20), 'A SkSL did not animate');
  assert(closeTo(aReplay[1], [23, 50, 79], 5) && !closeTo(aSettled[1], aReplay[1], 20), 'A SVG did not move');
  assert(!closeTo(bFade[1], bSettled[1], 20), 'B did not change during the fade');
  assert(closeTo(bSettled[0], [250, 246, 239], 5) && closeTo(bSettled[1], [230, 82, 204], 5), 'B alpha mask did not resolve');
  assert(closeTo(aReturn[0], [242, 246, 251], 5), 'Play did not return to A');
  console.log('real Play warmup passed A SVG/SkSL replay, B fade/mask and B→A');
}

async function runPlay(rep) {
  await openPlay();
  const probes = [[503, 244], [649, 395]];
  for (const [mode, point, durationMs] of [
    ['play-a-replay', [1240, 1003], 820],
    ['play-a-to-b', [649, 557], 820],
    ['play-b-settled', null, 1400],
  ]) {
    const dir = folder(`routed-${mode}-${rep}`);
    await mkdir(dir, { recursive: true });
    const before = await shot(join(dir, 'before.png'), probes);
    await call('begin', mode);
    if (point) await click(point);
    await sleep(durationMs);
    const trace = await call('end');
    const after = await shot(join(dir, 'after.png'), probes);
    await save(join(dir, 'trace.json'), { name: 'routed', mode, rep, trace, probes, before, after });
    assert(trace.draws.length > 2, `${mode}: no consecutive product frames`);
    assert(trace.inputs.every(e => e.trusted));
    if (mode === 'play-a-replay') assert(closeTo(after[0], [242, 246, 251], 5), after[0]);
    if (mode === 'play-b-settled') {
      assert(closeTo(after[0], [250, 246, 239], 5), `${mode} outside alpha mask: ${after[0]}`);
      assert(closeTo(after[1], [230, 82, 204], 5), `${mode} inside alpha mask: ${after[1]}`);
    }
    console.log(`routed-${mode}-${rep}`, trace.draws.length, 'target draws');
  }
  // True authored back action. Keep screenshots of both stable endpoints.
  await click([649, 557]);
  await sleep(875);
  const returned = await shot(join(output, `routed-play-return-to-a-${rep}.png`), probes);
  assert(closeTo(returned[0], [242, 246, 251], 5), `did not return to A: ${returned[0]}`);
  await closePlay();
}

try {
  const [width, height, deviceScaleFactor] = workload.viewport;
  await browser.call('Page.enable');
  await browser.call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
  const { errorText } = await browser.call('Page.navigate', { url: `${origin.origin}/?theme=dark&locale=en-US` });
  assert(!errorText, errorText);
  await waitFor(() => evaluate('window.r11?.error || window.r11?.ready'), 'CanvasKit mount timed out', 50000);
  const error = await evaluate('window.r11.error');
  assert(!error, error);
  const page = await call('environment');
  assert.deepEqual(page.viewport, workload.viewport);
  assert.deepEqual(page.backing, [width * deviceScaleFactor, height * deviceScaleFactor]);
  assert(page.canvasKitGpu && page.glVersion, 'the CanvasKit target is not a WebGL GPU surface');
  const hashes = await (await fetch(`${origin.origin}/fixture-hashes.json`)).json();
  const build = await (await fetch(`${origin.origin}/build-manifest.json`)).json();
  await save(join(output, 'environment.json'), { ...legend, browser: browser.meta, page, hashes,
    build, workload, cases: scenes, ticks, repetitions, smoke, playOnly, activePixelsOnly });
  if (activePixelsOnly) for (const scene of scenes) await activePixels(scene);
  for (const scene of playOnly || activePixelsOnly ? [] : scenes) {
    await warmup(scene);
    console.log(scene, 'all input modes warmed');
  }
  if (play) await warmPlay();
  for (let rep = 1; rep <= repetitions; ++rep) {
    const order = playOnly || activePixelsOnly ? [] : rep % 2 === 1 ? scenes : [...scenes].reverse();
    for (const name of order) {
      for (const mode of ['idle', 'pan', 'drag', 'zoom']) await trial(name, mode, rep);
      await latency(name, rep);
    }
    if (play) await runPlay(rep);
  }
} finally {
  await browser.close();
}
