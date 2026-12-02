#!/usr/bin/env node
// Observe only public, visible UI in a disposable anonymous tab. All editor
// input after startup is offline and dispatched through Chrome's input path.
import assert from 'node:assert/strict';
import {mkdir, mkdtemp, readFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome, waitFor} from '../r11-render-performance/cdp.mjs';
import {button, click, evaluate, key, move, shot} from '../r27-presentation/capture.mjs';
import {chrome, json, media, narrow, viewport, wide} from '../r32-presentation-camera/capture.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [dir] = process.argv.slice(2);
assert(dir, 'Usage: node pen-reference.mjs /new-output');
const out = resolve(dir);
await mkdir(out);
const profile = await mkdtemp(join(tmpdir(), 'r80-pen-chrome-'));
let browser;
try {
  browser = await openChrome(process.env.OPENPENCIL_CHROME_BIN || chrome, profile);
  await browser.call('Page.enable');
  await viewport(browser, wide);
  await media(browser, false);
  const nav = await browser.call('Page.navigate', {url:'https://app.pen.dev/'});
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate(browser, `location.origin==='https://app.pen.dev' && document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && /untitled\.pen/i.test(document.body.innerText) &&
    document.querySelector('[aria-label="Move"]') && !document.querySelector('[role="treeitem"]') ? true : false`),
  'anonymous blank Pen editor', 24000);
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions', {offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await evaluate(browser, 'navigator.onLine'), false);
  await evaluate(browser, `(${install})()`);
  for (const [name, size] of [['wide', wide], ['narrow', narrow]]) {
    await viewport(browser, size);
    await move(browser, size[0] - 150, 330);
    await sleep(330);
    const initial = await evaluate(browser, 'r80.snapshot()');
    await shot(browser, join(out, name+'-rail.png'));
    const chevron = initial.rail.find(c => c.label === 'Move Tools');
    assert.deepEqual(chevron.box.slice(2), [28,12]);
    const point = ([x,y,w,h]) => [x+w/2, y+h/2];
    const frame = initial.rail.find(c => c.label === 'Frame');
    await move(browser, ...point(frame.box));
    await sleep(560);
    const hover = await evaluate(browser, 'r80.snapshot()');
    await shot(browser, join(out, name+'-hover.png'));
    await click(browser, ...point(chevron.box));
    await waitFor(() => evaluate(browser, 'r80.snapshot().menu.length'), 'selection menu');
    await sleep(180);
    await shot(browser, join(out, name+'-selection-menu.png'));
    const menu = await evaluate(browser, 'r80.snapshot()');
    await key(browser,'Escape');
    await sleep(200);
    const escape = await evaluate(browser, 'r80.snapshot()');
    assert.equal(escape.focus?.label, 'Move Tools');
    assert.deepEqual(escape.menu, []);
    const rows = menu.menu.filter(c => c.role === 'menuitemradio');
    assert.deepEqual(rows.map(c => c.text), ['Move V','Scale K']);
    await click(browser, ...point(chevron.box));
    await sleep(180);
    await click(browser, ...point(rows[1].box));
    await sleep(200);
    const scale = await evaluate(browser, 'r80.snapshot()');
    assert.equal(scale.move?.label, 'Scale');
    await shot(browser, join(out, name+'-scale.png'));
    await key(browser,'v');
    await sleep(180);
    const restored = await evaluate(browser, 'r80.snapshot()');
    assert.equal(restored.move?.label, 'Move');
    await click(browser, ...point(restored.rail.find(c => c.label === 'Sidebar').box));
    await sleep(240);
    await move(browser, size[0] - 100, 300);
    const expanded = await evaluate(browser, 'r80.snapshot()');
    assert(expanded.move.box[0] > initial.move.box[0]+200);
    await shot(browser, join(out, name+'-expanded.png'));

    const primitives = expanded.rail.find(c => c.label === 'Primitives');
    await click(browser, ...point(primitives.box));
    await waitFor(() => evaluate(browser, 'r80.snapshot().menu.some(e=>e.text.startsWith("Ellipse"))'), 'Pen Primitives menu');
    await sleep(180);
    const shapeMenu = await evaluate(browser, 'r80.snapshot()');
    await key(browser,'Escape');
    await sleep(180);
    const shapeEscape = await evaluate(browser, 'r80.snapshot()');
    assert.equal(shapeEscape.focus?.label, 'Primitives');
    await click(browser, ...point(primitives.box));
    await sleep(210);
    // Geometry from the settled menu (the earlier snapshot can be mid-scale).
    const shape = (await evaluate(browser, 'r80.snapshot()')).menu.find(e=>/^Ellipse\b/.test(e.text));
    assert(shape);
    await click(browser, ...point(shape.box));
    await sleep(180);
    const from = [Math.round(size[0]*.62), Math.round(size[1]*.56)];
    const to = [from[0]+58, from[1]+44];
    await move(browser, ...from);
    await button(browser, ...from, true);
    for (let i=1; i<=8; i++) {
      await move(browser, from[0]+58*i/8, from[1]+44*i/8, true);
      await sleep(15);
    }
    await button(browser, ...to, false);
    const hasEllipse = () => evaluate(browser, '/(?:^|\\n)Appearance\\nEllipse(?:\\n|$)/.test(document.body.innerText)');
    const ellipse = await waitFor(hasEllipse,
      'authored Pen ellipse');
    await shot(browser, join(out, name+'-ellipse.png'));
    await key(browser,'z', process.platform==='darwin'?4:2);
    const undo = await waitFor(async()=>!(await hasEllipse()),
      'one Pen Undo removes the actual ellipse');
    await shot(browser, join(out, name+'-ellipse-undo.png'));
    const center = [2*(from[0]+29),2*(from[1]+22)];
    const pixel = async state => [...screenPng(await readFile(join(out,`${name}-${state}.png`))).pixel(...center)];
    const ink = {before:await pixel('expanded'),added:await pixel('ellipse'),undo:await pixel('ellipse-undo')};
    assert.notDeepEqual(ink.before, ink.added);
    assert.deepEqual(ink.before, ink.undo);
    await key(browser,'r');
    await key(browser,'v');
    const edit = {ellipse, undo, from, to, ink, state:await evaluate(browser, 'r80.snapshot()')};
    await click(browser, ...point(expanded.rail.find(c => c.label === 'Sidebar').box));
    await sleep(240);
    await json(out, name+'.json', {initial, hover, menu, escape, scale, restored, expanded, shapeMenu, shapeEscape, edit});
  }
  await json(out, 'complete.json', {browser:browser.meta.version, offline:true, sameTab:true});
} catch (error) {
  if (browser) {
    await json(out, 'failure.json', {error:String(error), state:await evaluate(browser,'r80.snapshot()').catch(()=>null),
      text:await evaluate(browser,'document.body.innerText.slice(0,1000)').catch(()=>null)});
    await shot(browser,join(out,'failure.png')).catch(()=>{});
  }
  throw error;
} finally {
  if (browser) await Promise.race([browser.close(), sleep(3500)]);
  await rm(profile, {recursive:true,force:true,maxRetries:6,retryDelay:100});
}
process.exit(0);

function install() {
  const box = e => {const r=e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height];};
  const desc = e => {
    if (!e) return null;
    const css = getComputedStyle(e);
    const icon = e.querySelector('svg');
    return {tag:e.localName, label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      expanded:e.getAttribute('aria-expanded'), pressed:e.getAttribute('aria-pressed'), checked:e.getAttribute('aria-checked'),
      tab:e.tabIndex, text:e.innerText?.trim().replace(/\s+/g,' ').slice(0,50), box:box(e),
      bg:css.backgroundColor, color:css.color, radius:css.borderRadius, border:css.borderColor, borderWidth:css.borderWidth,
      strokeWidth:icon?.getAttribute('stroke-width'), glyph:icon?box(icon):null};
  };
  const events=[];
  for (const type of ['pointermove','pointerdown','pointerup','keydown','focusin']) addEventListener(type,e=>
    events.push({type,key:e.key,x:e.clientX,y:e.clientY,trusted:e.isTrusted,label:e.target.getAttribute?.('aria-label')}),true);
  window.r80 = {snapshot() {
    const move=document.querySelector('button[aria-label="Move"], button[aria-label="Scale"]');
    const rect=box(move);
    const rail=[...document.querySelectorAll('button')].filter(e=>{
      const [x,y,w,h]=box(e);
      return Math.abs(x-rect[0])<4 && y>=rect[1]-65 && w>=22 && w<=40 && h>0;
    }).map(desc);
    const bands=[...move.parentElement.parentElement.parentElement.children].map(desc).filter(c=>c.box[2]===36);
    const menu=[...document.querySelectorAll('[role="menu"], [role^="menuitem"]')].filter(e=>box(e)[2]>0).map(e=>desc(e));
    return {size:[innerWidth,innerHeight,devicePixelRatio], offline:!navigator.onLine,
      move:desc(move),rail,bands,menu,focus:desc(document.activeElement),events:events.splice(0)};
  }};
}
