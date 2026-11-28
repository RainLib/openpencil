#!/usr/bin/env node
// Measure the public Pen scratch editor and the real daemon-served editor at
// matching CSS sizes and DPR. No custom editor HTML or Wasm is involved.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, click, clickControl, evaluate, key, move, observe, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';
import { checkProduct } from './product-checks.mjs';

const [kind, directory, size, theme, ...args] = process.argv.slice(2);
assert(directory && ['pen', 'product'].includes(kind) && ['wide', 'narrow'].includes(size) && ['dark', 'light'].includes(theme),
  'Usage: capture.mjs pen|product output wide|narrow dark|light [loopback URL] [--states] [--assert-r79|--assert-baseline]');
const view = size === 'wide' ? wide : narrow;
const out = resolve(directory);
const origin = kind === 'pen' ? 'https://app.pen.dev' : new URL(args[0]).origin;
if (kind === 'product') assert(new URL(origin).hostname === '127.0.0.1' && new URL(origin).protocol === 'http:');
await mkdir(out, { recursive: true });
const browser = await openChrome(chrome, out);
const ev = js => evaluate(browser, js);
const snap = () => snapshot(browser);
const press = name => clickControl(browser, name);
const coords = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const pointerAway = () => move(browser, Math.round(view[0] * .6), 125);

function domTopBar() {
  const box = e => {
    const r = e.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height];
  };
  function node(e) {
    const cs = getComputedStyle(e);
    return { name: e.getAttribute('aria-label') || e.title || e.textContent.trim().slice(0, 70),
      role: e.getAttribute('role') || e.localName, rect: box(e), disabled: e.disabled ?? null,
      attrDisabled: e.getAttribute('aria-disabled'), pressed: e.getAttribute('aria-pressed'),
      focused: document.activeElement === e, focusVisible: e.matches(':focus-visible'),
      cursor: cs.cursor, color: cs.color, background: cs.backgroundColor, border: cs.borderColor,
      outline: cs.outline, shadow: cs.boxShadow, radius: cs.borderRadius, size: cs.fontSize, family: cs.fontFamily,
      weight: cs.fontWeight, opacity: cs.opacity, transition: cs.transition };
  }
  const inRow = e => {
    const [x, y, w, h] = box(e);
    const css = getComputedStyle(e);
    return w > 0 && h > 0 && x < innerWidth && y >= 0 && y < 52 && css.visibility === 'visible' && css.display !== 'none';
  };
  const elements = [...document.querySelectorAll('button,[role=button],[role=tab],a')].filter(inRow);
  const title = [...document.querySelectorAll('span,div,button')]
    .filter(e => e.childElementCount === 0 && /untitled\.pen/i.test(e.textContent.trim())).filter(inRow);
  return { dark: document.documentElement.classList.contains('dark'), controls: elements.map(node),
    titles: title.map(node), titleLineage: title.map(e => [e, e.parentElement, e.parentElement.parentElement,
      e.parentElement.parentElement.parentElement].map(node)),
    status: title.flatMap(e => [...e.parentElement.parentElement.querySelectorAll('span')].map(node)) };
}

async function open() {
  await browser.call('Page.enable');
  await viewport(browser, kind === 'pen' ? wide : view);
  await browser.call('Emulation.setEmulatedMedia', { features: [
    { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'no-preference' },
  ] });
  const nav = await browser.call('Page.navigate', { url: origin + (kind === 'pen' ? '/' : `/?theme=${theme}&locale=en-US`) });
  assert(!nav.errorText, nav.errorText);
  if (kind === 'pen') {
    await waitFor(() => ev(`location.origin === '${origin}' && !!document.querySelector('canvas') &&
      /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label=Frame]')`), 'public anonymous Pen editor', 25000);
    await observe(browser);
    const before = await snap();
    assert(/untitled\.pen/i.test(before.text) && !before.controls.some(c => c.role === 'treeitem'), 'expected one new blank scratch document');
    await browser.call('Network.enable');
    await browser.call('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
    assert(!(await snap()).online);
    await press('Settings');
    const text = theme === 'dark' ? 'Dark' : 'Light';
    const choice = await waitFor(() => ev(`[...document.querySelectorAll('button,[role=radio]')].filter(e =>
      e.textContent.trim() === ${JSON.stringify(text)}).map(e => {
        const r = e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height];
      }).find(r => r[2] > 8 && r[3] > 8)`), 'public appearance control');
    await click(browser, ...coords(choice));
    await sleep(210);
    await key(browser, 'Escape');
    await viewport(browser, view);
    assert.equal((await ev(`(${domTopBar})()`)).dark, theme === 'dark');
  } else {
    await waitFor(() => ev(`document.documentElement.getAttribute('data-op-smoke') === 'ok'`), 'daemon editor mount', 30000);
    await observe(browser);
    await waitFor(async () => {
      const { controls } = await snap();
      return controls.some(c => c.a11y === '43540') && !controls.some(c => c.role === 'treeitem');
    }, 'empty file-bound professional editor');
  }
  await pointerAway();
  await sleep(450);
  assert.deepEqual((await snap()).viewport, view);
}

async function penFocus(name) {
  await click(browser, Math.round(view[0] * .72), 169);
  const seen = [];
  for (let i = 0; i < 90; i++) {
    await key(browser, 'Tab', i < 25 ? 8 : 0);
    await sleep(16);
    const state = await ev(`(${domTopBar})()`);
    const focus = state.controls.find(c => c.focused);
    if (focus) seen.push(focus.name);
    if (focus?.name === name && focus.focusVisible) {
      await shot(browser, join(out, `${name}-focus.png`));
      return { focus, seen };
    }
  }
  return { focus: null, seen };
}

function editorChrome(s) {
  return s.controls.filter(c => c.rect[1] < 52 && c.rect[2] < view[0]).map(c => ({
    a11y: c.a11y, label: c.label ?? c.text, rect: c.rect, disabled: c.disabled, pressed: c.pressed, role: c.role ?? c.tag,
  }));
}

try {
  await open();
  const state = await snap();
  const receipt = { kind, size, theme, view, chrome: browser.meta.version.product, source: state.path, online: state.online,
    title: state.title, row: editorChrome(state), dom: kind === 'pen' ? await ev(`(${domTopBar})()`) : undefined,
    canvas: await ev(`[...document.querySelectorAll('canvas')].map(c => [c.width, c.height])`) };
  await shot(browser, join(out, 'away.png'));
  await json(out, 'away.json', receipt);
  if (kind === 'pen' && args.includes('--states')) {
    for (const name of ['pen.dev menu', 'Dashboard', 'Start presentation']) {
      const control = receipt.row.find(c => c.label === name);
      assert(control, `missing reference target ${name}`);
      const xy = coords(control.rect);
      await move(browser, ...xy);
      await sleep(215);
      await shot(browser, join(out, `${name}-hover.png`));
      await json(out, `${name}-hover.json`, await ev(`(${domTopBar})()`));
      await button(browser, ...xy, true);
      await shot(browser, join(out, `${name}-pressed.png`));
      await json(out, `${name}-pressed.json`, await ev(`(${domTopBar})()`));
      await button(browser, ...xy, false);
      await key(browser, 'Escape');
      await pointerAway();
    }
    if (args.includes('--focus')) {
      await json(out, 'focus.json', { file: await penFocus('pen.dev menu'), projects: await penFocus('Dashboard') });
    }
  }
  if (kind === 'product' && (args.includes('--assert-r79') || args.includes('--assert-baseline'))) {
    await checkProduct(browser, out, view, pointerAway, args.includes('--assert-baseline'));
  }
  if (kind === 'product' && args.includes('--states')) {
    for (const name of ['File menu', 'Dashboard']) {
      const control = receipt.row.find(c => c.label === name);
      assert(control, `missing product trigger ${name}`);
      const xy = coords(control.rect);
      await move(browser, ...xy);
      await sleep(215);
      await shot(browser, join(out, `${name}-hover.png`));
      await button(browser, ...xy, true);
      await sleep(100);
      await shot(browser, join(out, `${name}-pressed.png`));
      await button(browser, ...xy, false);
      await key(browser, 'Escape');
      await pointerAway();
      await waitFor(async () => (await snap()).controls.some(c => c.a11y === '1021'), 'back to the editor');
      await sleep(220);
    }
  }
  console.log(JSON.stringify({ ...receipt, dom: undefined }));
} catch (error) {
  await json(out, 'failed.json', { error: String(error), state: await snap().catch(() => null) });
  await shot(browser, join(out, 'failed.png')).catch(() => {});
  throw error;
} finally {
  await Promise.race([browser.close(), sleep(3500)]);
}
