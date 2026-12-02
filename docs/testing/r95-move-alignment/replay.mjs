#!/usr/bin/env node
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual as equal } from 'node:util';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';

const [mode, bundle, dir] = process.argv.slice(2);
assert(['baseline', 'verify'].includes(mode) && bundle && dir, 'Usage: node replay.mjs baseline|verify WEB_PACKAGE OUT');
const before = mode === 'baseline', dpr = 2, out = resolve(dir);
const fixture = fileURLToPath(new URL('fixture.op', import.meta.url));
const digest = createHash('sha256').update(await readFile(join(bundle, 'op_host_web_bg.wasm'))).digest('hex');
const names = ['Align left', 'Align center', 'Align right', 'Align top', 'Align middle', 'Align bottom'];
const labels = { a: 'R95 Box A', b: 'R95 Box B', oval: 'R95 Ellipse', locked: 'R95 Locked', path: 'R95 Diagonal', label: 'R95 Fixed Text' };
const mid = ([x, y, w, h]) => [x + w / 2, y + h / 2];
await mkdir(out, { recursive: true });

for (const [lane, w, h] of [['narrow', 820, 900], ['wide', 1298, 1029]]) {
  await withDaemon(bundle, false, base => withChrome(b => run(b, lane, w, h, base)), fixture);
}

async function run(b, lane, w, h, base) {
  assert.notEqual(new URL(base).port, '4310');
  await b.size(w, h, dpr);
  const nav = await b.cdp('Page.navigate', { url: base + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText, nav.errorText);
  const read = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId), label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      pressed:e.getAttribute('aria-pressed'), disabled:e.getAttribute('aria-disabled'), tab:e.tabIndex, box:[x,y,r-x,b-y]};
  })`);
  const find = async (key, role) => (await read()).find(c => (c.id === key || c.label === key) && (!role || c.role === role));
  const by = (key, role) => until(() => find(key, role), String(key), 7000);
  const shot = async tag => {
    await b.stable();
    const png = await b.shot();
    await writeFile(join(out, `${lane}-${tag}.png`), Buffer.from(png, 'base64'));
    return screenPng(png);
  };
  await until(() => find(labels.a, 'treeitem'), 'fixture in Layers', 20000);
  const sidebar = async open => {
    const row = await find(labels.a, 'treeitem');
    if (Boolean(row) !== open) await b.click(mid((await by('Sidebar')).box));
    await until(async () => Boolean(await find(labels.a, 'treeitem')) === open, open ? 'Layers open' : 'Layers collapsed');
    await b.stable();
  };
  await sidebar(false);
  await b.key('1', 'Digit1', 8);
  await b.stable();
  await b.key('0', 'Digit0', 2);
  await until(async () => (await by(43510)).label.includes('100%'), '1:1 canvas');
  await b.js(`window.r95=[];for(const t of ['pointerdown','pointerup','keydown','focusin'])
    addEventListener(t,e=>r95.push({type:t,key:e.key??null,trusted:e.isTrusted,
      focus:e.target.getAttribute('aria-label')}),true)`);
  const seed = await shot('seed');
  const points = { a: center(seed, [234,153,80]), b: center(seed, [56,173,121]), oval: center(seed, [146,129,247]) };
  const doc = async () => (await get(base, '/api/mcp/document')).document;
  const geometry = async () => Object.fromEntries((await doc()).pages[0].children.map(n => [n.id, [n.x,n.y,n.width,n.height]]));
  const initial = await doc(), original = await geometry();
  assert.deepEqual(original.a, [-230, -80, 100, 60]);
  assert.deepEqual(original.b, [-95, 10, 58, 40]);
  assert.deepEqual(original.oval, [-180, 100, 72, 50]);
  const untilDoc = (change, label) => until(async () => equal(await geometry(), { ...original, ...change }), label, 7000);
  const selected = ids => until(async () => equal((await get(base, '/api/mcp/selection')).selectedIds, ids), 'selected ' + ids, 6500);
  const pick = async (...ids) => {
    await b.click([w / 2, 185]);
    await selected([]);
    for (let i = 0; i < ids.length; i++) {
      await b.click(points[ids[i]], { modifiers: i ? 8 : 0 });
      await selected(ids.slice(0, i + 1));
    }
  };
  const addLayer = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const pickLayers = async (...ids) => {
    await sidebar(true);
    for (let i = 0; i < ids.length; i++) {
      await b.click(mid((await by(labels[ids[i]], 'treeitem')).box), { modifiers: i ? addLayer : 0 });
      await selected(ids.slice(0, i + 1));
    }
  };
  const undo = async (change = {}) => {
    await b.key('z', 'KeyZ', 2);
    await untilDoc(change, 'one Undo restores the preceding geometry');
    if (!Object.keys(change).length) assert.deepEqual(await doc(), initial, 'one Undo restores authored payload');
  };
  const tool = label => until(async () => (await find(label, 'button'))?.pressed === 'true', label + ' active');
  const focus = name => until(() => b.js(`document.activeElement.getAttribute('aria-label')===${JSON.stringify(name)}`), 'focus ' + name);
  const rail = [(w - 229 - 396) / 2, 68, 396, 36];
  const legacy = (slot) => [rail[0] + [20,50,80,118,148,178,216,246][slot], 86];
  const inspector = async tag => {
    const pic = await shot(tag);
    const old = changed(seed, pic, rail);
    const controls = (await read()).filter(c => c.role === 'button' && names.includes(c.label));
    if (before) {
      assert(old > 10000, `${tag} still paints the legacy rail`);
      assert.deepEqual(controls, []);
      return { old };
    }
    assert.equal(old, 0, `${tag} has no residual rail pixels`);
    assert.deepEqual(controls.map(c => c.label), names);
    const chromeAx = await b.cdp('Accessibility.getFullAXTree');
    assert.deepEqual(chromeAx.nodes.filter(c => !c.ignored && c.role?.value === 'button' && names.includes(c.name?.value)).map(c => c.name.value), names);
    const cells = [0,1,2,3,4,5].map(i => [w - 213 + (i >= 3 ? 98.5 : 0) + (i % 3) * 92.5 / 3, 129, 92.5 / 3, 24]);
    for (let i = 0; i < cells.length; i++) {
      assert(controls[i].box.every((value, j) => Math.abs(value - cells[i][j]) < .05), controls[i].label + ' geometry');
      assert(controls[i].tab === 0 && controls[i].disabled !== 'true', controls[i].label + ' focusable');
      const [x,y] = cells[i];
      const glyph = mid(cells[i]);
      assert.deepEqual([...pic.pixel(Math.round((x+4)*2), (y+9)*2)], [55,55,58], 'painted grouped cell surface');
      let ink = 0;
      for (let xx = Math.floor((glyph[0]-7)*2); xx < (glyph[0]+7)*2; xx++) {
        for (let yy = (glyph[1]-7)*2; yy < (glyph[1]+7)*2; yy++) if (pic.pixel(xx,yy)[0] >= 120) ink++;
      }
      assert(ink > 50, 'filled alignment glyph ' + i);
    }
    return { old, controls };
  };

  await tool('Move');
  await pick('a', 'b');
  const rectangles = await inspector('rectangles');
  if (!before) {
    await b.click([w - 117.5, 141]); // Between the two painted button groups.
    assert.deepEqual(await doc(), initial);
    await b.click(legacy(0));
    await selected([]);
    assert.deepEqual(await doc(), initial, 'old rail point reaches blank canvas');
    await pick('a', 'b');
  }
  const left = { b: [-230, 10, 58, 40] };
  await b.click(before ? legacy(0) : mid(rectangles.controls[0].box));
  await untilDoc(left, 'Align left edits the second rectangle');
  if (!before) {
    await focus(names[0]);
    await b.key('Tab', 'Tab');
    await focus(names[1]);
    await b.key('Enter', 'Enter');
    await untilDoc({ b: [-209, 10, 58, 40] }, 'keyboard center alignment');
    for (const name of names.slice(2)) { await b.key('Tab', 'Tab'); await focus(name); }
    await b.key('Tab', 'Tab', 8);
    await focus(names[4]);
    await undo(left);
  }
  await undo();
  await pick('a', 'b');
  await b.key('k', 'KeyK');
  await tool('Scale');
  await by(2072, 'textbox');
  assert.deepEqual((await read()).filter(c => names.includes(c.label)), []);
  const scaleRail = changed(seed, await shot('scale'), rail);
  if (!before) assert.equal(scaleRail, 0, 'R92 remains intact in Scale');
  await b.key('Enter', 'Enter');
  await tool('Move');
  assert.deepEqual(await doc(), initial);

  await pick('a', 'oval');
  const mixed = await inspector('mixed');
  await b.click(before ? legacy(3) : mid(mixed.controls[3].box));
  await untilDoc({ oval: [-180, -80, 72, 50] }, 'ellipse moves to rectangle top');
  await undo();

  await pickLayers('a', 'label');
  await sidebar(false);
  const textMix = await inspector('rectangle-fixed-text');
  if (!before) {
    await b.click(mid(textMix.controls[0].box));
    await untilDoc({ label: [-230, 171, 95, 26] }, 'fixed text uses the shared alignment action');
    await undo();
  }

  const context = async label => {
    await b.click(mid((await by(labels.a, 'treeitem')).box), { button:'right' });
    await until(() => find(71003, 'menu'), 'Layers context menu');
    await b.stable();
    return await by(label, 'menuitem');
  };
  const ops = [['Distribute horizontally', 6, { oval: [-159,100,72,50] }], ['Distribute vertically', 7, { b: [-95,17.5,58,40] }]];
  for (const [label, slot, expected] of ops) {
    let point;
    if (before) {
      await pick('a', 'b', 'oval');
      point = legacy(slot);
    } else {
      await pickLayers('a', 'b', 'oval');
      point = mid((await context(label)).box);
    }
    await b.click(point);
    await untilDoc(expected, label);
    await undo();
  }
  await pickLayers('a', 'b');
  const union = await context('Union');
  for (const title of ['Union','Subtract','Intersect','Exclude']) await by(title, 'menuitem');
  assert(!(await find('Distribute horizontally', 'menuitem')), 'distribute needs three');
  await b.click(mid(union.box));
  await until(async () => {
    const nodes = (await doc()).pages[0].children;
    return !nodes.some(n => n.id === 'a' || n.id === 'b') && nodes.some(n => n.name === 'Boolean Result');
  }, 'existing Boolean Union context route', 7000);
  await undo();

  const fallback = {};
  for (const id of ['locked', 'path']) {
    await pickLayers('a', id);
    await sidebar(false);
    await selected(['a', id]);
    const img = await shot('fallback-' + id);
    fallback[id] = changed(seed, img, rail);
    assert(fallback[id] > 10000, `${id} keeps the OpenPencil fallback`);
    assert.deepEqual((await read()).filter(c => names.includes(c.label)), []);
    if (id === 'locked') {
      await b.click(legacy(0));
      await delay(350);
      assert.deepEqual(await doc(), initial, 'legacy alignment does not move a two-member locked batch');
    }
  }
  const events = await b.js('window.r95');
  assert(events.length && events.every(e => e.trusted));
  const receipt = { mode, view: [w,h,dpr], digest, rectangles, mixed, textMix, scaleRail, fallback, events };
  await writeFile(join(out, lane + '.json'), JSON.stringify(receipt, null, 2) + '\n');
  console.log(lane, { mode, digest, move: rectangles.old, mixed: mixed.old, text: textMix.old, scaleRail, fallback, events: events.length });
}

function center(img, rgb) {
  let lo = [Infinity,Infinity], hi = [0,0];
  for (let y = 190 * dpr; y < img.height - 80 * dpr; y += dpr) {
    for (let x = 44 * dpr; x < img.width - 230 * dpr; x += dpr) {
      if (!img.pixel(x,y).every((v,i) => v === rgb[i])) continue;
      lo = [Math.min(lo[0],x),Math.min(lo[1],y)]; hi = [Math.max(hi[0],x),Math.max(hi[1],y)];
    }
  }
  assert(hi[0] > lo[0] && hi[1] > lo[1], 'painted fixture ' + rgb);
  return [(lo[0]+hi[0])/(2*dpr),(lo[1]+hi[1])/(2*dpr)];
}

function changed(a, b, [x,y,w,h]) {
  let total = 0;
  for (let iy = (y-1)*dpr; iy < (y+h+1)*dpr; iy++) {
    for (let ix = (x-1)*dpr; ix < (x+w+1)*dpr; ix++) if (!a.pixel(ix,iy).equals(b.pixel(ix,iy))) total++;
  }
  return total;
}
