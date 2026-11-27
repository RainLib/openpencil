#!/usr/bin/env node
// Drive the actual release CanvasKit editor in a fresh Chrome profile. The
// daemon document endpoint is read-only here. Never pass an authored file.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, realpath, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, click, clickControl, evaluate, key, move, observe,
  openScreencast, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from './capture.mjs';

const [url, scratch, dest, size, preference] = process.argv.slice(2);
assert(url && scratch && dest && ['wide','narrow'].includes(size) && ['motion','reduce'].includes(preference),
  'Usage: node replay.mjs http://127.0.0.1:PORT /scratch/deck.op /new-output wide|narrow motion|reduce');
const origin = new URL(url);
assert(origin.protocol==='http:' && origin.hostname==='127.0.0.1' && origin.pathname==='/');
const out = resolve(dest);
const reduced = preference==='reduce';
const startView = size==='wide' ? wide : narrow;
const resizeView = size==='wide' ? narrow : wide;
const repo = await realpath(fileURLToPath(new URL('../../../',import.meta.url)));
const fixture = join(repo,'docs/testing/r27-presentation/two-slides.op');
const deck = await realpath(scratch);
assert(!deck.startsWith(repo+'/'), 'must use a disposable copy outside the checkout');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const original = hash(await readFile(deck));
const mtime = (await stat(deck)).mtimeMs;
assert.equal(original,hash(await readFile(fixture)));
const request = async path => {
  const reply = await fetch(new URL(path,origin));
  assert(reply.ok,path);
  return reply.json();
};
const document = () => request('/api/mcp/document');
const x = doc => doc.document.pages[0].children[0].children[0].x;
assert((await request('/api/mcp/server')).fileBound);
const initial = await document();
assert(initial.scenario==='slides' && x(initial)===58);
await mkdir(out);
const browser = await openChrome(chrome,out);
const press = (name,mod) => key(browser,name,mod);
const control = name => clickControl(browser,name);
const state = () => snapshot(browser);
const has = (view,label) => view.controls.some(c=>c.label===label && !c.disabled);
const primary = process.platform==='darwin' ? 4 : 2;
const bridge = (method, ...args) => evaluate(browser,`r15.${method}(${args.map(v=>JSON.stringify(v)).join(',')})`);
let cast;

async function shotHere(name) { await shot(browser,join(out,`${name}.png`)); }
async function tracked(name, doAction, watchMs = 680) {
  await bridge('start',name,false);
  const observed = await cast.watch(browser, join(out,name), doAction, watchMs);
  assert(observed.events.some(e=>e.trusted),`${name}: no trusted input`);
  const render = await bridge('stop');
  await json(out,`${name}.bridge.json`,render);
  const inRaf = render.submits.filter(f=>f.raf);
  // Report startup separately from the camera. A reused file-bound daemon
  // also reproduced a non-rAF submit on first Enter at the unchanged base.
  if (name !== 'enter') assert.equal(inRaf.length,render.submits.length,`${name}: outside-rAF bridge submit`);
  assert.equal(new Set(inRaf.map(f=>f.raf.time)).size,inRaf.length,`${name}: duplicate submit in an rAF`);
  await sleep(150);
  await shotHere(name);
  console.log(name, render.submits.length, 'bridge /', render.raf.length, 'observer rAF /', observed.frames, 'cast');
  return state();
}

async function quiet(name) {
  await sleep(180);
  await bridge('start',name,false);
  await sleep(380);
  const trace = await bridge('stop');
  assert.equal(trace.submits.length,0,`${name}: unsolicited CanvasKit submissions`);
  await json(out,`${name}.bridge.json`,trace);
}

async function focusZoom() {
  for (let i=0;i<8;i++) {
    if (['Actual size','Fit slide'].includes((await state()).focus?.label)) return;
    await press('Tab');
    await sleep(32);
  }
  assert.fail('the zoom control was not reachable by Tab');
}

try {
  await browser.call('Page.enable');
  await viewport(browser,startView);
  await media(browser,reduced);
  const nav=await browser.call('Page.navigate',{url:origin.origin+'/pkg/r27.html?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,'window.r11?.ready||window.r11?.error'),'CanvasKit mount',28000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await evaluate(browser,`window.r32MediaEvents = []; window.r32MediaQuery = matchMedia('(prefers-reduced-motion: reduce)');
    r32MediaQuery.addEventListener('change', e => r32MediaEvents.push({ at: performance.now(), reduced: e.matches, trusted: e.isTrusted }));`);
  await waitFor(async()=>has(await state(),'Rectangle A'),'file-bound deck did not mount',18000);
  const context = await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,startView);
  assert.deepEqual(context.backing,startView.slice(0,2).map(v=>v*2));
  assert(context.canvasKitGpu && context.glVersion);
  assert.equal((await state()).reduced,reduced);
  await json(out,'environment.json',{context,browser:browser.meta,build:await request('/pkg/r27-build.json'),
    probe:await request('/pkg/r32-probe-manifest.json')});
  await control('Rectangle A');
  await control('Slides');
  const before = await document();
  await sleep(420);
  assert.deepEqual(await document(),before,'fixture mount not settled');
  await shotHere('editor-before');
  cast = await openScreencast(out,origin.origin);
  assert(has(await tracked('enter',()=>press('Enter',primary)),'Actual size'));
  await quiet('play-idle-start');
  for (let i=1;i<=3;i++) {
    assert(has(await tracked(`actual-${i}`,()=>control('Actual size')),'Fit slide'));
    assert(has(await tracked(`fit-${i}`,()=>control('Fit slide')),'Actual size'));
  }
  if (!reduced) {
    await tracked('keyboard-one',()=>press('1'));
    await tracked('keyboard-zero',()=>press('0'));
    await focusZoom();
    assert(has(await tracked('keyboard-focus',()=>press('Enter')),'Fit slide'));
    await tracked('rapid-toggle',async()=>{
      await control('Fit slide');
      await sleep(116);
      await control('Actual size');
    });
    await tracked('left-wrap',()=>press('ArrowLeft'));
    await tracked('right-wrap',()=>press('ArrowRight'));
    await tracked('end',()=>press('End'));
    await tracked('stage-tap-at-end',()=>click(browser,startView[0]*.5,startView[1]*.5));
    await tracked('swipe-back',async()=>{
      const [w,h] = startView;
      await move(browser,w*.42,h*.55);
      await button(browser,w*.42,h*.55,true);
      await move(browser,w*.60,h*.55,true);
      await button(browser,w*.60,h*.55,false);
    });
    await tracked('end-again',()=>press('End'));
    await tracked('home',()=>press('Home'));
    await tracked('page-midzoom',async()=>{
      await press('0');
      await sleep(116);
      await press('ArrowLeft');
    });
    await tracked('resize-midzoom',async()=>{
      await press('1');
      await sleep(116);
      await viewport(browser,resizeView);
    });
    assert.deepEqual((await state()).viewport, resizeView);
    await viewport(browser,startView);
    await sleep(280);
    await shotHere('viewport-restored');
    await tracked('live-reduce',async()=>{
      await press('0');
      await sleep(115);
      await media(browser,true);
      await sleep(78);
      await media(browser,false);
    });
    const mediaEvents = await evaluate(browser,'r32MediaEvents');
    assert.deepEqual(mediaEvents.map(e=>e.reduced),[true,false]);
    await json(out,'live-media.json',mediaEvents);
    await quiet('play-idle-before-cancel');
    await focusZoom();
  }
  const returned = await tracked('cancel-escape',async()=>{
    await press('1');
    await sleep(96);
    await press('Escape');
  });
  assert(has(returned,'Slides') && !has(returned,'Exit presentation'));
  if (!reduced) assert.equal(returned.focus?.label,'Canvas');
  const after = await document();
  assert.deepEqual(after,before,'running or cancelling camera changed document');
  assert.equal(hash(await readFile(deck)),original,'Play wrote the scratch file');
  assert.equal((await stat(deck)).mtimeMs,mtime,'Play touched the scratch file');
  await quiet('closed-idle');
  await tracked('editor-nudge',()=>press('ArrowRight'),320);
  const nudged = await waitFor(async()=>{const d=await document();return x(d)===59&&d;},'ArrowRight lost after Esc');
  await tracked('editor-undo',()=>press('z',primary),320);
  const undone = await waitFor(async()=>{const d=await document();return x(d)===58&&d;},'one Undo did not restore selection');
  assert.deepEqual(undone.document.pages,before.document.pages);
  await tracked('reenter',()=>press('Enter',primary));
  await tracked('exit-again',()=>press('Escape'),340);
  assert.equal(hash(await readFile(deck)),original);
  assert.equal(hash(await readFile(fixture)),original);
  await json(out,'file-and-focus.json',{initialVersion:initial.version,versions:[before.version,after.version,nudged.version,undone.version],
    positions:[x(before),x(nudged),x(undone)],path:deck,sha256:original,mtime,returnedFocus:returned.focus,activePage:after.activePageIndex,viewport:startView});
} catch (error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await shotHere('failed').catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
