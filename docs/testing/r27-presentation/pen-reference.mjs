#!/usr/bin/env node
// Create the public reference only inside a fresh guest Chrome profile and
// turn off networking before drawing. Do not open any existing Pen file.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, clickControl, configure, evaluate, key, move, observe,
  openScreencast, shot, snapshot, viewport } from './capture.mjs';

const [dir] = process.argv.slice(2);
assert(dir, 'Usage: node pen-reference.mjs /new-output');
const out = resolve(dir);
await mkdir(out);
const origin = 'https://app.pen.dev';
const chrome = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const browser = await openChrome(chrome, out);
const save = (file, d) => writeFile(join(out,file), JSON.stringify(d,null,2)+'\n');
const control = name => clickControl(browser,name);
const press = (name, mod) => key(browser,name,mod);
const state = () => snapshot(browser);
const fields = () => evaluate(browser, `Array.from(document.querySelectorAll('input'))
  .filter(el=>el.getBoundingClientRect().width>10).map(el=>el.value).slice(-20)`);
const primary = process.platform === 'darwin' ? 4 : 2;
let cast;

async function drag(tool,x,y,w,h) {
  await control(tool);
  await move(browser,x,y);
  await button(browser,x,y,true);
  for (let k = 1; k <= 12; k++) await move(browser,x+w*k/12,y+h*k/12,true);
  await button(browser,x+w,y+h,false);
  await sleep(150);
}

async function one(name, action, ms = 600) {
  const result = await cast.watch(browser,join(out,name),action,ms);
  assert(result.events.some(e=>e.trusted));
  await shot(browser,join(out,`${name}.png`));
  return result;
}

try {
  await configure(browser);
  const nav = await browser.call('Page.navigate',{url:`${origin}/`});
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate(browser, `location.origin==='${origin}' &&
    document.querySelector('canvas') && /Sign In/.test(document.body.innerText) &&
    document.querySelector('[aria-label="Frame"]')!=null`), 'anonymous Pen editor did not become available', 24000);
  await observe(browser);
  const entry = await state();
  await save('entry.json',entry);
  assert.deepEqual(entry.viewport,viewport);
  assert.equal(entry.zoom,1);
  assert(entry.color && !entry.reduced && /untitled\.pen/i.test(entry.text));
  assert(!entry.controls.some(c=>c.role==='treeitem'), 'guest entry not blank');
  await shot(browser,join(out,'anonymous-entry.png'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal((await state()).online,false);
  await sleep(350);

  await drag('Frame',390,72,640,420);
  await drag('Rectangle',448,152,220,120);
  await drag('Frame',390,530,640,420);
  await drag('Rectangle',752,725,220,120);
  if (!(await state()).controls.some(c=>c.label==='Slides' && c.rect[0]>=0)) {
    await control('Sidebar');
    await sleep(450);
  }
  await control('Slides');
  await sleep(500);
  const authored = await state();
  assert.deepEqual(authored.controls.filter(c=>c.role==='treeitem').map(c=>c.label), ['Frame 1','Frame 2']);
  await save('authored.json',{state:authored, inspector:await fields(), chrome:browser.meta.version});
  await shot(browser,join(out,'two-slides-list.png'));
  cast = await openScreencast(out,origin);

  await control('Frame 1');
  await sleep(650);
  await one('enter',()=>control('Present'),760);
  await one('key-right',()=>press('ArrowRight'),480);
  await one('key-left',()=>press('ArrowLeft'),480);
  await one('mouse-previous',()=>control('Previous slide'),480);
  await one('mouse-next',()=>control('Next slide'),480);
  await one('mouse-next-edge',()=>control('Next slide'),480);
  await one('mouse-previous-edge',()=>control('Previous slide'),480);
  await one('actual-size',()=>control('Zoom to 100%'),650);
  await one('right-at-actual-size',()=>press('ArrowRight'),480);
  await one('left-at-actual-size',()=>press('ArrowLeft'),480);
  await one('fit-again',()=>control('Zoom to Fit'),650);
  await one('escape-return',()=>press('Escape'),740);
  const before = { state: await state(), inspector: await fields() };
  await press('ArrowRight');
  await sleep(200);
  const nudged = { state: await state(), inspector: await fields() };
  await press('z',primary);
  await sleep(220);
  const undone = { state: await state(), inspector: await fields() };
  await save('return-edit-undo.json',{before,nudged,undone});
  await shot(browser,join(out,'return-undo.png'));

  await one('shortcut-reenter',()=>press('Enter',primary),740);
  await one('space-advance',()=>press(' '),450);
  await one('enter-advance',()=>press('Enter'),450);
  await one('stop-presenting',()=>control('Stop Presenting'),680);
  await save('complete.json',{viewport, isolated:true, authoredOnline:authored.online, finalFocus:(await state()).focus});
} catch (error) {
  // Retain evidence of a public product gate without signing in or guessing
  // the inaccessible UI. The script still fails to distinguish a partial run.
  await save('blocked.json',{error:String(error), state:await state().catch(()=>null)});
  await shot(browser,join(out,'blocked.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
