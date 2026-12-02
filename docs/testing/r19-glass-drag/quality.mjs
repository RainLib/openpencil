#!/usr/bin/env node
// Separate readback lane. Never combine this with the throughput distribution.
import assert from 'node:assert/strict';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';

const [url, dir, option] = process.argv.slice(2);
const origin = new URL(url);
assert.equal(origin.hostname, '127.0.0.1');
const output = resolve(dir);
const workload = JSON.parse(await readFile(new URL('../r11-render-performance/workload.json', import.meta.url)));
const scene = workload.scenes['glass-masks'];
const [width, height, deviceScaleFactor] = workload.viewport;
const n = option === '--smoke' ? 30 : workload.ticks;
const repeats = option === '--smoke' ? 1 : workload.repetitions;
const localChrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
await mkdir(output, { recursive: true });
const browser = await openChrome(process.env.R11_CHROME ?? localChrome, output);
const cdp = (method, params) => browser.call(method, params);
async function ev(expression) {
  const answer = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (answer.exceptionDetails) throw Error(answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text);
  return answer.result.value;
}
const args = values => values.map(v => JSON.stringify(v)).join(',');
const r11 = (fn, ...values) => ev(`r11.${fn}(${args(values)})`);
const r19 = (fn, ...values) => ev(`r19.${fn}(${args(values)})`);
const save = (path, d) => writeFile(path, JSON.stringify(d, null, 2) + '\n');

function mouse(type, [x, y], button, buttons) {
  return cdp('Input.dispatchMouseEvent', { type, x, y, button, buttons,
    clickCount: type === 'mouseMoved' ? 0 : 1 });
}
async function click(p) {
  await mouse('mouseMoved', p, 'none', 0);
  await mouse('mousePressed', p, 'left', 1);
  await mouse('mouseReleased', p, 'left', 0);
}
async function undo() {
  const modifiers = process.platform === 'darwin' ? 4 : 2;
  for (const type of ['rawKeyDown', 'keyUp']) {
    await cdp('Input.dispatchKeyEvent', { type, modifiers, key: 'z', code: 'KeyZ', windowsVirtualKeyCode: 90 });
  }
}
async function shot(folder, name, points = null) {
  const { data } = await cdp('Page.captureScreenshot', { format: 'png', fromSurface: true });
  await writeFile(join(folder, name + '.png'), Buffer.from(data, 'base64'));
  if (points) return r11('pixelsFromImage', data, points);
  return r11('inspectImage', data, scene);
}
const near = (p, q, eps = 5) => p?.every((c, i) => Math.abs(c - q[i]) <= eps);
function confirm(probes) {
  for (const d of probes.checks) assert(near(d.observed, d.rgb), JSON.stringify(d));
}
function cmdXs(trace) {
  return trace.draws.filter(p => p.glass?.rasterized).map(p => p.glass.rect[0]);
}
async function drag(start) {
  const delta = workload.dragDelta;
  await mouse('mousePressed', start, 'left', 1);
  const offset = performance.now();
  const receipts = [];
  for (let i = 1; i <= n; ++i) {
    const remaining = offset + i * (1000 / workload.hz) - performance.now();
    if (remaining > 0) await sleep(remaining);
    const next = start.map((v, axis) => v + i * delta[axis] / n);
    receipts.push(mouse('mouseMoved', next, 'none', 1));
  }
  await Promise.all(receipts);
  await mouse('mouseReleased', start.map((v, axis) => v + delta[axis]), 'left', 0);
}
async function trial(rep) {
  const folder = join(output, `trial-${rep}`);
  await mkdir(folder);
  await r11('load', 'glass-masks');
  await sleep(840);
  const original = await shot(folder, 'original');
  const point = (x, y) => [original.origin[0] + x * original.scale, original.origin[1] + y * original.scale];
  // The first point is over the vector on the LEFT of its borrowed image.
  // Leaving that point reveals the original material; the second is R11's
  // established late witness where the borrowed image disappears.
  const points = [point(158, 217.5), point(196, 219)];
  const initialPixels = await shot(folder, 'pixel-probes', points);
  await mouse('mouseMoved', original.dragPoint, 'none', 0);
  await sleep(220);
  await r19('begin', 'drag-readback', { points, stack: false });
  await drag(original.dragPoint);
  await sleep(140);
  const trace = await r19('end');
  await shot(folder, 'selected-endpoint', points);
  await click([780, 163]);
  await sleep(320);
  const displaced = await shot(folder, 'displaced');
  await r19('begin', 'undo', { stack: false });
  await undo();
  await sleep(420);
  const reversal = await r19('end');
  const restored = await shot(folder, 'restored');
  await r19('begin', 'idle', { stack: false });
  await sleep(360);
  const idle = await r19('end');
  const originalX = cmdXs(trace)[0], finalX = cmdXs(trace).at(-1), undoX = cmdXs(reversal).at(-1);
  await save(join(folder, 'trace.json'), { trace, reversal, idle, original, displaced, restored,
    points, initialPixels, originalX, finalX, undoX });
  assert(trace.inputs.filter(e => e.buttons === 1).every(e => e.trusted));
  assert(Number.isFinite(originalX) && Math.abs(finalX - originalX - workload.dragDelta[0]) < 1,
    JSON.stringify({ originalX, finalX }));
  assert(Math.abs(undoX-originalX) < 0.1 && reversal.inputs.some(e => e.trusted && e.key?.toLowerCase() === 'z'),
    JSON.stringify({ originalX, undoX }));
  assert(near(original.dragRgb, [80, 224, 152]) && near(displaced.dragRgb, [16, 34, 64])
    && near(restored.dragRgb, original.dragRgb));
  [original, displaced, restored].forEach(confirm);
  assert.equal(idle.draws.length, 0, 'idle scheduled paint with no input');
  console.log('trial', rep, originalX, '→', finalX, '→', undoX, 'and sampled effects held');
}

try {
  await cdp('Page.enable');
  await cdp('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
  const nav = await cdp('Page.navigate', { url: origin.origin + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText);
  await waitFor(() => ev('window.r11?.ready || window.r11?.error'), 'mount', 60000);
  assert(!await ev('r11.error'), await ev('r11.error'));
  const context = await r11('environment');
  assert.deepEqual(context.viewport, workload.viewport);
  assert(context.canvasKitGpu && context.glVersion);
  const build = await (await fetch(new URL('/build-manifest.json', origin))).json();
  const probe = await (await fetch(new URL('/r19-manifest.json', origin))).json();
  await save(join(output, 'environment.json'), { context, build, probe, chrome: browser.meta.version });
  for (let rep = 1; rep <= repeats; ++rep) await trial(rep);
  await save(join(output, 'complete.json'), { repeats, n });
} finally {
  await Promise.race([browser.close(), sleep(3500)]);
}
process.exit(0);
