#!/usr/bin/env node
// Same trusted pointer workload and compositor observer for both editors.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import {
  button, clickControl, evaluate, key, move, observe, openScreencast, shot, snapshot,
} from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';
import { board } from './measure.mjs';

const [lane, size, dir, bundleArg, preference = 'motion'] = process.argv.slice(2);
assert(['pen', 'op'].includes(lane) && ['wide', 'narrow'].includes(size) && dir &&
  (lane === 'pen' || bundleArg) && ['motion', 'reduce'].includes(preference),
  'Usage: node replay.mjs pen|op wide|narrow /new-output [/existing-web-bundle] [motion|reduce]');
const ref = lane === 'pen';
const reduced = preference === 'reduce';
const view = size === 'wide' ? wide : narrow;
const out = resolve(dir);
const repo = fileURLToPath(new URL('../../../', import.meta.url));
const fixture = await readFile(join(repo, 'docs/testing/r27-presentation/two-slides.op'));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const zoomLabels = ref ? ['Zoom to 100%', 'Zoom to Fit'] : ['Actual size', 'Fit slide'];
const present = 'Start presentation';
const penOrigin = 'https://app.pen.dev';
const raw = await mkdtemp(join(tmpdir(), 'op-r87-replay-'));
let origin = penOrigin;
let daemon, browser, cast;
let documentBefore, selectionBefore, wasmSha256;

async function service(bundle) {
  const file = join(raw, 'deck.op');
  await writeFile(file, fixture);
  const bin = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/release/op-host-web-server');
  const env = {
    ...process.env,
    OPENPENCIL_WEB_BUNDLE_DIR: bundle,
    OPENPENCIL_CANVASKIT_DIR: join(repo, 'crates/op-host-web/assets/canvaskit'),
  };
  daemon = spawn(bin, ['--serve-web', '--managed', '--port', '0', '--file', file,
    '--config-root', join(raw, 'config')], { cwd: repo, env, stdio: ['pipe', 'pipe', 'inherit'] });
  const { port } = await new Promise((ready, fail) => {
    const lines = createInterface({ input: daemon.stdout });
    const timer = setTimeout(() => fail(Error('managed daemon did not start')), 10000);
    const reject = e => { clearTimeout(timer); fail(e); };
    lines.once('line', line => {
      clearTimeout(timer);
      try { ready(JSON.parse(line)); } catch (e) { reject(e); }
    });
    daemon.once('error', reject);
    daemon.once('exit', code => reject(Error('daemon exited ' + code)));
  });
  assert(port);
  return 'http://127.0.0.1:' + port;
}

async function get(path) {
  const response = await fetch(origin + '/api/mcp/' + path);
  assert(response.ok, path);
  return response.json();
}

const state = () => snapshot(browser);
const find = async label => (await state()).controls.find(c => c.label === label || c.text === label);
const control = label => clickControl(browser, label);
const snap = name => shot(browser, join(out, name + '.png'));
const center = c => [c.rect[0] + c.rect[2] / 2, c.rect[1] + c.rect[3] / 2];

async function draw(tool, x, y, w, h) {
  await control(tool);
  await move(browser, x, y);
  await button(browser, x, y, true);
  for (let i = 1; i <= 12; i++) await move(browser, x + w * i / 12, y + h * i / 12, true);
  await button(browser, x + w, y + h, false);
  await sleep(150);
}

async function pen() {
  await waitFor(() => evaluate(browser, `location.origin==='${penOrigin}' &&
    document.querySelector('canvas') && /Sign In/.test(document.body.innerText) &&
    document.querySelector('[aria-label="Frame"]')!=null`), 'anonymous blank Pen editor', 24000);
  const blank = await state();
  assert(/untitled\.pen/i.test(blank.text) && !blank.controls.some(c => c.role === 'treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',
    { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
  assert.equal((await state()).online, false);
  await draw('Frame', 390, 72, 640, 420);
  await draw('Rectangle', 448, 152, 220, 120);
  await draw('Frame', 390, 530, 640, 420);
  await draw('Rectangle', 752, 725, 220, 120);
  if (!(await find('Slides'))) await control('Sidebar');
  await waitFor(() => find('Slides'), 'Slides tab');
  await control('Slides');
  await sleep(450);
  assert.deepEqual((await state()).controls.filter(c => c.role === 'treeitem').map(c => c.label), ['Frame 1', 'Frame 2']);
  await control('Frame 1');
  if (size === 'narrow') await viewport(browser, view);
}

async function product() {
  await waitFor(() => find(present), 'Present in the CanvasKit file editor', 22000);
  assert((await get('server')).fileBound);
  const modules = await evaluate(browser, "performance.getEntriesByType('resource').map(r=>r.name).filter(n=>n.endsWith('.wasm'))");
  assert(modules.some(url => url.endsWith('/op_host_web_bg.wasm')) && modules.some(url => url.endsWith('/canvaskit.wasm')), modules);
  await control('Rectangle A');
  selectionBefore = await waitFor(async () => {
    const { selectedIds } = await get('selection');
    return selectedIds[0] === 'r27-card-a' && selectedIds;
  }, 'the rectangle remains selected in the editor');
  assert.deepEqual(selectionBefore, ['r27-card-a']);
  documentBefore = (await get('document')).document;
}

async function watch(name, action, expected) {
  const trace = await cast.watch(browser, join(out, name), action, 660);
  assert(trace.events.some(e => e.trusted), name + ': no trusted input');
  if (expected) await waitFor(() => find(expected), name + ': missing ' + expected, 2500);
  await snap(name);
  return trace;
}

async function exercise() {
  await sleep(650);
  const before = await state();
  assert.deepEqual(before.viewport, view);
  assert(before.color && before.reduced === reduced && before.zoom === 1);
  if (ref) assert.equal(before.online, false);
  await snap('editor-before');
  cast = await openScreencast(raw, origin);
  await watch('enter', () => control(present), zoomLabels[0]);
  // The anonymous editor can choose a different opening board when the
  // rails are visible. Use public navigation to start every sample on A.
  const pose = name => board(join(out, name + '.png'), view);
  if ((await pose('enter'))?.slide === 'B') {
    await watch('position-a', () => key(browser, 'ArrowRight'), zoomLabels[0]);
    assert.equal((await pose('position-a'))?.slide, 'A');
  } else {
    assert.equal((await pose('enter'))?.slide, 'A');
  }
  const zoomPoint = center(await find(zoomLabels[0]));
  await move(browser, ...zoomPoint);
  const clickZoom = async () => {
    await button(browser, ...zoomPoint, true);
    await button(browser, ...zoomPoint, false);
  };
  const need = async target => {
    const control = await find(zoomLabels[target]);
    assert(control, zoomLabels[target]);
    const point = center(control);
    assert(point.every((coord, i) => Math.abs(coord - zoomPoint[i]) < 1), 'zoom control moved');
  };
  const toggle = async (name, start, interruptMs) => {
    await need(start);
    return watch(name, async () => {
      await clickZoom();
      if (interruptMs !== undefined) {
        await sleep(interruptMs);
        await clickZoom();
      }
    }, zoomLabels[interruptMs === undefined ? 1 - start : start]);
  };

  for (let i = 1; i <= (reduced ? 2 : 4); ++i) {
    await toggle('to-actual-' + i, 0);
    await toggle('to-fit-' + i, 1);
  }
  if (!reduced) {
    for (const t of [72, 146, 230]) await toggle('reverse-to-fit-' + t, 0, t);
    await toggle('actual-before-reversals', 0);
    for (const t of [72, 146, 230]) await toggle('reverse-to-actual-' + t, 1, t);
    await toggle('fit-before-navigation', 1);
    await watch('page-mid-to-actual', async () => {
      await clickZoom();
      await sleep(146);
      await key(browser, 'ArrowRight');
    }, zoomLabels[1]);
    await watch('page-mid-to-fit', async () => {
      await clickZoom();
      await sleep(146);
      await key(browser, 'ArrowLeft');
    }, zoomLabels[0]);
    assert.equal((await pose('page-mid-to-actual'))?.slide, 'B');
    assert.equal((await pose('page-mid-to-fit'))?.slide, 'A');
  } else {
    await watch('page-right-reduced', () => key(browser, 'ArrowRight'), zoomLabels[0]);
    await watch('page-left-reduced', () => key(browser, 'ArrowLeft'), zoomLabels[0]);
  }
  await need(0);
  await watch('escape-mid-zoom', async () => {
    await clickZoom();
    await sleep(103);
    await key(browser, 'Escape');
  }, present);
  const after = await state();
  assert(!after.controls.some(c => zoomLabels.includes(c.label)));
  if (ref) assert.equal(after.online, false);
  else {
    assert.deepEqual((await get('document')).document, documentBefore);
    assert.deepEqual((await get('selection')).selectedIds, selectionBefore);
    assert.deepEqual(await readFile(join(raw, 'deck.op')), fixture);
  }
  await json(out, 'environment.json', {
    lane, view, reduced, zoomPoint, beforeFocus: before.focus, returnedFocus: after.focus,
    browser: browser.meta.version.product, webgl: browser.meta.gpu.devices,
    offline: ref ? !after.online : null, wasmSha256: wasmSha256 ?? null,
    originalDocumentSha256: hash(fixture), selectionBefore: selectionBefore ?? null,
  });
}

await mkdir(out);
try {
  if (!ref) {
    const bundle = await realpath(bundleArg);
    wasmSha256 = hash(await readFile(join(bundle, 'op_host_web_bg.wasm')));
    origin = await service(bundle);
  }
  browser = await openChrome(chrome, raw);
  await browser.call('Page.enable');
  await viewport(browser, ref ? wide : view);
  await media(browser, reduced);
  const nav = await browser.call('Page.navigate', { url: origin + (ref ? '/' : '/?theme=dark&locale=en-US') });
  assert(!nav.errorText, nav.errorText);
  // Page navigation is asynchronous. Wait for the intended document before installing the observer.
  await waitFor(() => evaluate(browser, `location.origin===${JSON.stringify(origin)} && document.readyState!=='loading'`),
    'replay document');
  await observe(browser);
  await (ref ? pen() : product());
  await exercise();
} catch (error) {
  await json(out, 'failed.json', { error: String(error), state: await state().catch(() => null) });
  if (browser) await snap('failed').catch(() => {});
  throw error;
} finally {
  cast?.close();
  if (browser) await Promise.race([browser.close(), sleep(3500)]);
  if (daemon && daemon.exitCode === null) {
    const done = new Promise(ready => daemon.once('exit', ready));
    daemon.kill();
    await Promise.race([done, sleep(1500)]);
  }
  await rm(raw, { recursive: true, force: true, maxRetries: 3 });
}
