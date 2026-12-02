#!/usr/bin/env node
// Capture the public camera using only a blank, disposable Deck in Chrome.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, clickControl, evaluate, key, move, observe, openScreencast,
  shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';

const [dest, size] = process.argv.slice(2);
assert(dest && ['wide','narrow'].includes(size), 'Usage: node pen-reference.mjs /new-output wide|narrow');
const view = size==='wide' ? wide : narrow;
const other = size==='wide' ? narrow : wide;
const out = resolve(dest);
await mkdir(out);
const browser = await openChrome(chrome,out);
const state = () => snapshot(browser);
const control = name => clickControl(browser,name);
const press = (name,mod) => key(browser,name,mod);
const match = (s,label) => s.controls.some(c=>c.label===label || c.text===label);
const primary = process.platform==='darwin' ? 4 : 2;
const origin = 'https://app.pen.dev';
let capture;

async function drag(tool,x,y,w,h) {
  await control(tool);
  await move(browser,x,y);
  await button(browser,x,y,true);
  for (let i=1;i<=12;i++) await move(browser,x+w*i/12,y+h*i/12,true);
  await button(browser,x+w,y+h,false);
  await sleep(150);
}
async function panel() {
  return evaluate(browser,`Array.from(document.querySelectorAll('input'))
    .filter(e=>e.getBoundingClientRect().width>12).map(e=>({value:e.value,label:e.getAttribute('aria-label'),
    title:e.title,placeholder:e.placeholder})).slice(-32)`);
}
async function record(name,action,duration=800) {
  const result = await capture.watch(browser,join(out,name),action,duration);
  assert(result.events.some(e=>e.trusted),name);
  await shot(browser,join(out,`${name}.png`));
  const after = await state();
  await json(out,`${name}.json`,{view:after.viewport,focused:after.focus,playing:match(after,'Stop Presenting'),
    fields:await panel(),slideSelection:after.controls.filter(c=>c.role==='treeitem').map(c=>[c.label,c.selected])});
  return after;
}

try {
  await browser.call('Page.enable');
  await viewport(browser,wide);
  await media(browser,false);
  const navigation = await browser.call('Page.navigate',{url:`${origin}/`});
  assert(!navigation.errorText,navigation.errorText);
  await waitFor(()=>evaluate(browser,`location.origin==='${origin}' && document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label="Frame"]')`),
    'fresh anonymous editor not available',24000);
  await observe(browser);
  const start = await state();
  assert.deepEqual(start.viewport,wide);
  assert(start.color && !start.reduced && start.zoom===1 && /untitled\.pen/i.test(start.text));
  assert(!start.controls.some(c=>c.role==='treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal((await state()).online,false);
  await sleep(380);
  await drag('Frame',390,72,640,420);
  await drag('Rectangle',448,152,220,120);
  await drag('Frame',390,530,640,420);
  await drag('Rectangle',752,725,220,120);
  if (!(await state()).controls.some(c=>c.label==='Slides' && c.rect[0]>=0)) {
    await control('Sidebar');
    await sleep(440);
  }
  await control('Slides');
  await sleep(450);
  assert.deepEqual((await state()).controls.filter(c=>c.role==='treeitem').map(c=>c.label),['Frame 1','Frame 2']);
  await control('Frame 2');
  await viewport(browser,view);
  await waitFor(()=>evaluate(browser,`!document.body.innerText.includes('Failed to load font')`), 'offline font toast remained',10000).catch(()=>{});
  await sleep(560);
  await json(out,'environment.json',{browser:browser.meta,entry:start,authored:await state(),fields:await panel()});
  await shot(browser,join(out,'editor-original.png'));
  capture = await openScreencast(out,origin);

  for (let n=1;n<=3;n++) {
    assert(match(await record(`entry-${n}`,()=>control('Present')),'Stop Presenting'));
    assert(!match(await record(`escape-${n}`,()=>press('Escape')),'Stop Presenting'));
  }
  assert(match(await record('enter-other',()=>control('Present')),'Stop Presenting'));
  await record('flip-other',()=>press('ArrowLeft'),360);
  assert(!match(await record('return-other',()=>press('Escape')),'Stop Presenting'));
  const editBefore = await panel();
  await record('edit-destination',()=>press('ArrowRight'),320);
  const changed = await panel();
  await record('undo-destination',()=>press('z',primary),360);
  assert.notDeepEqual(editBefore,changed);
  assert.deepEqual(await panel(),editBefore);
  await json(out,'editable.json',{before:editBefore,nudged:changed,undone:await panel()});

  for (const delay of [65,155]) {
    const after = await record(`interrupt-${delay}`,async()=>{
      await control('Present');
      await sleep(delay);
      await press('Escape');
    },870);
    if (match(after,'Stop Presenting')) await record(`cleanup-${delay}`,()=>press('Escape'));
  }
  assert(match(await record('resize-entry',async()=>{
    await control('Present');
    await sleep(106);
    await viewport(browser,other);
  }),'Stop Presenting'));
  assert(!match(await record('resize-exit',async()=>{
    await press('Escape');
    await sleep(104);
    await viewport(browser,view);
  }),'Stop Presenting'));
  await json(out,'complete.json',{size,view,offline:!(await state()).online,final:(await state()).focus});
} catch (error) {
  await json(out,'blocked.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'blocked.png')).catch(()=>{});
  throw error;
} finally {
  capture?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
