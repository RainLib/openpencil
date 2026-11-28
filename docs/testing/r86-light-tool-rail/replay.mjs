#!/usr/bin/env node
// Actual composited pixels and trusted inputs, with no use of the live preview.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [mode, output, bundle] = process.argv.slice(2);
assert(output && (mode === 'pen' || (mode === 'product' && bundle)),
  'Usage: node replay.mjs pen OUTPUT | product OUTPUT BUILT_PACKAGE');
const pen = mode === 'pen';
const out = resolve(output);
await mkdir(out);
const viewports = [['wide', 1298, 1029], ['narrow', 820, 900]];
const fixture = new URL('../r79-app-topbar/untitled.op', import.meta.url);
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const fileSha = async file => sha(await readFile(file));
const wasm = bundle && join(bundle, 'op_host_web_bg.wasm');
const wasmSha256 = wasm && await fileSha(wasm);
const point = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const slots = [
  ['Sidebar', 4], ['Move', 48], ['Move Tools', 76, 12], ['Rectangle', 92], ['Primitives', 120, 12],
  ['Pen', 136], ['Text', 168], ['Frame', 200], [pen ? 'Sticky Note' : 'Comment mode', 232],
  ['Hand', 264], ['Variables', 296], ['Find layers', 328], ['Command palette', 372],
];
const write = (name, value) => writeFile(join(out, name), JSON.stringify(value, null, 2) + '\n');

async function run(base) {
  await withChrome(async b => {
    const refs = {};
    let current;
    try {
      await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source: `(${observe})()`});
      const themes = pen ? ['light'] : ['light', 'dark'];
      const ref = {browser: (await b.cdp('Browser.getVersion')).product, wasmSha256, views: refs};
      for (const theme of themes) {
        for (const [lane, w, h] of viewports) {
          current = `${theme}-${lane}`;
          await b.size(w, h, 2);
          await b.cdp('Emulation.setEmulatedMedia', {features: [
            {name: 'prefers-color-scheme', value: theme},
            {name: 'prefers-reduced-motion', value: 'no-preference'},
          ]});
          if (!pen || lane === 'wide') {
            const nav = await b.cdp('Page.navigate', {
              url: pen ? 'https://app.pen.dev/' : `${base}/?theme=${theme}&locale=en-US`,
            });
            assert(!nav.errorText, nav.errorText);
            if (pen) await penStartup(b);
          }
          refs[current] = await runView(b, base, w, h, current);
        }
      }
      if (wasm) assert.equal(await fileSha(wasm), wasmSha256, 'read-only package changed during replay');
      await write('measurements.json', ref);
    } catch (error) {
      await write('failure.json', {current, error: String(error), refs,
        visible: await b.js('document.body.innerText.slice(0,1000)').catch(() => null),
        snapshot: await b.js(`(${snapshot})(${pen})`).catch(() => null),
        inputs: await b.js('window.r86Inputs').catch(() => null)});
      await writeFile(join(out, 'failure.png'), Buffer.from(await b.shot(), 'base64')).catch(() => {});
      throw error;
    }
  });
}

async function penStartup(b) {
  await until(() => b.js(`location.origin === 'https://app.pen.dev' &&
    /Sign In/.test(document.body.innerText) && /untitled\\.pen/i.test(document.body.innerText) &&
    !!document.querySelector('canvas') && !!document.querySelector('button[aria-label="Move"]') &&
    !document.querySelector('[role="treeitem"]')`), 'blank anonymous Pen editor', 30000);
  await b.cdp('Network.emulateNetworkConditions', {
    offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0,
  });
  assert.equal(await b.js('navigator.onLine'), false);
  const settings = await b.js(`(() => {
    const r = document.querySelector('[aria-label="Settings"]').getBoundingClientRect();
    return [r.x,r.y,r.width,r.height];
  })()`);
  await b.click(point(settings));
  const appearance = await until(() => b.js(`[...document.querySelectorAll('button,[role=radio]')]
    .filter(e => e.textContent.trim() === 'Light').map(e => {
      const r = e.getBoundingClientRect();
      return [r.x,r.y,r.width,r.height];
    }).find(r => r[2] > 8 && r[3] > 8)`), 'Pen Settings → Light');
  await b.click(point(appearance));
  await delay(220);
  await b.key('Escape');
  assert.equal(await b.js("document.documentElement.classList.contains('dark')"), false);
  assert.equal(await b.js('navigator.onLine'), false);
}

async function runView(b, base, w, h, lane) {
  const snap = () => b.js(`(${snapshot})(${pen})`);
  const read = async make => make(await snap());
  const wait = (make, label, timeout) => until(() => read(make), label, timeout);
  const control = (s, label) => s.slots.find(n => n.name === label);
  const hit = async label => b.click(point((await wait(s => control(s, label), label)).box));
  const escape = async label => {
    await b.key('Escape');
    return wait(s => !s.menu.length && s.focus === label && s, `Escape returns to ${label}`);
  };
  // Out of the rail, menus, and visual tooltips without clicking unrelated chrome.
  const away = () => b.move([Math.floor(w * 0.63), 320]);
  const idle = () => delay(310);
  const arm = tool => wait(s => control(s, tool)?.pressed === 'true' && s, `${tool} became active`);
  const doc = () => get(base, '/api/mcp/document').then(({document}) => document);
  const captures = {};
  const shot = async name => {
    await b.stable();
    const bytes = Buffer.from(await b.shot(), 'base64');
    const image = screenPng(bytes);
    assert.deepEqual([image.width, image.height], [w * 2, h * 2]);
    captures[name] = sha(bytes);
    await writeFile(join(out, `${lane}-${name}.png`), bytes);
    return image;
  };
  const y = (h - 404) / 2;
  await wait(s => control(s, 'Move Tools'), 'mounted editor', 30000);
  if (await read(s => s.rail[0]) !== 8) await hit('Sidebar');
  await wait(s => s.rail[0] === 8, 'closed sidebar rail');
  await away();
  await idle();
  const initial = await arm('Move');
  assert.deepEqual(initial.view, [w, h, 2]);
  assert.equal(initial.dark, lane.startsWith('dark-'));
  if (pen) assert(initial.offline && initial.anonymous && initial.empty);
  const original = !pen && await doc();
  assert.deepEqual(initial.rail, [8, y, 36, 404]);
  const checkSlots = (s, x) => {
    assert.equal(s.slots.length, slots.length);
    for (const [name, dy, height = 28] of slots) {
      assert.deepEqual(control(s, name)?.box, [x + 4, y + dy, 28, height], name);
    }
  };
  checkSlots(initial, 8);
  const move = await shot('move');

  // Two visibly quiet regions inside the long band: the 4px vertical gap
  // between the split cluster and the Rectangle, and the outer rail gutter.
  const quiet = [[26, y + 90], [10, y + 62]];
  for (const p of quiet) {
    assert(initial.slots.every(({box: [x, top, w, h]}) =>
      p[0] < x || p[0] >= x + w || p[1] < top || p[1] >= top + h));
    await b.click(p);
    await idle();
    const still = await arm('Move');
    assert.deepEqual(still.menu, []);
    assert.equal(still.tooltip, null);
    assert.equal(still.location, initial.location);
  }
  const quietImage = await shot('quiet');
  assert.equal(regionDigest(quietImage, initial.rail), regionDigest(move, initial.rail), 'quiet clicks leave rail paint intact');

  const frame = control(initial, 'Frame');
  await b.move(point(frame.box));
  await idle();
  const frameHover = await read(s => control(s, 'Frame'));
  const hover = await shot('frame-hover');
  await b.move(point(control(initial, 'Move').box));
  await idle();
  const moveHover = await shot('move-hover');
  const moveHoverControl = await read(s => control(s, 'Move'));

  // Physical K/V and split-menu clicks exercise the original persistent
  // Scale tool. No Inspector or host test hook is called.
  await away();
  await b.key('k', 'KeyK');
  const scaled = await arm('Scale');
  assert.deepEqual(control(scaled, 'Scale').box, control(initial, 'Move').box);
  if (!pen) assert.equal(control(scaled, 'Scale').shortcut, 'K');
  await idle();
  const scale = await shot('scale');
  await b.move(point(control(scaled, 'Scale').box));
  await idle();
  const scaleHover = await shot('scale-hover');
  const scaleHoverControl = await read(s => control(s, 'Scale'));
  await b.click(quiet[0]);
  assert.deepEqual((await arm('Scale')).menu, []);
  await b.key('v', 'KeyV');
  await arm('Move');

  await hit('Move Tools');
  const moveMenu = await wait(s => s.menu.some(n => /^Scale\b/.test(n.name)) && s, 'real Move Tools');
  await idle();
  await away();
  // Focus can follow pointer exit in Pen. Capture the settled neutral row,
  // then the explicitly hovered Scale row, without changing menu semantics.
  const settledMenu = await snap();
  const rows = settledMenu.menu.filter(n => n.role === 'menuitemradio');
  const menu = settledMenu.menu.find(n => n.role === 'menu');
  assert.deepEqual(menu.box, [50, y + 76, 128, 66]);
  assert.deepEqual(rows.map(r => r.name.replace(/\s+[VK]$/, '')), ['Move', 'Scale']);
  assert.deepEqual(rows.map(r => r.box), [[55, y + 81, 118, 28], [55, y + 109, 118, 28]]);
  assert.deepEqual(rows.map(r => r.checked), ['true', 'false']);
  const menuIdle = await shot('menu');
  await b.move(point(rows[1].box));
  await idle();
  const menuHoverState = await snap();
  const menuHover = await shot('menu-scale-hover');
  const moveEscape = (await escape('Move Tools')).focus;
  await hit('Move Tools');
  await wait(s => s.menu.some(n => /^Scale\b/.test(n.name)), 'reopen selection menu');
  await idle();
  await b.click(point(rows[1].box));
  await arm('Scale');
  const chosen = await wait(s => !s.menu.length && s.focus === 'Move Tools' && s.focus, 'Scale click returns focus');
  await b.key('v', 'KeyV');
  await arm('Move');

  await hit('Primitives');
  await wait(s => s.menu.some(n => /^Ellipse\b/.test(n.name)), 'independent Primitives contains Ellipse');
  const primitiveEscape = (await escape('Primitives')).focus;
  await hit('Sidebar');
  await wait(s => s.rail[0] === 394, 'expanded sidebar rail');
  await away();
  await idle();
  const expanded = await arm('Move');
  checkSlots(expanded, 394);
  await shot('expanded');
  if (pen) {
    assert(expanded.empty && expanded.anonymous && expanded.offline);
  } else {
    assert.deepEqual(await doc(), original, 'hover, quiet points, menu and K/V are not edits');
  }
  const inputs = await b.js('window.r86Inputs.splice(0)');
  assert(inputs.length && inputs.every(e => e.trusted));
  for (const p of quiet) {
    assert(inputs.some(e => e.type === 'pointerdown' && Math.abs(e.x - p[0]) <= 0.5 && Math.abs(e.y - p[1]) <= 0.5),
      'trusted input at quiet offset ' + p);
  }
  for (const key of ['k', 'v', 'Escape']) {
    assert(inputs.some(e => e.key === key));
  }
  return {
    view: initial.view, rail: initial.rail, slots: initial.slots, expandedRail: expanded.rail,
    expandedSlots: expanded.slots, bands: initial.bands, scale: control(scaled, 'Scale'),
    hovering: {move: moveHoverControl.css, scale: scaleHoverControl.css, frame: frameHover.css},
    menu, rows, hoverRow: menuHoverState.menu.find(n => /^Scale\b/.test(n.name)),
    menuOpenFocus: moveMenu.focus, focusReturns: {moveEscape, chosen, primitiveEscape},
    quiet, inputs, captures,
    outsideCanvas: pixel(move, 45, y + 65),
    paint: samples({move, scale, hover, moveHover, scaleHover, menuIdle, menuHover}, initial.rail, menu.box),
    regions: {
      rail: regionDigest(move, initial.rail),
      selectedScale: regionDigest(scale, control(scaled, 'Scale').box),
      frameHover: regionDigest(hover, frame.box),
      moveHover: regionDigest(moveHover, control(initial, 'Move').box),
      scaleHover: regionDigest(scaleHover, control(scaled, 'Scale').box),
      menu: regionDigest(menuIdle, menu.box),
      menuHover: regionDigest(menuHover, menu.box),
    },
  };
}

function observe() {
  window.r86Inputs = [];
  for (const type of ['pointerdown', 'pointerup', 'keydown', 'focusin']) {
    addEventListener(type, e => window.r86Inputs.push({
      type, x: e.clientX, y: e.clientY, key: e.key, trusted: e.isTrusted,
      target: e.target.closest?.('button,[role]')?.getAttribute('aria-label'),
    }), true);
  }
}

function snapshot(pen) {
  const domBox = e => {
    const r = e.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height];
  };
  const box = e => {
    const a = e.dataset.opBounds?.split(',').map(Number);
    return a?.length === 4 ? [a[0], a[1], a[2] - a[0], a[3] - a[1]] : domBox(e);
  };
  const attrs = e => {
    const cs = getComputedStyle(e);
    return {bg: cs.backgroundColor, ink: cs.color, radius: cs.borderRadius, border: cs.border,
      shadow: cs.boxShadow, outline: cs.outline, pointer: cs.pointerEvents,
      font: [cs.fontSize, cs.fontWeight, cs.lineHeight]};
  };
  const glyphs = e => [...e.querySelectorAll('svg')].map(svg => {
    const cs = getComputedStyle(svg);
    return {box: domBox(svg), viewBox: svg.getAttribute('viewBox'), ink: cs.color,
      stroke: cs.stroke, strokeWidth: cs.strokeWidth, fill: cs.fill, opacity: cs.opacity,
      marks: [...svg.children].filter(child => child instanceof SVGGraphicsElement).map(child => {
        const r = child.getBBox();
        const style = getComputedStyle(child);
        return {tag: child.localName, bbox: [r.x, r.y, r.width, r.height], stroke: style.stroke, fill: style.fill};
      })};
  });
  const desc = e => {
    const role = e.getAttribute('role') || e.localName;
    const name = e.getAttribute('aria-label') || (e.innerText ?? e.textContent).trim().replace(/\s+/g, ' ').slice(0, 70);
    const selected = e.getAttribute('aria-pressed') ?? (pen && /^(Move|Scale)$/.test(name)
      ? String(getComputedStyle(e).borderTopWidth === '1px') : null);
    return {name, role, box: box(e), pressed: selected, checked: e.getAttribute('aria-checked'),
      shortcut: e.getAttribute('aria-keyshortcuts'), tab: e.tabIndex,
      ...(pen ? {css: attrs(e), glyphs: glyphs(e), parts: role === 'menuitemradio'
        ? [...e.querySelectorAll('span')].filter(s => s.childElementCount === 0 && s.textContent.trim())
          .map(s => ({name: s.textContent.trim(), box: box(s), ink: getComputedStyle(s).color,
            font: getComputedStyle(s).fontSize})) : undefined} : {})};
  };
  const selection = pen && document.querySelector('button[aria-label="Move"],button[aria-label="Scale"]');
  const toolbar = !pen && document.querySelector('[data-op-a11y-id="3000"]');
  const sel = selection ? box(selection) : null;
  const rail = pen ? (sel && [sel[0] - 4, sel[1] - 48, 36, 404]) : (toolbar && box(toolbar));
  const all = [...document.querySelectorAll(pen ? 'button' : '[data-op-a11y-id]')];
  const menues = [...document.querySelectorAll('[role=menu],[role^=menuitem]')].filter(e => box(e)[2] > 0);
  return {
    view: [innerWidth, innerHeight, devicePixelRatio], location: location.origin,
    dark: pen ? document.documentElement.classList.contains('dark') : matchMedia('(prefers-color-scheme: dark)').matches,
    offline: !navigator.onLine, anonymous: pen && /Sign In/.test(document.body.innerText),
    empty: !document.querySelector('[role=treeitem]'),
    rail, bands: selection ? [...selection.parentElement.parentElement.parentElement.children]
      .filter(e => box(e)[2] === 36).map(desc) : undefined,
    slots: rail ? all.filter(e => {
      const [x, y, w, h] = box(e);
      return x === rail[0] + 4 && w === 28 && h > 0 && y >= rail[1] && y < rail[1] + rail[3];
    }).map(desc) : [],
    focus: document.activeElement.getAttribute('aria-label'),
    tooltip: document.querySelector('[role=tooltip]')?.textContent ?? null,
    menu: menues.map(desc),
  };
}

const pixel = (image, x, y) => [...image.pixel(Math.floor(x * 2), Math.floor(y * 2))];
function samples({move, scale, hover, moveHover, scaleHover, menuIdle, menuHover}, [x, y], [mx, my, mw]) {
  const rail = (image, dx, dy) => pixel(image, x + dx, y + dy);
  const menu = (image, dx, dy) => pixel(image, mx + dx, my + dy);
  return {
    body: rail(move, 7, 83), outline: rail(move, 18, 0.5),
    move: rail(move, 18, 50), moveOutline: rail(move, 18, 48.5),
    scale: rail(scale, 18, 50), scaleOutline: rail(scale, 18, 48.5),
    moveHover: rail(moveHover, 18, 50), scaleHover: rail(scaleHover, 18, 50),
    frameIdle: rail(move, 18, 202), frameHover: rail(hover, 18, 202),
    frameHoverOutside: rail(hover, 18, 198), disclosure: rail(move, 9, 82),
    disclosureOpen: rail(menuIdle, 9, 82),
    menuBody: menu(menuIdle, mw - 4, 22), menuOutline: menu(menuIdle, mw - 0.5, 22),
    menuMove: menu(menuIdle, mw - 27, 18), menuScale: menu(menuIdle, mw - 27, 46),
    menuHover: menu(menuHover, mw - 27, 46),
  };
}

function regionDigest(image, [x, y, w, h]) {
  const bytes = [];
  for (let py = y * 2; py < (y + h) * 2; py++) {
    for (let px = x * 2; px < (x + w) * 2; px++) bytes.push(...image.pixel(px, py));
  }
  return sha(Buffer.from(bytes));
}

if (pen) await run();
else await withDaemon(bundle, false, run, fixture);
