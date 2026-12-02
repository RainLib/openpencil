#!/usr/bin/env node
// Disposable, offline anonymous Pen interaction evidence for R95.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const [dir, view = 'narrow'] = process.argv.slice(2);
const size = { narrow: [820, 900], wide: [1298, 1029] }[view];
assert(dir && size, 'Usage: node reference.mjs OUT narrow|wide');
const out = resolve(dir);
await mkdir(out, { recursive: true });
const mid = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const names = ['Align left', 'Align center', 'Align right', 'Align top', 'Align middle', 'Align bottom'];

await withChrome(async b => {
  const [w, h] = size;
  await b.size(w, h, 2);
  const navigation = await b.cdp('Page.navigate', { url: 'https://app.pen.dev/' });
  assert(!navigation.errorText);
  await until(() => b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) &&
    /untitled\\.pen/i.test(document.body.innerText) && document.querySelector('canvas') &&
    document.querySelector('[aria-label="Move"]') && !document.querySelector('[role="treeitem"]') ? true : false`)
    .catch(() => false), 'anonymous blank Pen', 25000);
  await b.cdp('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
  assert.equal(await b.js('navigator.onLine'), false);
  await b.js(`window.r95=[];for(const t of ['pointerdown','pointerup','keydown','beforeinput','focusin'])
    addEventListener(t,e=>r95.push({type:t,key:e.key??null, trusted:e.isTrusted}),true)`);
  const snapshot = () => b.js(`(() => {
    const bounds=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]};
    const buttons=[...document.querySelectorAll('button,[role=button],[role=menuitem]')]
      .map(e=>({label:e.getAttribute('aria-label')||e.title||e.innerText.trim(),box:bounds(e),
        disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',tab:e.tabIndex,active:e===document.activeElement}))
      .filter(e=>e.box[2]>0&&e.box[3]>0);
    const rows=[...document.querySelectorAll('[role=treeitem]')].map(e=>({label:e.getAttribute('aria-label')||e.innerText,
      selected:e.getAttribute('aria-selected')==='true',box:bounds(e),buttons:[...e.querySelectorAll('button')]
        .map(c=>({label:c.getAttribute('aria-label')||c.title,box:bounds(c)}))}));
    return {buttons,rows};
  })()`);
  const at = (x, y) => [Math.round(w * .43) + x, Math.round(h * .32) + y];
  const draw = async (letter, code, x, y, ww, hh) => {
    await b.key(letter, code);
    await b.drag(at(x, y), at(x + ww, y + hh));
  };
  const [a, c, oval, text] = [at(50, 30), at(160, 110), at(-44, 183), at(160, 183)];
  await b.click(at(0, 0));
  await draw('r', 'KeyR', 0, 0, 100, 60);
  await draw('r', 'KeyR', 131, 90, 58, 40);
  await draw('o', 'KeyO', -80, 158, 72, 50);
  await b.key('t', 'KeyT');
  await b.click(at(145, 172));
  await b.cdp('Input.insertText', { text: 'R95 text' });
  await b.key('Escape', 'Escape');
  await b.key('v', 'KeyV');
  await delay(450);
  const align = state => state.buttons.filter(c => names.includes(c.label));
  const selected = n => until(() => b.js(`document.body.innerText.includes('${n} selected')`), `${n} selected`);
  const pick = async (...points) => {
    await b.click([Math.round(w * .22), 215]);
    for (let i = 0; i < points.length; i++) await b.click(points[i], { modifiers: i > 0 ? 8 : 0 });
    await selected(points.length);
  };
  const shot = async tag => {
    await b.stable();
    await writeFile(join(out, `${view}-${tag}.png`), Buffer.from(await b.shot(), 'base64'));
  };
  const record = async tag => {
    await shot(tag);
    return await snapshot();
  };
  await pick(a, c);
  const rectangles = await record('rectangles');
  await pick(a, oval);
  const mixed = await record('rectangle-ellipse');
  const painted = async tag => {
    await b.stable();
    const png = await b.shot();
    await writeFile(join(out, `${view}-${tag}.png`), Buffer.from(png, 'base64'));
    const img = screenPng(png);
    const span = y => {
      const positions = [];
      for (let x = at(-110, 0)[0] * 2; x <= at(130, 0)[0] * 2; x++) {
        const pixel = img.pixel(x, y * 2);
        if (pixel.every(v => v === 204)) positions.push(x / 2);
      }
      assert(positions.length > 80, `visible fill of rectangle/ellipse at y=${y}`);
      return [positions[0], positions.at(-1)];
    };
    return { rect: span(a[1]), ellipse: span(oval[1]) };
  };
  const modified = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const original = await painted('mixed-before');
  await b.click(mid(align(mixed)[0].box));
  const left = await painted('mixed-left');
  const label = () => b.js('document.activeElement.getAttribute("aria-label")||document.activeElement.title||null');
  const pointerFocus = await label();
  await b.key('Tab', 'Tab');
  const tabFocus = await label();
  await b.key('z', 'KeyZ', modified);
  const restored = await painted('mixed-undo-left');
  assert.equal(pointerFocus, 'Align left');
  assert.equal(tabFocus, 'Align center');
  assert(Math.abs(left.rect[0] - left.ellipse[0]) <= 1 && original.rect[0] - left.rect[0] > 78);
  assert(Math.abs(restored.rect[0] - original.rect[0]) <= 1 && Math.abs(restored.ellipse[0] - original.ellipse[0]) <= 1);
  const edits = { pointerFocus, tabFocus, original, left, restored };

  await pick(a, c, oval);
  const three = await record('three');
  await b.click(a, { button: 'right' });
  const context = await record('context');
  await b.key('Escape', 'Escape');
  await delay(250);
  await pick(a, text);
  const withText = await record('rectangle-text');
  const sidebar = withText.buttons.find(c => /sidebar/i.test(c.label) && c.box[0] < 60);
  assert(sidebar);
  await b.click(mid(sidebar.box));
  const tab = await until(async () => (await snapshot()).buttons.find(c => c.label === 'Layers' && c.box[0] > 0), 'Layers tab');
  await delay(250);
  await b.click(mid((await snapshot()).buttons.find(c => c.label === tab.label).box));
  await until(async () => (await snapshot()).rows.length >= 4, 'four visible Layers rows');
  const layers = await record('layers');
  const ellipse = layers.rows.find(r => /ellipse/i.test(r.label));
  assert(ellipse);
  await b.move(mid(ellipse.box));
  await b.stable();
  const row = (await snapshot()).rows.find(r => r.label === ellipse.label);
  const isLock = c => /^(lock|toggle lock)( layer)?(?:\n|$)/i.test(c.label);
  let lock = row.buttons.find(isLock);
  if (!lock) {
    await b.click(mid(row.box), { button: 'right' });
    await delay(250);
    const menu = await record('layer-menu');
    lock = menu.buttons.find(isLock);
    const settings = menu.buttons.find(c => c.label === 'Settings');
    if (!lock && settings) {
      await b.move(mid(settings.box));
      await delay(350);
      lock = (await record('settings')).buttons.find(isLock);
    }
  }
  let locked;
  if (lock) {
    await b.click(mid(lock.box));
    await b.stable();
    const rect = layers.rows.find(r => /rectangle/i.test(r.label));
    await b.click(mid(rect.box));
    await b.click(mid(row.box), { modifiers: modified });
    locked = { lock: lock.label, ...(await record('locked')) };
  }
  const events = await b.js('window.r95');
  assert(events.length && events.every(e => e.trusted));
  for (const state of [rectangles, mixed, three, withText]) {
    assert.deepEqual(align(state).map(c => c.label), names);
    assert(align(state).every(c => c.box[1] === 129 && c.tab === 0 && !c.disabled));
  }
  const result = { rectangles, mixed, three, context, withText, layers, locked, edits, events };
  await writeFile(join(out, `${view}.json`), JSON.stringify(result, null, 2) + '\n');
  console.log(view, { boxes: align(mixed), edits, lock: locked?.lock,
    lockedRows: locked?.rows.map(({ label, selected }) => ({ label, selected })), lockedButtons: locked && align(locked) });
});
