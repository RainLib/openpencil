#!/usr/bin/env node
// R19 editor path with real Chrome input and measurements on both sides of
// the app paint. No event timestamp or rAF/BeginFrame implementation is set.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { loadavg } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { chromiumTrace, categories, pilotCategories } from './chromium-trace.mjs';
import { calibrate, drive, modes, mouse, observeAnchor } from './phase-driver.mjs';

const [url, dir, ...options] = process.argv.slice(2);
assert(url && dir, 'Usage: node replay.mjs http://127.0.0.1:PORT /new-output [--lane=trace|plain|gpu] [--modes=free,early,late,sweep] [--once] [--pilot]');
const origin = new URL(url);
assert(origin.protocol === 'http:' && origin.hostname === '127.0.0.1' && origin.pathname === '/');
const output = resolve(dir);
const opt = (key, fallback) => options.find(x => x.startsWith(`--${key}=`))?.split('=')[1] ?? fallback;
const lane = opt('lane', 'trace');
const selected = opt('modes', modes.join(',')).split(',');
assert(['trace', 'plain', 'gpu'].includes(lane));
assert(selected.length && new Set(selected).size === selected.length && selected.every(x => modes.includes(x)));
const workload = JSON.parse(await readFile(new URL('../r11-render-performance/workload.json', import.meta.url)));
const repeats = options.includes('--once') ? 1 : workload.repetitions;
const scene = workload.scenes['glass-masks'];
const [width, height, deviceScaleFactor] = workload.viewport;
const chrome = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const save = (path, d) => writeFile(path, JSON.stringify(d) + '\n');
const fetchJson = async path => {
  const response = await fetch(new URL(path, origin));
  assert(response.ok, path);
  return response.json();
};
function otherHeadlessChrome() {
  // Report PIDs only. Never save unrelated people's full process arguments.
  return execFileSync('ps', ['-ww', '-axo', 'pid=,args='], { encoding: 'utf8' }).split('\n')
    .filter(s => /^\s*\d+\s+\/[^\n]*\b(?:Chrome|Chromium)(?:\s|$)/.test(s)
      && /\s--headless(?:=\S+)?(?:\s|$)/.test(s) && !s.includes(`${output}/chrome-profile-`)
      && !/^\s*\d+\s+\/(?:bin|usr\/bin)\/(?:sh|bash|zsh|fish)\s/.test(s))
    .map(s => +s.trim().split(/\s+/, 1)[0]);
}
function sampleHost() {
  return { at: new Date().toISOString(), loadAverage: loadavg(), otherHeadlessChrome: otherHeadlessChrome() };
}
function info(binary, args) {
  try { return execFileSync(binary, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim(); }
  catch { return null; }
}
const host = {
  platform: process.platform, arch: process.arch, os: info('sw_vers', []),
  cpu: info('sysctl', ['-n', 'machdep.cpu.brand_string']), power: info('pmset', ['-g', 'batt']),
  screenLocked: info('ioreg', ['-n', 'Root', '-d1'])?.match(/CGSSessionScreenIsLocked"=(Yes|No)/)?.[1] ?? null,
};
async function waitForClear(label) {
  const history = [];
  const deadline = performance.now() + 120000;
  for (;;) {
    const sample = sampleHost();
    history.push(sample);
    if (!sample.otherHeadlessChrome.length) return history;
    if (performance.now() >= deadline) {
      await save(join(output, `${label}-host-blocked.json`), history);
      throw Error(`Concurrent headless Chromium: ${sample.otherHeadlessChrome.join(', ')}`);
    }
    await sleep(1100);
  }
}
await mkdir(output, { recursive: false });
const waited = await waitForClear('session');
const browser = await openChrome(chrome, output);
let tracer, traceCategories;

async function ev(expression) {
  const result = await browser.call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  return result.result.value;
}
const call = (object, method, ...args) => ev(`${object}.${method}(${args.map(x => JSON.stringify(x)).join(',')})`);
const r11 = (fn, ...args) => call('r11', fn, ...args);
const r19 = (fn, ...args) => call('r19', fn, ...args);
const mark = name => ev(`performance.mark(${JSON.stringify(name)}).startTime`);

async function shot(path, inspect = true) {
  const { data } = await browser.call('Page.captureScreenshot', {
    format: 'png', fromSurface: true, captureBeyondViewport: false,
  });
  if (path) await writeFile(path, Buffer.from(data, 'base64'));
  return inspect ? r11('inspectImage', data, scene) : undefined;
}
async function undo() {
  for (const type of ['rawKeyDown', 'keyUp']) {
    await browser.call('Input.dispatchKeyEvent', { type, key: 'z', code: 'KeyZ',
      modifiers: process.platform === 'darwin' ? 4 : 2, windowsVirtualKeyCode: 90 });
  }
}
async function click(point) {
  await mouse(browser, 'mouseMoved', point, 'none', 0);
  await mouse(browser, 'mousePressed', point, 'left', 1);
  await mouse(browser, 'mouseReleased', point, 'left', 0);
}

const near = (observed, expected, threshold = 5) => observed?.every((x, i) => Math.abs(x - expected[i]) <= threshold);
const glass = draws => draws.filter(d => d.glass?.rasterized).map(d => d.glass.rect.slice(0, 4));
function verify(data) {
  const { trace, driver, original, displaced, restored, reversal, idle } = data;
  const { r19: detail } = trace;
  const pointers = detail.pointers.filter(p => p.type === 'pointermove' && p.buttons === 1);
  const held = detail.inputs.filter(p => p.type === 'mousemove' && p.buttons === 1);
  assert.equal(driver.dispatch.length, workload.ticks);
  assert.deepEqual(driver.dispatch.at(-1).point.map((x, i) => x - original.dragPoint[i]), workload.dragDelta);
  assert.equal(detail.inputs.filter(p => p.type === 'mousedown' && p.trusted && p.buttons === 1).length, 1);
  assert.equal(detail.inputs.filter(p => p.type === 'mouseup' && p.trusted && !p.buttons).length, 1);
  assert(held.length > 2 && pointers.length > 2 && trace.inputs.every(p => p.trusted));
  assert(detail.inputs.every(p => p.trusted) && detail.pointers.every(p => p.trusted));
  assert.equal(trace.draws.length, detail.draws.length);
  const frames = glass(detail.draws);
  const starting = frames[0], end = frames.at(-1), undone = glass(reversal.draws).at(-1);
  assert(starting && end && undone, 'actual glass shader command missing');
  assert(frames.length > 2 && frames.every((p, i) => i === 0 || p[0] >= frames[i - 1][0] - .01));
  assert(Math.abs(end[0] - starting[0] - workload.dragDelta[0]) < .2, JSON.stringify({ starting, end }));
  assert(near(end.slice(1), starting.slice(1), .1));
  assert(near(undone, starting, .1));
  assert(reversal.inputs.some(p => p.trusted && p.key?.toLowerCase() === 'z'));
  assert.equal(idle.draws.length, 0, 'unexpected idle paint');
  assert(near(original.dragRgb, [80,224,152]) && near(displaced.dragRgb, [16,34,64]) && near(restored.dragRgb, original.dragRgb));
  for (const sample of [original, displaced, restored]) {
    assert.deepEqual(sample.image, [width * deviceScaleFactor, height * deviceScaleFactor]);
    for (const check of sample.checks) assert(near(check.observed, check.rgb), JSON.stringify(check));
  }
  return { starting, end, undone, moves: held.length, pointerMoves: pointers.length };
}

async function trial(mode, ordinal, round) {
  const label = `r${String(round).padStart(2, '0')}-${mode}`;
  const folder = join(output, label);
  await mkdir(folder);
  await r11('load', 'glass-masks');
  await sleep(820);
  const png = name => round === 1 && lane !== 'gpu' ? join(folder, `${name}.png`) : null;
  const original = await shot(png('original'));
  await mouse(browser, 'mouseMoved', original.dragPoint, 'none', 0);
  await sleep(220);
  const hostWait = await waitForClear(label);
  const beforeHost = hostWait.at(-1);
  const clocks = { before: await calibrate(ev) };
  const anchor = await observeAnchor(ev);
  const marks = {};
  if (tracer) await tracer.start(traceCategories);
  if (tracer) marks.start = [`r24:${label}:start`, await mark(`r24:${label}:start`)];
  await r11('begin', `drag-${label}`);
  const driver = await drive(browser, mode, anchor, clocks.before, original.dragPoint, workload);
  await sleep(146); // retain the release draw and compositor trace tail
  const trace = await r11('end');
  let receipt = null;
  if (tracer) {
    marks.end = [`r24:${label}:end`, await mark(`r24:${label}:end`)];
    receipt = await tracer.end(join(folder, 'chromium.json.gz'));
  }
  clocks.after = await calibrate(ev);
  const afterHost = sampleHost();
  // No screenshot or undo is inside the measured or traced drag window.
  if (png('selected')) await shot(png('selected'), false);
  await click([780, 163]);
  await sleep(250);
  const displaced = await shot(png('displaced'));
  await r19('begin', 'undo', { stack: false });
  await undo();
  await sleep(260);
  const reversal = await r19('end');
  const restored = await shot(png('restored'));
  await r19('begin', 'idle', { stack: false });
  await sleep(360);
  const idle = await r19('end');
  const record = { mode, ordinal, round, lane, trace, driver, clocks, anchor, marks, receipt,
    original, displaced, restored, reversal, idle, beforeHost, afterHost, hostWait };
  const path = join(folder, 'record.json');
  await save(path, record); // preserve inputs even if validation fails
  record.checked = verify(record);
  await save(path, record);
  if (afterHost.otherHeadlessChrome.length) return { folder, label, pids: afterHost.otherHeadlessChrome };
  console.log(label, `${record.checked.moves} trusted mousemoves, ${trace.draws.length} bridge submissions, 1 undo, 0 idle`);
  return null;
}

try {
  await browser.call('Page.enable');
  await browser.call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
  const nav = await browser.call('Page.navigate', { url: origin.origin + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText);
  await waitFor(() => ev('window.r11?.ready || window.r11?.error'), 'mount', 60000);
  assert(!await ev('r11.error'), await ev('r11.error'));
  const context = await r11('environment');
  assert(context.canvasKitGpu && /WebGL 2\.0/.test(context.glVersion), JSON.stringify(context));
  assert.deepEqual(context.viewport, workload.viewport);
  assert.deepEqual(context.backing, [width * deviceScaleFactor, height * deviceScaleFactor]);
  const build = await fetchJson('/build-manifest.json');
  const instrument = await fetchJson('/r24-manifest.json');
  const fixtures = await fetchJson('/fixture-hashes.json');
  assert.equal(instrument.lane, lane === 'gpu' ? 'gpu' : 'phase');
  assert.equal(build.wasm_sha256, instrument.r19.releaseStage.engineWasmSha256);
  if (lane === 'trace') {
    tracer = await chromiumTrace(output);
    traceCategories = options.includes('--pilot') ? [...categories, ...pilotCategories] : categories;
    const available = new Set(await tracer.supported());
    // Producers can register after this query. Request the same filter in
    // every trial and verify which events were actually recorded offline.
    await save(join(output, 'categories.json'), { requested: traceCategories,
      advertisedAtMount: traceCategories.filter(x => available.has(x)) });
  }
  await save(join(output, 'environment.json'), { lane, selected, repeats, workload, build, instrument,
    fixtures, context, browser: browser.meta, host, waited, traceCategories });
  // Exercise the same glass shader and trusted drag before collecting any trial.
  await r11('load', 'glass-masks');
  await sleep(820);
  const initial = await shot(null);
  await mouse(browser, 'mouseMoved', initial.dragPoint, 'none', 0);
  const clocks = await calibrate(ev);
  await drive(browser, 'free', await observeAnchor(ev), clocks, initial.dragPoint, workload);
  await sleep(240);
  let ordinal = 0;
  const excluded = [];
  for (let r = 1; r <= repeats; r++) {
    const rotation = (r - 1) % selected.length;
    for (const mode of selected.slice(rotation).concat(selected.slice(0, rotation))) {
      ordinal++;
      for (let attempt = 1; ; attempt++) {
        const overlap = await trial(mode, ordinal, r);
        if (!overlap) break;
        const path = `excluded/${overlap.label}-${attempt}`;
        await mkdir(join(output, 'excluded'), { recursive: true });
        await rename(overlap.folder, join(output, path));
        excluded.push({ path, pids: overlap.pids });
        await save(join(output, 'excluded.json'), excluded);
        console.log('Excluded (overlapping headless process)', path, overlap.pids.join(','));
        assert(attempt < 3, 'Repeated overlap on the shared host');
      }
    }
  }
  await save(join(output, 'complete.json'), { trials: ordinal, repeats, excluded });
} finally {
  tracer?.close();
  await Promise.race([browser.close(), sleep(3500)]);
}
process.exit(0);
