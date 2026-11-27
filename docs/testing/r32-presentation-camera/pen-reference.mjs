#!/usr/bin/env node
// Only a new anonymous scratch draft. Disable networking before the first edit.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, clickControl, evaluate, key, move, observe,
  openScreencast, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, recorder, viewport, wide } from './capture.mjs';

const [dir, size, preference] = process.argv.slice(2);
assert(dir && ['wide','narrow'].includes(size) && ['motion','reduce'].includes(preference),
  'Usage: node pen-reference.mjs /new-output wide|narrow motion|reduce');
const reduced = preference === 'reduce';
const target = size === 'wide' ? wide : narrow;
const out = resolve(dir);
await mkdir(out);
const origin = 'https://app.pen.dev';
const browser = await openChrome(chrome, out);
const state = () => snapshot(browser);
const control = name => clickControl(browser, name);
let cast;

async function drag(tool, x, y, w, h) {
  await control(tool);
  await move(browser, x, y);
  await button(browser, x, y, true);
  for (let i=1; i<=12; i++) await move(browser, x+w*i/12, y+h*i/12, true);
  await button(browser, x+w, y+h, false);
  await sleep(150);
}

try {
  await browser.call('Page.enable');
  await viewport(browser, wide);
  await media(browser, reduced);
  const nav = await browser.call('Page.navigate', { url: `${origin}/` });
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate(browser, `location.origin==='${origin}' &&
    document.querySelector('canvas') && /Sign In/.test(document.body.innerText) &&
    document.querySelector('[aria-label="Frame"]')!=null`), 'anonymous Pen editor did not become available', 24000);
  await observe(browser);
  const entry = await state();
  assert.deepEqual(entry.viewport, wide);
  assert(entry.color && entry.reduced === reduced && entry.zoom === 1);
  assert(/untitled\.pen/i.test(entry.text) && !entry.controls.some(c=>c.role==='treeitem'));
  await json(out,'entry.json',entry);
  await shot(browser,join(out,'anonymous-entry.png'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions', {offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal((await state()).online,false);
  await sleep(350);

  // Identical editable geometry as R27, even for the narrow replay.
  await drag('Frame',390,72,640,420);
  await drag('Rectangle',448,152,220,120);
  await drag('Frame',390,530,640,420);
  await drag('Rectangle',752,725,220,120);
  if (!(await state()).controls.some(c=>c.label==='Slides' && c.rect[0]>=0)) {
    await control('Sidebar');
    await sleep(450);
  }
  await control('Slides');
  await sleep(450);
  assert.deepEqual((await state()).controls.filter(c=>c.role==='treeitem').map(c=>c.label), ['Frame 1','Frame 2']);
  await control('Frame 1');
  if (size==='narrow') await viewport(browser,target);
  await sleep(650);
  const authored = await state();
  assert.deepEqual(authored.viewport,target);
  assert.equal(authored.online,false);
  await json(out,'environment.json',{browser:browser.meta,authored});
  cast = await openScreencast(out,origin);
  const {run,stationary} = recorder(browser,cast,out);
  await stationary('editor-before');
  await run('enter',()=>control('Present'));
  for (let i=1; i<=(reduced ? 3 : 5); i++) {
    await run(`actual-${i}`,()=>control('Zoom to 100%'));
    await run(`fit-${i}`,()=>control('Zoom to Fit'));
  }
  await run('page-right',()=>key(browser,'ArrowRight'));
  await run('page-left',()=>key(browser,'ArrowLeft'));
  await run('escape',()=>key(browser,'Escape'));
  await json(out,'complete.json',{target,reduced,final:await state()});
} catch (error) {
  await json(out,'blocked.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'blocked.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
