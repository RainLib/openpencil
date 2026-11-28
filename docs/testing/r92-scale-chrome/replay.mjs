#!/usr/bin/env node
// Narrow and wide Chrome replays with real pointer/keyboard input.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual as equal } from 'node:util';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';

const [mode, first, second] = process.argv.slice(2);
assert((mode === 'reference' && first) || (['baseline', 'verify'].includes(mode) && first && second),
  'Usage: node replay.mjs reference OUT | baseline|verify WEB_PACKAGE OUT');
const output = resolve(mode === 'reference' ? first : second);
const fixture = fileURLToPath(new URL('../r89-scale-complex/fixture.op', import.meta.url));
const digest = mode === 'reference' ? undefined : createHash('sha256')
  .update(await readFile(join(first, 'op_host_web_bg.wasm'))).digest('hex');
const dpr = 2;
const mid = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const views = { narrow: [820, 900], wide: [1298, 1029] };
await mkdir(output, { recursive: true });

// R89's two Boolean-compatible rectangles use the 396×36 card centered in
// the working band when the sidebar is collapsed and the right rail is up.
function railAt(w) {
  return [(w - 229 - 396) / 2, 68, 396, 36];
}

function foreground(img, [x, y, w, h]) {
  // Ignore the dark grid and border. Count bright icon pixels only.
  let count = 0;
  for (let py = y * dpr; py < (y + h) * dpr; py++) {
    for (let px = x * dpr; px < (x + w) * dpr; px++) {
      if (img.pixel(px, py).every(c => c >= 108)) count++;
    }
  }
  return count;
}

function changedPixels(before, after, [x, y, w, h]) {
  // Include one CSS pixel around the card for its antialiased outline.
  let count = 0;
  for (let py = (y - 1) * dpr; py < (y + h + 1) * dpr; py++) {
    for (let px = (x - 1) * dpr; px < (x + w + 1) * dpr; px++) {
      if (!after.pixel(px, py).equals(before.pixel(px, py))) count++;
    }
  }
  return count;
}

async function capture(b, lane, tag) {
  await b.stable();
  const png = await b.shot();
  await writeFile(join(output, `${lane}-${tag}.png`), Buffer.from(png, 'base64'));
  return screenPng(png);
}

async function watchInput(b) {
  await b.js(`window.r92Events=[];
    for(const type of ['pointerdown','pointerup','keydown','beforeinput'])
      addEventListener(type,e=>r92Events.push({type,key:e.key??null,trusted:e.isTrusted}),true)`);
}

async function trustedInput(b) {
  const events = await b.js('window.r92Events');
  for (const type of ['pointerdown', 'pointerup', 'keydown']) {
    assert(events.some(e => e.type === type), `recorded ${type}`);
  }
  assert(events.every(e => e.trusted), 'all replayed input is trusted');
  return events.length;
}

async function alignmentAX(b) {
  const { nodes } = await b.cdp('Accessibility.getFullAXTree');
  return nodes.filter(n => !n.ignored && n.role?.value === 'button' && /^(Align|Distribute) /.test(n.name?.value))
    .map(n => n.name.value);
}

async function penReference(b, lane, w, h) {
  await b.size(w, h, dpr);
  const nav = await b.cdp('Page.navigate', { url: 'https://app.pen.dev/' });
  assert(!nav.errorText, nav.errorText);
  await until(() => b.js(`location.origin==='https://app.pen.dev' &&
    /Sign In/.test(document.body.innerText) && /untitled\\.pen/i.test(document.body.innerText) &&
    document.querySelector('canvas') && document.querySelector('[aria-label="Move"]') &&
    !document.querySelector('[role="treeitem"]') ? true : false`).catch(() => false),
  'disposable anonymous Pen', 25000);
  await b.cdp('Network.emulateNetworkConditions', {
    offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0,
  });
  assert.equal(await b.js('navigator.onLine'), false);
  await watchInput(b);

  const [x, y] = [Math.round(w * .43), Math.round(h * .36)];
  await b.click([x, y]);
  await b.key('r', 'KeyR');
  await b.drag([x, y], [x + 100, y + 60]);
  await b.key('r', 'KeyR');
  await b.drag([x + 131, y + 80], [x + 189, y + 120]);
  await b.key('v', 'KeyV');
  const a = [x + 50, y + 30], c = [x + 160, y + 100];
  const pick = async () => {
    await b.click(a);
    await b.click(c, { modifiers: 8 });
    await selected();
  };
  const tool = label => until(() => b.js(`!!document.querySelector('button[aria-label="${label}"]')`), label);
  const selected = () => until(() => b.js(`/2 selected/.test(document.body.innerText)`), 'Pen multi-selection');
  const inspector = () => b.js(`(() => {
    const controls = [...document.querySelectorAll('button,input')].map(e => {
      const {x,y,width,height}=e.getBoundingClientRect();
      return {kind:e.tagName, label:e.getAttribute('aria-label')??e.title, value:e.value, box:[x,y,width,height]};
    }).filter(c => c.box[0]>=innerWidth-229 && c.box[1]>=52 && c.box[2]>0 && c.box[3]>0);
    return {alignmentText:/\\bAlignment\\b/.test(document.body.innerText), controls};
  })()`);
  const alignButtons = state => state.controls.filter(c => c.kind === 'BUTTON' && /^Align /.test(c.label));
  await tool('Move');
  await pick();
  const rail = railAt(w);
  const move = { pixels: foreground(await capture(b, lane, 'move'), rail) };
  const moveInspector = await inspector();
  move.alignment = alignButtons(moveInspector).map(({ label, box }) => ({ label, box }));
  assert.equal(move.pixels, 0, 'Pen Move has no separate rail in this band');
  assert(moveInspector.alignmentText);
  const names = [
    'Align left', 'Align center', 'Align right', 'Align top', 'Align middle', 'Align bottom',
  ];
  assert.deepEqual(move.alignment.map(c => c.label), names);
  assert.deepEqual((await alignmentAX(b)).sort(), names.sort(), 'Pen Move exposes six Inspector buttons');

  // A real Inspector click aligns the second box to the first, and one
  // keyboard Undo puts it back. Read the individual positions by reselecting.
  const readBox = async (point, width) => {
    await b.click(point);
    return until(() => b.js(`(() => {
      const values = Object.fromEntries([...document.querySelectorAll('input')]
        .map(e => [e.parentElement.innerText.trim(), Number(e.value)]));
      return values.W===${width} && Number.isFinite(values.X) && [values.X,values.Y,values.W,values.H];
    })()`), 'Pen rectangle width ' + width);
  };
  await b.click(mid(move.alignment[0].box));
  const shifted = await readBox([x + 29, y + 100], 58);
  const anchor = await readBox(a, 100);
  assert.equal(shifted[0], anchor[0]);
  const primary = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  await b.key('z', 'KeyZ', primary);
  const undone = await readBox(c, 58);
  assert.deepEqual(undone, [anchor[0] + 131, shifted[1], 58, 40]);
  move.alignLeft = { anchor, shifted, undone };

  await pick();
  await b.key('k', 'KeyK');
  await tool('Scale');
  await selected();
  const factor = await until(() => b.js(`(() => {
    const el=document.activeElement;
    return el.tagName==='INPUT' && el.value==='1x' && [el.selectionStart,el.selectionEnd];
  })()`), 'Scale factor keyboard focus');
  assert.deepEqual(factor, [0, 2]);
  const scale = { pixels: foreground(await capture(b, lane, 'scale'), rail) };
  assert.equal(scale.pixels, 0, 'Pen Scale has no separate rail in this band');
  const scaleInspector = await inspector();
  assert(!scaleInspector.alignmentText);
  assert.deepEqual(alignButtons(scaleInspector), []);
  assert.deepEqual(await alignmentAX(b), [], 'Pen Scale does not expose the Move Inspector alignment actions');
  scale.fields = scaleInspector.controls.filter(c => c.kind === 'INPUT').map(({ value, box }) => ({ value, box }));
  assert.deepEqual(scale.fields.map(c => c.value), ['189', '120', '1x']);
  await b.key('Enter', 'Enter');
  await tool('Move');
  await selected();
  return { rail, move, scale, factor, trustedEvents: await trustedInput(b) };
}

function paintedCenter(img, rgb) {
  let left = Infinity, top = Infinity, right = 0, bottom = 0;
  for (let y = 220 * dpr; y < img.height - 110 * dpr; y += dpr) {
    for (let x = 44 * dpr; x < img.width - 230 * dpr; x += dpr) {
      if (!img.pixel(x, y).every((c, i) => c === rgb[i])) continue;
      left = Math.min(left, x);
      top = Math.min(top, y);
      right = Math.max(right, x);
      bottom = Math.max(bottom, y);
    }
  }
  assert(right > left && bottom > top, `fixture rectangle painted: ${rgb}`);
  return [(left + right) / (2 * dpr), (top + bottom) / (2 * dpr)];
}

async function product(b, lane, w, h, base) {
  const baseline = mode === 'baseline';
  const rail = railAt(w);
  const firstButton = [rail[0] + 20, rail[1] + 18];
  assert.notEqual(new URL(base).port, '4310');
  await b.size(w, h, dpr);
  const nav = await b.cdp('Page.navigate', { url: base + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText, nav.errorText);
  const controls = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      pressed:e.getAttribute('aria-pressed'),value:e.getAttribute('aria-description'),box:[x,y,r-x,b-y]};
  })`);
  const find = async (label, role) => (await controls()).find(c =>
    (c.id === label || c.label === label) && (!role || c.role === role));
  const by = (label, role) => until(() => find(label, role), String(label));
  const tool = name => until(async () => (await find(name, 'button'))?.pressed === 'true', name + ' active');
  await until(() => find('Group A', 'treeitem'), 'fixture in Layers', 20000);
  if ((await by(3000)).box[0] > 40) await b.click(mid((await by('Sidebar')).box));
  await until(async () => (await by(3000)).box[0] === 8, 'sidebar collapsed');
  await b.key('1', 'Digit1', 8);
  await until(async () => (await by(43510)).label.includes('100%'), '1:1 camera');
  await watchInput(b);

  const seed = await capture(b, lane, 'seed');
  const a = paintedCenter(seed, [234, 153, 80]), c = paintedCenter(seed, [56, 173, 121]);
  const geometry = async () => Object.fromEntries((await get(base, '/api/mcp/document'))
    .document.pages[0].children.map(n => [n.id, [n.x, n.y, n.width, n.height, n.rotation ?? 0, n.stroke?.thickness ?? 0]]));
  const original = await geometry();
  assert.deepEqual(original.first, [-220, 60, 100, 60, 0, 4]);
  assert.deepEqual(original.second, [-89, 140, 58, 40, 0, 0]);
  const expect = (expected, label) => until(async () => equal(await geometry(), { ...original, ...expected }), label);
  const selected = ids => until(async () => equal((await get(base, '/api/mcp/selection')).selectedIds, ids),
    'selected ' + ids.join(','));
  const pick = async () => {
    await b.click([w / 2, 180]);
    await selected([]);
    await b.click(a);
    await selected(['first']);
    await b.click(c, { modifiers: 8 });
    await selected(['first', 'second']);
  };
  const undo = async () => { await b.key('z', 'KeyZ', 2); await expect({}, 'one Undo restores all nodes'); };
  const redo = async (expected, label) => { await b.key('z', 'KeyZ', 2 | 8); await expect(expected, label); };
  const k = async () => {
    await b.key('k', 'KeyK');
    await tool('Scale');
    await until(() => b.js('document.activeElement.id === "op-ime-input"'), 'Scale IME focus');
    await until(async () => {
      const fields = await Promise.all([2070, 2071, 2072].map(id => find(id, 'textbox')));
      return equal(fields.map(f => f?.value), ['189', '120', '1x']);
    }, 'Scale controls for both rectangles');
  };

  await tool('Move');
  await pick();
  const movePixels = foreground(await capture(b, lane, 'move'), rail);
  assert(movePixels > 300, 'Move still paints the floating rail');
  const aligned = { second: [-220, 140, 58, 40, 0, 0] };
  await b.click(firstButton);
  await expect(aligned, 'Move rail Align Left writes one layer move');
  await undo();
  await redo(aligned, 'Move alignment can be redone');
  await undo();

  await pick();
  await k();
  await b.move(firstButton);
  const scale = await capture(b, lane, 'scale');
  const scalePixels = foreground(scale, rail);
  const scaleChanged = changedPixels(seed, scale, rail);
  // Check paint, accessibility and input independently. Neither Move nor
  // Scale previously mirrored the floating rail itself into the AX tree.
  if (baseline) assert(scalePixels > 300 && scaleChanged > 10_000, 'old package paints the stray rail');
  else assert.equal(scaleChanged, 0, 'Scale leaves the old rail bounds and outline pixel-identical to the clean canvas');
  const railTargets = (await controls()).filter(({ box, role }) => {
    const [x, y, ww, hh] = box;
    return /^(button|toolbar|menuitem|group)$/.test(role) &&
      x >= rail[0] && y >= rail[1] && x + ww <= rail[0] + rail[2] && y + hh <= rail[1] + rail[3];
  });
  assert.deepEqual(railTargets, [], 'no accessible target in the former rail');
  assert.deepEqual(await alignmentAX(b), [], 'no alignment/dispatch button in Chrome AX during Scale');
  await b.click(firstButton);
  if (baseline) {
    await expect(aligned, 'old package runs Align Left from Scale');
    await undo();
  } else {
    await selected([]);
    assert.deepEqual(await geometry(), original, 'empty canvas receives the click without aligning');
  }

  await b.key('v', 'KeyV');
  await tool('Move');
  await pick();
  await k();
  await b.cdp('Input.insertText', { text: '2x' });
  await until(async () => (await by(2072)).value === '2x', '2x replaces the selected factor');
  assert.deepEqual(await geometry(), original, 'Scale draft has not edited the file');
  await b.key('Enter', 'Enter');
  await tool('Move');
  await until(async () => !(await find(2072)), 'Scale factor leaves the accessibility tree');
  const scaled = { first: [-314.5, 0, 200, 120, 0, 8], second: [-52.5, 160, 116, 80, 0, 0] };
  await expect(scaled, 'numeric Scale writes both nodes');
  const restoredMove = foreground(await capture(b, lane, 'back-to-move'), rail);
  assert(restoredMove > 300, 'Move rail reappears with selection intact');
  await undo();
  await redo(scaled, 'Scale can be redone');
  await undo();
  return { rail, movePixels, scalePixels, scaleChanged, restoredMove, railTargets, aligned, scaled,
    scaleHit: baseline ? 'aligned' : 'cleared selection', trustedEvents: await trustedInput(b) };
}

for (const [lane, [w, h]] of Object.entries(views)) {
  let evidence;
  if (mode === 'reference') {
    await withChrome(async b => { evidence = await penReference(b, lane, w, h); });
  } else {
    await withDaemon(first, false, base => withChrome(async b => {
      evidence = await product(b, lane, w, h, base);
    }), fixture);
  }
  await writeFile(join(output, `${lane}.json`), JSON.stringify({ view: [w, h, dpr], digest, ...evidence }, null, 2) + '\n');
  const { rail, movePixels, scalePixels, scaleChanged, scaleHit, trustedEvents } = evidence;
  console.log(mode, lane, { rail, movePixels: movePixels ?? evidence.move.pixels,
    scalePixels: scalePixels ?? evidence.scale.pixels, scaleChanged, scaleHit, trustedEvents });
}
