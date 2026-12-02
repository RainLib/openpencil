#!/usr/bin/env node
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';

const [url, dest, ...flags] = process.argv.slice(2);
const origin = new URL(url);
assert(origin.protocol === 'http:' && origin.hostname === '127.0.0.1',
  'Use a test-owned loopback product stage');
const output = resolve(dest);
const onlyPlay = flags.includes('--play-only');
const onlyDeck = flags.includes('--deck-only');
const repeats = flags.includes('--one') ? 1 : 3;
const shotEveryPhase = !flags.includes('--no-screenshots');
const executable = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
await mkdir(output, { recursive: true });
const browser = await openChrome(executable, output);
const cdp = (method, args) => browser.call(method, args);
const json = async path => (await fetch(new URL(path, origin))).json();
const save = (file, result) => writeFile(file, JSON.stringify(result, null, 2) + '\n');
let symbols, attrib;
const args = list => list.map(v => JSON.stringify(v)).join(',');
const sample = {
  bg: [503, 244], aShader: [649, 271], aNear: [565, 357.5], aFar: [675, 357.5],
  bMask: [649, 395], bound: [771, 438.5], local: [771, 486.5],
};
const play = [1264, 26], restart = [1240, 1003], route = [649, 557], exit = [26, 1003];
const closeEnough = (actual, expected, max = 3) => actual?.every((v, i) => Math.abs(v-expected[i]) <= max);
const expected = {
  a: [242, 246, 251], aLast: [235, 87, 128], aReduced: [56, 178, 128], navy: [23, 50, 79],
  b: [250, 246, 239], bLast: [230, 82, 204], bReduced: [46, 173, 204],
};

async function evaluate(expression) {
  const ret = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (ret.exceptionDetails) throw new Error(ret.exceptionDetails.exception?.description ?? ret.exceptionDetails.text);
  return ret.result.value;
}
const r15 = (name, ...parameters) => evaluate(`r15.${name}(${args(parameters)})`);
const r11 = (name, ...parameters) => evaluate(`r11.${name}(${args(parameters)})`);
const knowing = (label, present = true) => waitFor(async () =>
  (await r15('state')).controls.includes(label) === present, `${label} did not become ${present}`);
const pointer = (type, [x, y], other) => cdp('Input.dispatchMouseEvent', { type, x, y, ...other });
async function click(point) {
  await pointer('mouseMoved', point, { button: 'none', buttons: 0 });
  await pointer('mousePressed', point, { button: 'left', buttons: 1, clickCount: 1 });
  await pointer('mouseReleased', point, { button: 'left', buttons: 0, clickCount: 1 });
}
async function key(keyValue, modifiers = 0) {
  const [code, windowsVirtualKeyCode] = {
    Escape: ['Escape', 27], ArrowRight: ['ArrowRight', 39], z: ['KeyZ', 90], '0': ['Digit0', 48],
  }[keyValue];
  for (const type of ['rawKeyDown', 'keyUp']) {
    await cdp('Input.dispatchKeyEvent', { type, key: keyValue, code, windowsVirtualKeyCode, modifiers });
  }
}
async function shot(dir, label, pixels = {}, color = null) {
  const { data } = await cdp('Page.captureScreenshot', { format: 'png', fromSurface: true });
  if (shotEveryPhase) await writeFile(join(dir, label + '.png'), Buffer.from(data, 'base64'));
  const vals = await r11('pixelsFromImage', data, Object.values(pixels));
  return {
    pixels: Object.fromEntries(Object.keys(pixels).map((name, i) => [name, vals[i]])),
    bounds: color ? await r15('bounds', data, color) : undefined,
    state: await r15('state'),
  };
}
function routes(trace) {
  const labels = stack => stack == null ? [] : trace.stacks[stack].flatMap(([i, pc]) =>
    symbols[i] === undefined ? [] : [[symbols[i], pc]]);
  if (attrib) for (const d of trace.submits) {
    const from = labels(d.stack);
    d.owner = from.some(([s]) => s.includes('preview_pump::')) ? 'direct-preview-pump'
      : from.some(([s]) => s.includes('repaint_coalescer::schedule_frame')) ? 'repaint-coalescer'
        : d.raf ? 'other-raf' : 'outside-raf';
    d.path = from;
    d.scheduledPath = labels(d.raf?.from);
  }
  return trace;
}
async function phase(dir, name, ms, action, pixels = {}, color = null, tailMs = 0) {
  await r15('start', name, attrib);
  await action?.();
  await sleep(ms);
  // Keep the nominal R11 phase length. Separately record a short continuous
  // tail because the first solo frame can land just after that window.
  const cut = tailMs ? await evaluate('performance.now()') : null;
  if (tailMs) await sleep(tailMs);
  const trace = routes(await r15('stop'));
  let tail = null;
  if (cut !== null) {
    tail = { start: cut, end: trace.ended, submits: trace.submits.filter(d => d.end > cut),
      raf: trace.raf.filter(d => d.entered > cut) };
    trace.submits = trace.submits.filter(d => d.end <= cut);
    trace.raf = trace.raf.filter(d => d.entered <= cut);
    trace.ended = cut;
  }
  const result = { waitMs: ms, trace, tail, ...await shot(dir, name, pixels, color) };
  await save(join(dir, name + '.json'), result);
  assert(trace.events.filter(e => e.type !== 'drop').every(e => e.trusted), name + ' had untrusted interaction');
  const received = new Set(trace.submits.flatMap(d => d.raf ? [d.raf.time] : []));
  console.log(name, trace.submits.length, 'submits', trace.raf.length, 'observed rAF;',
    received.size, 'rAF timestamps with submits');
  return result;
}
const hasClock = (frame, page) => frame.shader.some(call => call.screen === page);
const clock = (trace, which) => trace.submits.flatMap(d => d.shader.filter(c => c.screen === which).map(c => c.time));

async function reset(name) {
  await r11('load', name);
  await sleep(620);
}
async function openPlay() {
  await reset('routed');
  await click(play);
  await knowing('Exit preview');
  await sleep(1600);
}
async function closePlay() {
  await click(exit);
  await knowing('Exit preview', false);
}
async function warmup() {
  const dir = join(output, 'warmup');
  await mkdir(dir);
  await openPlay();
  const end = await shot(dir, 'a-before-replay', sample);
  assert(closeEnough(end.pixels.aShader, expected.aLast), JSON.stringify(end));
  await click(restart);
  await sleep(75);
  const replayed = await shot(dir, 'a-replay-active', sample);
  assert(!closeEnough(replayed.pixels.aShader, expected.aLast, 20), JSON.stringify(replayed));
  assert(closeEnough(replayed.pixels.aNear, expected.navy), JSON.stringify(replayed));
  await sleep(820);
  await click(route);
  await sleep(350);
  const blended = await shot(dir, 'b-fade-active', sample);
  await sleep(1100);
  const b = await shot(dir, 'b-settled', sample);
  assert(!closeEnough(blended.pixels.bMask, b.pixels.bMask, 20), JSON.stringify(blended));
  assert(closeEnough(b.pixels.bMask, expected.bLast), JSON.stringify(b));
  await click(route);
  await sleep(875);
  await closePlay();
  await sleep(340);
  await save(join(dir, 'pixels.json'), { end, replayed, blended, b });
}

async function trial(rep) {
  const dir = join(output, 'trial-' + rep);
  await mkdir(dir);
  await openPlay();
  const before = await shot(dir, 'a-before', sample);
  const replayed = await phase(dir, 'a-replay', 820, () => click(restart), sample);
  const aTime = clock(replayed.trace, 'A');
  assert(Math.min(...aTime) <= 0.06 && aTime.at(-1) >= 0.79, JSON.stringify(aTime));
  assert(closeEnough(replayed.pixels.aShader, expected.aLast) && closeEnough(replayed.pixels.aFar, expected.navy)
    && closeEnough(replayed.pixels.aNear, expected.a), JSON.stringify(replayed.pixels));
  await click([757, 438.5]);
  await click([757, 486.5]);
  await sleep(140);
  const toggled = await shot(dir, 'a-toggles-on', sample);
  assert(!closeEnough(toggled.pixels.bound, before.pixels.bound) && !closeEnough(toggled.pixels.local, before.pixels.local),
    JSON.stringify({ before: before.pixels, toggled: toggled.pixels }));
  const forward = await phase(dir, 'a-to-b', 820, () => click(route), sample, null, 90);
  assert(forward.trace.submits.some(d => hasClock(d, 'A') && hasClock(d, 'B')), 'no actual transition composite');
  const firstSolo = [...forward.trace.submits, ...forward.tail.submits]
    .find(d => hasClock(d, 'B') && !hasClock(d, 'A'));
  assert(firstSolo && closeEnough(forward.pixels.bg, expected.b) &&
    closeEnough(forward.pixels.bMask, expected.bLast), 'A→B did not produce a terminal frame');
  const b = await phase(dir, 'b-settled', 1400, null, sample);
  assert(closeEnough(b.pixels.bg, expected.b) && closeEnough(b.pixels.bMask, expected.bLast), JSON.stringify(b.pixels));
  assert(b.trace.submits.every(d => hasClock(d, 'B') && !hasClock(d, 'A')), 'outgoing frame survived into steady B');
  const returned = await phase(dir, 'b-to-a', 950, () => click(route), sample);
  assert(closeEnough(returned.pixels.bg, expected.a) && closeEnough(returned.pixels.aShader, expected.aLast),
    JSON.stringify(returned.pixels));
  assert(closeEnough(returned.pixels.bound, toggled.pixels.bound) && closeEnough(returned.pixels.local, before.pixels.local),
    JSON.stringify({ before: before.pixels, toggled: toggled.pixels, returned: returned.pixels }));
  const closed = await phase(dir, 'exit-preview', 450, () => click(exit), sample);
  assert(!closed.state.controls.includes('Exit preview') && !closed.state.fullscreen);
  const idle = await phase(dir, 'closed-idle', 280, null);
  assert.equal(idle.trace.submits.length, 0, 'a paint loop survived Play close');
  await save(join(dir, 'state-proof.json'), { before, toggled, returned: returned.pixels });
}

async function reducedMotion() {
  const dir = join(output, 'reduced');
  await mkdir(dir);
  await cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  await openPlay();
  const a = await shot(dir, 'a-poster', sample);
  assert(a.state.reduced && closeEnough(a.pixels.aShader, expected.aReduced), JSON.stringify(a));
  const aReplay = await phase(dir, 'replay-reduced', 420, () => click(restart), sample);
  assert(aReplay.trace.submits.length > 0, 'no repaint from reduced replay');
  assert(clock(aReplay.trace, 'A').every(t => t === 0), 'reduced replay advanced SkSL');
  assert(closeEnough(aReplay.pixels.aShader, expected.aReduced));
  const b = await phase(dir, 'b-reduced', 420, () => click(route), sample);
  assert(closeEnough(b.pixels.bg, expected.b) && closeEnough(b.pixels.bMask, expected.bReduced), JSON.stringify(b));
  assert(clock(b.trace, 'B').some(t => t === 0) && clock(b.trace, 'B').every(t => t === 0));
  assert(!b.trace.submits.some(d => hasClock(d, 'A') && hasClock(d, 'B')), 'reduced mode faded');
  const idle = await phase(dir, 'b-reduced-idle', 300, null);
  assert.equal(idle.trace.submits.length, 0, 'reduced motion did not idle');
  await closePlay();
  await cdp('Emulation.setEmulatedMedia', { features: [] });
  await sleep(500);
}

async function deck() {
  const dir = join(output, 'deck');
  await mkdir(dir);
  // The placement and exit are also tested through the Orca window, since a
  // headless browser may reject a genuine requestFullscreen user gesture.
  await cdp('Emulation.setFocusEmulationEnabled', { enabled: true });
  await reset('vector');
  await click([272, 77]);
  await click([70, 180]);
  const empty = await shot(dir, 'second-document-page');
  await click([70, 148]);
  await click([110, 275]);
  await click([300, 77]);
  await sleep(450);
  const before = await shot(dir, 'editor-before', {}, [204, 204, 204]);
  assert(before.bounds && before.bounds[4] > 5000, JSON.stringify(before));
  const one = await phase(dir, 'deck-enter', 310, () => click(play), {}, [255, 255, 255]);
  assert(one.bounds?.[4] > 1000000 && one.state.controls.includes('Exit presentation'), JSON.stringify(one.state));
  const two = await phase(dir, 'deck-next', 220, () => key('ArrowRight'), {}, [40, 55, 94]);
  assert(two.bounds?.[4] > 1000000, 'keyboard did not advance to slide 2');
  const back = await phase(dir, 'deck-prev', 220, () => click(restart), {}, [255, 255, 255]);
  assert.deepEqual(back.bounds, one.bounds, 'mouse Prev did not return to the first slide');
  const fullscreen = await phase(dir, 'deck-fullscreen', 270, () => click([1272, 26]), {}, [255, 255, 255]);
  if (fullscreen.state.fullscreen) {
    assert(fullscreen.state.controls.includes('Exit fullscreen'));
    const fullQuiet = await phase(dir, 'deck-fullscreen-idle', 280, null);
    assert.equal(fullQuiet.trace.submits.length, 0, 'static fullscreen deck kept painting');
  } else {
    console.log('headless did not grant fullscreen; run fullscreen-orca.py');
  }
  const returned = await phase(dir, 'deck-escape', 450, () => key('Escape'), {}, [204, 204, 204]);
  assert(!returned.state.fullscreen && !returned.state.controls.includes('Exit presentation'));
  assert.deepEqual(returned.bounds, before.bounds);
  assert.deepEqual(returned.state.pressed, before.state.pressed);
  const nudged = await phase(dir, 'editor-nudge', 250, () => key('ArrowRight'), {}, [204, 204, 204]);
  assert.notDeepEqual(nudged.bounds, before.bounds);
  const undone = await phase(dir, 'editor-undo', 250, () => key('z', 4), {}, [204, 204, 204]);
  assert.deepEqual(undone.bounds, before.bounds);
  const reopened = await phase(dir, 'deck-reopen', 270, () => click(play), {}, [255, 255, 255]);
  assert.deepEqual(reopened.bounds, one.bounds);
  const exited = await phase(dir, 'deck-close', 340, () => click([26, 26]), {}, [204, 204, 204]);
  assert.deepEqual(exited.bounds, before.bounds);
  const quiet = await phase(dir, 'deck-closed-idle', 280, null);
  assert.equal(quiet.trace.submits.length, 0, 'closed presentation kept painting');
  await save(join(dir, 'editor-state.json'), { empty, before, returned, nudged, undone, didFullscreen: fullscreen.state.fullscreen });
}

try {
  await cdp('Page.enable');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1298, height: 1029, deviceScaleFactor: 2, mobile: false });
  const nav = await cdp('Page.navigate', { url: origin.origin + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate('window.r11?.error || window.r11?.ready'), 'CanvasKit mount did not finish', 60000);
  assert(!await evaluate('window.r11.error'), await evaluate('window.r11.error'));
  const page = await r11('environment');
  assert.deepEqual(page.viewport, [1298, 1029, 2]);
  assert.deepEqual(page.backing, [2596, 2058]);
  assert(page.canvasKitGpu && page.glVersion, 'expected CanvasKit GPU context');
  const [build, stage, hashes, names] = await Promise.all([
    json('/build-manifest.json'), json('/r15-manifest.json'), json('/fixture-hashes.json'),
    fetch(new URL('/r15-symbols.json', origin)).then(response => response.text()),
  ]);
  symbols = JSON.parse(names);
  await writeFile(join(output, 'symbols.json'), names);
  attrib = stage.variant === 'release-with-names';
  const host = process.platform === 'darwin' ? execFileSync('sw_vers', { encoding: 'utf8' }).trim() : process.platform;
  await save(join(output, 'environment.json'), { host, page, build, stage, hashes, browser: browser.meta, repeats });
  if (!onlyDeck) {
    await warmup();
    for (let rep = 1; rep <= repeats; ++rep) await trial(rep);
  }
  if (!onlyPlay) {
    await reducedMotion();
    await deck();
  }
  await save(join(output, 'passed.json'), { repeats, onlyPlay, onlyDeck, attrib });
} finally {
  // Chrome may close the renderer before the Node WebSocket finishes its
  // closing handshake. All observations are already written at this point.
  await Promise.race([browser.close(), sleep(3500)]);
}
process.exit(0);
