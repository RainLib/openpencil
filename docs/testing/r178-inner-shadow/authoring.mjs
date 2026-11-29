#!/usr/bin/env node
// Trusted Chrome input against a generated, file-backed document and a private daemon.
// Run both lanes in a new output directory. The old bundle is expected to fail this same gate.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {isDeepStrictEqual} from 'node:util';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {effectCard, exerciseTypes, LAYER} from './authoring-types.mjs';
import {blendCard, exerciseBlend} from './authoring-blend.mjs';

const DPR = 2;
const PAGE_ID = 'r183-blank';
const EFFECT = 'Inner Shadow';
const DOC = '/api/mcp/document';
const SAVE = '/api/file/save';
const WASM = 'op_host_web_bg.wasm';
const FIELD = ['Color', 'Opacity', 'Offset X', 'Offset Y', 'Blur'];
const edits = [
  {slot: 2, token: '-8.5', patch: {offsetX: -8.5}, finish: 'Enter'},
  {slot: 3, token: '-14', patch: {offsetY: -14}, finish: 'outside'},
  {slot: 4, token: '9', patch: {blur: 9}, finish: 'Enter'},
  {slot: 0, token: 'FF3030', patch: {color: '#FF303040'}, finish: 'Enter'},
  {slot: 1, token: '75', patch: {color: '#FF3030BF'}, finish: 'Enter'},
];
const defaults = {type: 'shadow', inner: true, offsetX: 0, offsetY: 4, blur: 4, spread: 0, color: '#00000040'};
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const png = (dir, name, image) => writeFile(join(dir, name + '.png'), Buffer.from(image, 'base64'));
const center = ({box: [x0, y0, x1, y1]}) => [(x0 + x1) / 2, (y0 + y1) / 2];
const xywh = ([x0, y0, x1, y1]) => [x0, y0, x1 - x0, y1 - y0];
const contains = ([x0, y0, x1, y1], [x, y], gap = 0) =>
  x >= x0 - gap && y >= y0 - gap && x < x1 + gap && y < y1 + gap;
const annotate = (run, stage) => { run.stage = stage; };

function readControls() {
  const bounds = el => (el.dataset.opBounds ?? '').split(',').map(Number);
  return Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'), e => ({
    id: e.dataset.opA11yId, box: bounds(e), role: e.getAttribute('role'), label: e.getAttribute('aria-label'),
    parent: e.parentElement?.dataset.opA11yId, expanded: e.getAttribute('aria-expanded'),
    pressed: e.getAttribute('aria-pressed'), selected: e.getAttribute('aria-selected'),
    // This version of the web mirror can expose a textbox's value as its name.
    value: e.getAttribute('aria-valuetext') ?? e.getAttribute('aria-description') ?? e.getAttribute('aria-label'),
  })).filter(e => e.box.length === 4 && e.box.every(Number.isFinite) && e.box[2] > e.box[0] && e.box[3] > e.box[1]);
}

function observeTrustedInputs() {
  window.r183Trusted = [];
  for (const type of ['pointerdown', 'keydown', 'beforeinput']) {
    document.addEventListener(type, e => {
      if (!e.isTrusted) return;
      window.r183Trusted.push(type === 'pointerdown'
        ? {type, point: [e.clientX, e.clientY]}
        : {type, key: e.key ?? null, data: e.data ?? null, target: e.target.id});
    }, true);
  }
}

async function httpDocument(base) {
  const response = await fetch(base + DOC, {cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(4000)});
  assert.equal(response.status, 200, 'real daemon document endpoint');
  const {document} = await response.json();
  assert(document, 'daemon returned an actual document');
  return document;
}

function projection(document) {
  assert.deepEqual(document.pages?.map(p => p.id), [PAGE_ID], 'one unchanged scratch page');
  const nodes = document.pages[0].children;
  assert(Array.isArray(nodes), 'page has a children array');
  return nodes.map(({effects, ...shape}) => ({shape, effects: effects ?? []}));
}

async function responseBody(b, url, {since = 0, method = 'GET', binary = false} = {}) {
  const events = () => b.events.slice(since);
  const {params: {response, requestId}} = await until(() => events().find(e =>
    e.method === 'Network.responseReceived' && e.params.response.url === url
    && events().some(r => r.method === 'Network.requestWillBeSent' && r.params.requestId === e.params.requestId
      && r.params.request.method === method && r.params.request.url === url)),
  method + ' ' + new URL(url).pathname + ' browser response', 18000);
  assert.equal(response.status, 200, method + ' ' + new URL(url).pathname + ' status');
  assert(!response.fromDiskCache && !response.fromServiceWorker, 'live daemon response');
  await until(() => events().some(e => e.method === 'Network.loadingFinished' && e.params.requestId === requestId),
    new URL(url).pathname + ' transfer completed', 15000);
  const body = await b.cdp('Network.getResponseBody', {requestId});
  if (binary) assert.equal(body.base64Encoded, true, 'lossless binary body from Chrome');
  return Buffer.from(body.body, body.base64Encoded ? 'base64' : 'utf8');
}

async function privateBrowser({bundle, fixture, viewport, dir, wasm, run, phase}, work) {
  await withDaemon(bundle, false, (base, file) => withChrome(async b => {
    assert.equal(new URL(base).hostname, '127.0.0.1');
    await b.size(...viewport);
    await b.cdp('Network.enable', {maxTotalBufferSize: 128 * 1024 ** 2, maxResourceBufferSize: 64 * 1024 ** 2});
    await b.cdp('Network.setCacheDisabled', {cacheDisabled: true});
    await b.cdp('Runtime.enable');
    await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
    const boot = localBoot(base);
    const net = await guardNetwork(b, (url, method) => boot(url, method)
      || (url.origin === base && method === 'POST' && [DOC, SAVE].includes(url.pathname)));
    await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source: '(' + observeTrustedInputs + ')()'});
    try {
      annotate(run, phase + ':boot');
      await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
      const bytes = await responseBody(b, base + '/pkg/' + WASM, {binary: true});
      assert.equal(sha(bytes), wasm, 'exact bytes Chrome consumed, not a second HTTP fetch');
      run.browsers[phase] = {wasmSha256: sha(bytes), wasmBytes: bytes.length};
      assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'), viewport);
      const dom = () => b.js('(' + readControls + ')()');
      const lookup = async f => (await dom()).find(f);
      const find = (f, name) => until(() => lookup(f), name, 12000);
      const id = (value, name) => find(e => e.id === value, name);
      const click = async el => {
        const point = center(el);
        assert(contains([0, 0, ...viewport.slice(0, 2)], point), 'click within CSS viewport');
        await b.click(point);
      };
      await id('4000', 'mounted editor canvas');
      await id('43540', 'mounted editor File menu');
      const loaded = JSON.parse(await responseBody(b, base + DOC));
      assert.deepEqual(loaded.document.pages.map(p => p.id), [PAGE_ID], 'initial pull delivered this fixture to Chrome');
      await b.stable();
      await work({b, base, file, dom, lookup, find, id, click, dir, viewport, run});
    } catch (error) {
      // Negative runs retain actual evidence, but never acquire a passing receipt.
      await b.shot().then(data => png(dir, phase + '-failed', data)).catch(() => {});
      const exceptions = b.events.filter(e => e.method === 'Runtime.exceptionThrown');
      if (exceptions.length && run.browsers[phase]) {
        run.browsers[phase].exceptionCount = exceptions.length;
      }
      throw error;
    } finally {
      const {delivered, blocked} = net.result();
      assert(delivered.every(([,origin]) => origin === base), 'all admitted requests stayed on this daemon');
      const http = b.events.filter(e => e.method === 'Network.responseReceived')
        .map(e => new URL(e.params.response.url)).filter(url => /^https?:$/.test(url.protocol));
      assert(http.every(url => url.origin === base), 'no outbound page HTTP responses');
      if (run.browsers[phase]) run.browsers[phase].network = {
        localAdmitted: delivered.length, localResponses: http.length, outboundDelivered: 0,
        outboundAttemptsBlocked: blocked.filter(([,origin]) => origin !== base && origin !== 'null').length,
      };
    }
  }), fixture);
}

function controls(ui) {
  const {b, lookup, find, id, click, dom} = ui;
  const button = (e, label) => e.role === 'button' && e.label === label;
  const title = e => e.role === 'dialog' && e.label === EFFECT;
  const row = e => button(e, EFFECT) && e.expanded !== null;
  const eye = visible => find(e => button(e, EFFECT) && e.pressed === String(visible), 'Inner Shadow eye: ' + visible);
  const plus = e => button(e, 'Effects +');
  const close = async () => {
    await until(async () => !await lookup(title), 'floating detail dismissed');
  };
  const panel = async values => until(async () => {
    const all = await dom();
    const dialog = all.find(title);
    if (!dialog) return false;
    const fields = all.filter(e => e.parent === dialog.id && e.role === 'textbox')
      .sort((a, z) => a.box[1] - z.box[1] || a.box[0] - z.box[0]);
    return fields.length === 5 && (!values || isDeepStrictEqual(fields.map(e => e.value), values))
      && {dialog, fields};
  }, 'Inner Shadow title and five live fields' + (values ? ': ' + values.join('/') : ''), 4500);
  const sidebar = async shouldOpen => {
    const toggle = await id('1022', 'left sidebar toggle');
    const open = toggle.pressed ?? toggle.expanded;
    assert(['true', 'false'].includes(open), 'sidebar exposes real toggle state');
    if (open !== String(shouldOpen)) await click(toggle);
    await find(e => e.id === '1022' && (e.pressed ?? e.expanded) === String(shouldOpen), 'left sidebar toggled');
  };
  const goToEffects = async (predicate, name, deltaY = 377) => {
    const inspector = await id('2000', 'selected rectangle Inspector');
    for (let i = 0; i < 7; i++) {
      const target = await lookup(predicate);
      if (target && target.box[3] - target.box[1] >= 12) return target;
      if (i === 6) break;
      const [x, y] = center(inspector);
      await b.cdp('Input.dispatchMouseEvent', {type: 'mouseWheel', x, y, deltaX: 0, deltaY});
      await b.stable();
    }
    throw Error('No reachable ' + name + ' in Inspector after trusted scroll');
  };
  const reopen = async values => {
    assert.equal(await lookup(title), undefined);
    await click(await goToEffects(row, 'Inner Shadow row'));
    return panel(values);
  };
  return {plus, title, row, eye, close, panel, sidebar, goToEffects, reopen};
}

function fieldGeometry({dialog, fields}, inspector, viewport, reference) {
  const [x, y, w, h] = xywh(dialog.box);
  assert.deepEqual([w, h], reference.panels.popup.box.slice(2), 'Pen-matched 262 × 157 card');
  assert(x >= 8 && y >= 8 && x + w <= viewport[0] - 8 && y + h <= viewport[1] - 8, 'card inside viewport');
  assert(x + w <= inspector.box[0], 'starts left of the Inspector');
  const [hex, alpha, dx, dy, blur] = fields.map(f => f.box);
  assert(hex[1] === alpha[1] && dx[1] === dy[1] && hex[1] < dx[1] && dx[1] < blur[1]);
  assert(hex[2] <= alpha[0] && dx[2] <= dy[0], 'independent hit bounds');
  assert(fields.every(f => contains(dialog.box, center(f))), 'all field hits inside the card');
  return {title: dialog.label, box: xywh(dialog.box), fields: fields.map((f, i) => ({
    label: FIELD[i], value: f.value, box: xywh(f.box),
  }))};
}

function pixelShot(data, viewport) {
  const image = screenPng(data);
  assert.deepEqual([image.width, image.height], viewport.slice(0, 2).map(v => v * DPR));
  return image;
}
const rgb = (image, [x, y]) => [...image.pixel(x, y)].slice(0, 3);

function registerRectangle(image, drag, fill) {
  const [[l, t], [r, b]] = drag.map(p => p.map(x => x * DPR));
  const mid = [(l + r) / 2, (t + b) / 2].map(Math.round);
  const flat = (x, y) => x >= 0 && y >= 0 && x < image.width && y < image.height
    && rgb(image, [x, y]).every((v, i) => Math.abs(v - fill[i]) <= 2);
  assert(flat(...mid), 'actual flat rectangle fill at gesture center');
  const [cx, cy] = mid;
  let left = cx, top = cy, right = cx, bottom = cy;
  while (flat(left - 1, cy)) left--;
  while (flat(right + 1, cy)) right++;
  while (flat(cx, top - 1)) top--;
  while (flat(cx, bottom + 1)) bottom++;
  const edges = [left, top, right + 1, bottom + 1];
  // The selected rectangle in the 4331 cohort has ~5 CSS px of non-fill
  // pixels near its edge. Register the uncontaminated interior for probes.
  assert(edges.every((v, i) => Math.abs(v - [l, t, r, b][i]) <= 7 * DPR),
    'painted bounds follow the drag: ' + edges.map(v => v / DPR).join(','));
  return {edges, mid, centerRgb: rgb(image, mid)};
}

function opacityProbe(before, after, {edges: [l, t, r, b], mid, centerRgb}, dialog) {
  assert.deepEqual(rgb(before, mid), centerRgb, 'center unaffected by the earlier offset/blur/hex edits');
  const samples = [];
  for (const depth of [2, 4, 6, 8]) {
    for (const fraction of [0.25, 0.5, 0.75]) {
      const x = Math.round(l + (r - l) * fraction), y = Math.round(t + (b - t) * fraction);
      for (const p of [[x, t + depth * DPR], [x, b - depth * DPR],
        [l + depth * DPR, y], [r - depth * DPR, y]]) {
        if (contains(dialog, p.map(v => v / DPR), 4)) continue;
        const a = rgb(before, p), z = rgb(after, p);
        if (z[0] - a[0] >= 3 && a[1] - z[1] >= 10 && a[2] - z[2] >= 10) {
          samples.push({xy: p.map(v => v / DPR), before: a, after: z});
        }
      }
    }
  }
  if (samples.length < 4 || !isDeepStrictEqual(rgb(after, mid), centerRgb)) return null;
  return {changedEdgeProbes: samples.length, samples: samples.slice(0, 6), center: centerRgb};
}

async function author(ui, reference, blankSha) {
  const {b, base, file, run, viewport, dir, id, click, lookup, find} = ui;
  const c = controls(ui);
  const check = (label, effects) => until(async () => {
    const got = projection(await httpDocument(base));
    if (!isDeepStrictEqual(got, [{shape, effects}])) return false;
    run.steps.push({label, effects: got[0].effects});
    return got[0];
  }, 'API exact rectangle/effects after ' + label, 9000);
  let shape;
  assert.equal(sha(await readFile(file)), blankSha);
  assert.deepEqual(projection(await httpDocument(base)), []);

  annotate(run, 'draw-rectangle');
  await c.sidebar(false);
  const drag = viewport[0] === reference.view[0] ? reference.rect : [[100, 180], [332, 380]];
  // On the compact workspace the toggle updates before its rail has slid off.
  const canvas = await find(e => e.id === '4000' && drag.every(p => contains(e.box, p)),
    'unobstructed canvas includes the rectangle gesture after sidebar close');
  const tool = await find(e => e.role === 'button' && e.label === 'Rectangle' && e.box[0] < 28,
    'visible Rectangle tool after the rail transition');
  await click(tool);
  await b.stable();
  run.toolAfterClick = (await ui.dom()).filter(e => e.id === tool.id);
  await b.drag(...drag);
  run.pointerTargets = await b.js('window.r183Trusted.filter(e=>e.type==="pointerdown").map(e=>e.point)');
  run.nodesAfterDrag = projection(await httpDocument(base)).map(({shape}) => shape.type);
  ({shape} = await until(async () => {
    const nodes = projection(await httpDocument(base));
    return nodes.length === 1 && nodes[0].shape.type === 'rectangle' && nodes[0];
  }, 'real rectangle tool publishes one new node', 9000));
  await check('draw', []);
  assert(shape.id && shape.name, 'authored rectangle has a stable layer identity');
  run.shape = {id: shape.id, name: shape.name, drag};
  const hex = Array.isArray(shape.fill) ? shape.fill.find(f => f.type === 'solid')?.color : shape.fill;
  assert.match(hex ?? '', /^#[0-9a-f]{6}(?:ff)?$/i, 'opaque default rectangle fill from the API');
  const fill = hex.slice(1, 7).match(/../g).map(x => parseInt(x, 16));
  const registered = await until(async () => {
    await b.stable();
    const image = pixelShot(await b.shot(), viewport);
    const p = [0, 1].map(i => Math.round((drag[0][i] + drag[1][i]) * DPR / 2));
    return rgb(image, p).every((v, i) => Math.abs(v - fill[i]) <= 2) && registerRectangle(image, drag, fill);
  }, 'fresh rectangle in actual CanvasKit pixels');
  run.shape.flatBounds = xywh(registered.edges.map(v => v / DPR));

  annotate(run, 'add-inner-shadow');
  await click(await c.goToEffects(c.plus, 'Effects +'));
  await find(e => c.plus(e) && e.expanded === 'true', 'Effects add picker expanded');
  const choice = e => e.role === 'button' && e.label === EFFECT && e.expanded === null && e.pressed === null;
  // A short real scroll can reveal the final menu rows on the compact Inspector.
  await click(await c.goToEffects(choice, 'Inner Shadow add-menu choice', 118));
  const values = reference.panels.popup.inputs.map(input => input.value);
  const first = await c.panel(values); // The chooser click itself must open the card.
  const inspector = await id('2000', 'Inspector adjacent to detail');
  run.defaultCard = fieldGeometry(first, inspector, viewport, reference);
  await png(dir, 'default', await b.shot());
  await check('add', [defaults]);

  const snapshots = [defaults];
  const settleFocus = () => until(() => b.js('document.activeElement.id !== "op-ime-input"'), 'field IME releases focus');
  const type = async (slot, token, previous) => {
    const start = await b.js('window.r183Trusted.length');
    const p = await c.panel();
    const field = p.fields[slot], point = center(field);
    await click(field);
    await until(() => b.js('document.activeElement.id === "op-ime-input"'), 'real focused ' + FIELD[slot] + ' IME');
    await b.key('a', 'KeyA', 2);
    await b.cdp('Input.insertText', {text: token});
    await until(async () => (await c.panel()).fields[slot].value === token, 'AX mirrors the uncommitted ' + FIELD[slot]);
    assert.deepEqual(projection(await httpDocument(base)), [{shape, effects: [previous]}], 'draft not yet in API');
    const trusted = await b.js('window.r183Trusted.slice(' + start + ')');
    assert(trusted.some(e => e.type === 'pointerdown' && e.point.every((v, i) => Math.abs(v - point[i]) <= 1)));
    assert(trusted.some(e => e.type === 'beforeinput' && e.target === 'op-ime-input' && e.data === token));
    return {dialog: p.dialog.box, nextEvents: start + trusted.length};
  };
  const finishingInput = async (finish, nextEvents) => {
    const trusted = await b.js('window.r183Trusted.slice(' + nextEvents + ')');
    assert(trusted.some(e => finish === 'outside' ? e.type === 'pointerdown' : e.type === 'keydown' && e.key === finish),
      'trusted ' + finish + ' commit/dismiss');
  };
  for (const {slot, token, patch, finish} of edits) {
    const field = FIELD[slot];
    annotate(run, 'edit-' + field);
    const previous = snapshots.at(-1);
    const next = {...previous, ...patch};
    const {dialog, nextEvents} = await type(slot, token, previous);
    const paintBefore = slot === 1 ? await b.shot() : null;
    if (finish === 'outside') {
      const outside = [drag[0][0] + 20, drag[1][1] + 55];
      assert(contains(canvas.box, outside) && !contains(dialog, outside, 12) && !contains(inspector.box, outside));
      await b.click(outside);
      await c.close();
      await find(e => c.row(e) && e.expanded === 'false', 'outside press did not deselect rectangle');
    } else {
      await b.key('Enter');
    }
    if (paintBefore) {
      // The first pixels are sampled before any API read, Save, reload, or further gesture.
      const before = pixelShot(paintBefore, viewport);
      let after;
      run.opacityPixels = await until(async () => {
        await b.stable();
        after = await b.shot();
        return opacityProbe(before, pixelShot(after, viewport), registered, dialog);
      }, 'immediate red inset darkening from opacity edit, flat center', 4000);
      await png(dir, 'opacity-before', paintBefore);
      await png(dir, 'opacity-after', after);
    }
    await settleFocus();
    await finishingInput(finish, nextEvents);
    const entry = await check(field + ' via ' + finish, [next]);
    snapshots.push(entry.effects[0]);
    values[slot] = token;
    if (finish === 'outside') await c.reopen(values);
    else await c.panel(values);
  }
  run.trustedFieldEdits = edits.length;
  const edited = snapshots.at(-1);

  annotate(run, 'escape-and-reopen');
  const cancelled = await type(2, '-29.75', edited);
  await b.key('Escape');
  await settleFocus();
  await finishingInput('Escape', cancelled.nextEvents);
  await c.close();
  await find(e => c.row(e) && e.expanded === 'false', 'Escape leaves selected effect row');
  await check('Escape discards draft', [edited]);
  await c.reopen(values);
  await png(dir, 'reopened', await b.shot());
  await b.key('Escape');
  await c.close();

  annotate(run, 'field-undo-redo');
  for (let i = edits.length - 1; i >= 0; i--) {
    await b.key('z', 'KeyZ', 2);
    await check('one Undo of ' + FIELD[edits[i].slot], [snapshots[i]]);
  }
  for (let i = 0; i < edits.length; i++) {
    await b.key('Z', 'KeyZ', 10);
    await check('one Redo of ' + FIELD[edits[i].slot], [snapshots[i + 1]]);
  }
  annotate(run, 'visibility-remove-undo');
  await c.goToEffects(c.row, 'Inner Shadow effect row');
  await click(await c.eye(true));
  await check('hide', [{...edited, visible: false}]);
  await click(await c.eye(false));
  const visible = {...edited, visible: true};
  await check('unhide', [visible]);
  await c.eye(true);
  await click(await find(e => e.role === 'button' && e.label === 'Remove ' + EFFECT, 'effect remove target'));
  await check('remove', []);
  await until(async () => !await lookup(c.row), 'removed effect row disappears');
  await b.key('z', 'KeyZ', 2);
  let saved = await check('one Undo restores removed effect', [visible]);
  await c.goToEffects(c.row, 'restored effect row');

  let savedFields = values;
  if (run.exerciseTypes) {
    saved = await exerciseTypes(ui,{c,check,authored:visible,values});
    savedFields = [String(saved.effects[0].radius)];
  } else if (run.exerciseBlend) {
    saved = await exerciseBlend(ui,{c,check,authored:visible,values});
  }

  annotate(run, 'normal-save');
  assert.equal(sha(await readFile(file)), blankSha, 'editor mutations do not write until Save');
  const since = b.events.length;
  await click(await id('43540', 'File menu'));
  await click(await find(e => e.role === 'menuitem' && e.label === 'Save', 'normal Save menu item'));
  await responseBody(b, base + SAVE, {since, method: 'POST'});
  const bytes = await readFile(file);
  assert.deepEqual(projection(JSON.parse(bytes)), [saved], 'daemon Save wrote the authored effect to disk');
  assert.notEqual(sha(bytes), blankSha);
  await writeFile(join(dir, 'saved.op'), bytes);
  run.save = {method: 'POST', path: SAVE, status: 200, sha256: sha(bytes), fields: savedFields};
  return saved;
}

async function cold(ui, saved, reference) {
  const {b, base, file, run, dir, viewport, id, find, click} = ui;
  const c = controls(ui);
  annotate(run, 'cold-reload-saved-file');
  const same = sha(await readFile(file));
  assert.equal(same, run.save.sha256, 'new daemon/profile serves a byte-exact copy of the saved file');
  assert.deepEqual(projection(await httpDocument(base)), [saved]);
  await c.sidebar(true);
  await click(await id('1011', 'Layers tab'));
  const layer = e => e.role === 'treeitem' && e.label === saved.shape.name;
  await click(await find(layer, 'authored rectangle from disk in Layers'));
  await find(e => layer(e) && e.selected === 'true', 'reloaded rectangle selected by actual pointer');
  await c.sidebar(false);
  let card;
  if (run.exerciseTypes) {
    await click(await c.goToEffects(e=>e.role==='button' && e.label===LAYER && e.expanded==='false','saved Layer blur row'));
    const reloaded = await effectCard(ui,LAYER,run.save.fields);
    card = {title:LAYER,box:xywh(reloaded.dialog.box),fields:reloaded.fields.map(f=>({value:f.value,box:xywh(f.box)}))};
  } else {
    const reloaded = await c.reopen(run.save.fields);
    card = fieldGeometry(reloaded, await id('2000', 'reloaded Inspector'), viewport, reference);
    if (run.exerciseBlend) {
      const {blend} = await blendCard(ui,'Linear Dodge',run.save.fields);
      card.blend = {label:blend.label,box:xywh(blend.box)};
    }
  }
  run.cold = {sha256: same, effects: saved.effects, card};
  await png(dir, 'cold-reload', await b.shot());
}

async function main() {
  const args = process.argv.slice(2);
  const exerciseTypes = args.includes('--types');
  const exerciseBlend = args.includes('--blend');
  const [output, bundleArg, daemonArg, expected, ...extra] = args.filter(a=>a!=='--types' && a!=='--blend');
  assert(output && bundleArg && daemonArg && (!expected || /^[a-f0-9]{64}$/i.test(expected))
    && !extra.length && !(exerciseTypes && exerciseBlend),
    'Usage: node authoring.mjs OUTPUT WEB_PACKAGE DAEMON [EXPECTED_WASM_SHA256] [--types|--blend]');
  const [bundle, daemon] = await Promise.all([realpath(bundleArg), realpath(daemonArg)]);
  const wasm = sha(await readFile(join(bundle, WASM)));
  if (expected) assert.equal(wasm, expected.toLowerCase(), 'supplied package matches the expected cohort SHA');
  const reference = JSON.parse(await readFile(new URL('reference.json', import.meta.url)));
  assert.deepEqual(reference.view, [1298, 900, DPR]);
  assert.equal(sha(await readFile(new URL('pen-after.png', import.meta.url))), reference.screenshot);
  process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
  process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
  const out = resolve(output);
  await mkdir(out, {recursive: true});
  const reportPath = join(out, 'receipt.json');
  const report = {schema: 1, status: 'running', wasmSha256: wasm, referenceSha256: reference.screenshot, lanes: []};
  const writeReport = flag => writeFile(reportPath, JSON.stringify(report, null, 2) + '\n', {flag});
  // Do not overwrite previous replay evidence in a reused location.
  await writeReport('wx');
  const scratch = await mkdtemp(join(tmpdir(), 'op-r183-author-'));
  try {
    const fixture = join(scratch, 'blank.op');
    const blank = JSON.stringify({version: '1.0.0', pages: [{id: PAGE_ID, name: 'Authoring replay', children: []}]});
    await writeFile(fixture, blank);
    const failures = [];
    for (const viewport of [reference.view, [820, 760, DPR]]) {
      const dir = join(out, String(viewport[0]));
      const run = {viewport, exerciseTypes, exerciseBlend, stage: 'setup', status: 'running', browsers: {}, steps: []};
      report.lanes.push(run);
      try {
        await mkdir(dir);
        const options = {bundle, fixture, viewport, dir, wasm, run};
        let saved;
        await privateBrowser({...options, phase: 'author'}, async ui => { saved = await author(ui, reference, sha(blank)); });
        await privateBrowser({...options, fixture: join(dir, 'saved.op'), phase: 'cold'}, ui => cold(ui, saved, reference));
        run.status = run.stage = 'passed';
      } catch (error) {
        run.status = 'failed';
        run.failure = error.message.split('\n')[0].replaceAll(/(?:\/[^\s'":]+){2,}/g, '[path]').slice(0, 240);
        failures.push(error);
      } finally {
        await writeReport();
      }
    }
    if (failures.length) throw new AggregateError(failures, 'R183 authoring failed; see lane stages in receipt.json');
    assert.equal(sha(await readFile(join(bundle, WASM))), wasm, 'package file did not change during replay');
    report.status = 'passed';
  } catch (error) {
    report.status = 'failed';
    throw error;
  } finally {
    await writeReport();
    await rm(scratch, {recursive: true, force: true});
  }
  console.log(JSON.stringify({status: report.status, wasmSha256: wasm, views: report.lanes.map(r => r.viewport)}));
}

await main();
