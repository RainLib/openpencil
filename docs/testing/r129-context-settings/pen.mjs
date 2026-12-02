#!/usr/bin/env node
// Measure real context settings in the disposable, anonymous editor.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';
import { measureSnaps } from './gestures.mjs';

const out = process.argv[2];
assert(out, 'Supply an output directory');
await mkdir(out, { recursive: true });

function capture() {
  const rect = e => {
    const { x, y, width, height } = e.getBoundingClientRect();
    return [x, y, width, height].map(n => Math.round(n * 1000) / 1000);
  };
  const label = e => (e.getAttribute('aria-label') || e.title || e.innerText || '').trim();
  const visible = e => {
    const [x, y, w, h] = rect(e);
    return x < innerWidth && y < innerHeight && x + w > 0 && y + h > 0 && w > 0 && h > 0
      && getComputedStyle(e).visibility === 'visible';
  };
  const describe = e => ({ label: label(e), box: rect(e), role: e.getAttribute('role'),
    checked: e.getAttribute('aria-checked'), expanded: e.getAttribute('aria-expanded'),
    selected: e.getAttribute('aria-selected'), tag: e.tagName });
  const list = query => [...document.querySelectorAll(query)].filter(visible);
  const fields = list('input').map(e => [e.parentElement.innerText?.trim(), e])
    .filter(([name]) => /^[XYWH]$/.test(name));
  return {
    menus: list('[role=menu]').map(e => ({ ...describe(e),
      items: [...e.querySelectorAll('[role^=menuitem]')].filter(row => row.closest('[role=menu]') === e && visible(row)).map(describe) })),
    rows: list('[role=treeitem]').map(describe),
    active: describe(document.activeElement),
    buttons: list('button,[role=button]').map(describe).filter(e => e.label && e.label.length < 90),
    fields: Object.fromEntries(fields.map(([name, e]) => [name, e.value])),
    fieldBoxes: Object.fromEntries(fields.map(([name, e]) => [name, rect(e)])),
    zoomText: document.querySelector('button[aria-label="Zoom level"]')?.innerText?.trim() ?? null,
    settings: list('[role=dialog],[role=tab],h1,h2,h3').map(describe).filter(e => e.label && e.label.length < 160),
  };
}

function traceInput() {
  window.settingsInputs = [];
  for (const type of ['keydown', 'pointerdown', 'contextmenu']) {
    addEventListener(type, e => {
      if (e.isTrusted) {
        const target = e.target.closest?.('[role^=menuitem]');
        window.settingsInputs.push([type, e.key ?? null, e.clientX ?? null, e.clientY ?? null, target?.innerText ?? null]);
      }
    }, true);
  }
}

const center = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const names = ['Show pixel grid', 'Snap to pixel grid', 'Snap to objects', 'Open settings…'];
const rows = ui => ui.menus.flatMap(m => m.items);
const publicRead = (url, method, type) => publicPenBoot(url, method, type) ||
  (url.origin === 'https://app.pen.dev' && method === 'GET' &&
   /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

async function probe(b, [w, h]) {
  await b.size(w, h, 2);
  const gate = await guardNetwork(b, publicRead);
  await b.cdp('Page.navigate', { url: 'https://app.pen.dev/' });
  await until(() => b.js('/Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)').catch(() => false),
    'anonymous empty Pen editor', 22000);
  await b.js(`(${traceInput})()`);
  const ui = () => b.js(`(${capture})()`);
  const settle = async () => { await b.stable(); await delay(170); };
  const shot = async name => writeFile(join(out, `pen-${w}-${name}.png`), Buffer.from(await b.shot(), 'base64'));
  const click = item => b.click(center(item.box));
  const button = label => until(async () => (await ui()).buttons.find(n => n.label === label), label);
  const menuItem = label => until(async () => rows(await ui()).find(n => n.label === label), label);
  const menus = async () => (await ui()).menus;
  const pressEscape = async () => { await b.key('Escape'); await settle(); };
  const open = async target => {
    await b.click(target, { button: 'right' });
    await menuItem('Settings');
    await settle();
    const opener = await menuItem('Settings');
    await b.move(center(opener.box));
    const child = () => menus().then(list => list.find(m => m.items.some(n => n.label === names[0])));
    await until(child, 'Settings hover');
    await settle();
    const stable = await child();
    assert(stable, 'Settings child must still be visible after its entrance');
    return { opener, child: stable };
  };

  await b.click([w * 0.63, h * 0.36]);
  await b.key('r', 'KeyR');
  await b.drag([w * 0.57, h * 0.42], [w * 0.57 + 74, h * 0.42 + 47]);
  await settle();
  if (!(await ui()).buttons.some(n => n.label === 'Layers')) {
    await click(await button('Sidebar'));
    await settle();
  }
  if (!(await ui()).rows.some(n => n.label === 'Rectangle')) {
    await click(await button('Layers'));
  }
  const rect = await until(async () => (await ui()).rows.find(n => n.label === 'Rectangle'), 'real Rectangle row');
  const target = [199, center(rect.box)[1]];
  assert(target[0] > rect.box[0] && target[0] < rect.box[0] + rect.box[2]);
  const first = await open(target);
  assert.deepEqual(first.child.items.map(row => row.label), names);
  assert.deepEqual(first.child.items.map(row => row.checked), ['true', 'true', 'true', null]);
  await shot('layer-settings');
  await pressEscape();
  const hoverEscape = await ui();

  const toggles = [];
  for (const label of names.slice(0, 3)) {
    if ((await menus()).length) await pressEscape();
    const menu = await open(target);
    const row = menu.child.items.find(n => n.label === label);
    const point = center(row.box);
    // Cross into the submenu at the opener's height before moving down
    // to a check row, as a regular pointer does.
    await b.move([point[0], center(menu.opener.box)[1] + 10]);
    await delay(100);
    await click(row);
    await settle();
    const afterClick = await ui();
    if (afterClick.menus.length) await pressEscape();
    const after = await open(target);
    if (after.child.items.find(n => n.label === label).checked === row.checked) {
      const recent = await b.js('window.settingsInputs.slice(-12)');
      await shot('toggle-missed');
      throw Error(`No change for ${label}. Pointer receipts ${JSON.stringify(recent)}`);
    }
    toggles.push({ label, before: row.checked, menuCountAfterClick: afterClick.menus.length,
      focusAfterClick: afterClick.active, after: after.child.items.map(n => n.checked) });
    await pressEscape();
  }

  // Keyboard open from the same pointer menu, without hovering the child.
  await b.click(target, { button: 'right' });
  await menuItem('Settings');
  await settle();
  const keys = [];
  for (const key of ['End', 'ArrowRight', 'ArrowDown', 'Escape', 'Escape']) {
    await b.key(key);
    await settle();
    const s = await ui();
    keys.push({ key, active: s.active, menuCount: s.menus.length });
  }
  if ((await menus()).length) await pressEscape();
  const gestures = process.env.OPENPENCIL_R129_GESTURES === '1'
    ? await measureSnaps(b, ui, [w, h], open, pressEscape, shot) : null;

  // A blank canvas and the layer row must share the same setting values.
  const background = [w * 0.67, h * 0.73];
  await b.click(background);
  await settle();
  const blank = await open(background);
  assert.deepEqual(blank.child.items.map(n => n.checked), ['false', 'false', 'false', null]);
  await shot('canvas-settings');
  await click(blank.child.items.at(-1));
  await settle();
  const settings = await ui();
  await shot('open-settings');
  const inputs = await b.js('window.settingsInputs');
  assert(inputs.some(i => i[0] === 'contextmenu') && inputs.some(i => i[0] === 'keydown'));
  const network = gate.result();
  assert(network.delivered.every(([method, origin]) => method === 'GET' && origin === 'https://app.pen.dev'));
  return { viewport: [w, h, 2], target, first, hoverEscape: { active: hoverEscape.active, menuCount: hoverEscape.menus.length },
    toggles, keys, background, blank, openedSettings: { active: settings.active, menus: settings.menus, panel: settings.settings,
      buttons: settings.buttons.filter(e => /setting|general|keyboard|language|appearance|snapping/i.test(e.label)) },
    gestures, inputs, network: { publicReadCount: network.delivered.length, blockedCount: network.blocked.length } };
}

const sizes = [[1298, 1029], [820, 760]].filter(([w]) =>
  !process.env.OPENPENCIL_R129_WIDTH || Number(process.env.OPENPENCIL_R129_WIDTH) === w);
assert(sizes.length);
for (const size of sizes) {
  await withChrome(async b => {
    const report = await probe(b, size);
    await writeFile(join(out, `pen-${size[0]}.json`), JSON.stringify(report, null, 2) + '\n');
  });
}
