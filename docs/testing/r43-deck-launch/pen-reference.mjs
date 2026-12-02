#!/usr/bin/env node
// Public comparison using only a new anonymous document, offline before edits.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, click, clickControl, evaluate, key, move, observe, openScreencast,
  shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';

const [folder, size, ...options] = process.argv.slice(2);
assert(folder && ['wide','narrow'].includes(size), 'Usage: pen-reference.mjs /new-output wide|narrow [--no-selection-controls]');
const out = resolve(folder);
const view = size==='wide' ? wide : narrow;
const origin = 'https://app.pen.dev';
const primary = process.platform==='darwin' ? 4 : 2;
await mkdir(out);
const browser = await openChrome(chrome,out);
const state = () => snapshot(browser);
const control = name => clickControl(browser,name);
const press = (name,mods) => key(browser,name,mods);
const point = (x,y) => click(browser,x,y);
const match = (s,name) => s.controls.some(c=>c.label===name || c.text===name);
let cast;

async function draw(tool, x, y, w, h) {
  // A drawing tool can stay active after pointer-up. Always enter it from
  // Move instead of toggling its already active toolbar button.
  await control('Move');
  await sleep(85);
  await control(tool);
  await sleep(85);
  await move(browser,x,y);
  await button(browser,x,y,true);
  await sleep(30);
  for (let i=1;i<=12;i++) {
    await move(browser,x+w*i/12,y+h*i/12,true);
    await sleep(16);
  }
  await sleep(42);
  await button(browser,x+w,y+h,false);
  await sleep(220);
}

async function pan(dx,dy) {
  // Normal synthetic trackpad wheel input, not a camera property assignment.
  for (let i=0;i<8;i++) {
    await browser.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:510,y:455,
      deltaX:dx/8,deltaY:dy/8,modifiers:0});
    await sleep(18);
  }
  await sleep(500);
}

const panel = () => evaluate(browser,`Array.from(document.querySelectorAll('input'))
  .filter(e=>e.getBoundingClientRect().width>12).map(e=>({value:e.value,label:e.getAttribute('aria-label'),
  title:e.title,placeholder:e.placeholder, rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect())})).slice(-32)`);

async function field(index, value) {
  const [x,y,w,h] = (await panel())[index].rect;
  await point(x+w/2,y+h/2);
  await press('a',primary);
  await browser.call('Input.insertText',{text:String(value)});
  await press('Enter');
  await sleep(170);
  assert.equal((await panel())[index]?.value,String(value));
}

async function editor(name) {
  await shot(browser,join(out,`${name}.png`));
  const s = await state();
  await json(out,`${name}.json`,{...s,fields:await panel(),wheels:await evaluate(browser,'r43Wheel')});
  return s;
}

async function tab(name) {
  await control(name);
  await sleep(280);
}

async function layer(board, route) {
  await tab('Layers');
  if (board) await control(`Frame ${board==='A' ? 1 : 2}`);
  else await point(526,view[1]-85); // Blank corridor below the parked board.
  await sleep(380);
  if (route==='rail') await tab('Slides');
  const selected = (await state()).controls.filter(c=>c.role==='treeitem' && c.selected==='true').map(c=>c.label);
  assert.deepEqual(selected,board ? [`Frame ${board==='A' ? 1 : 2}`] : []);
}

async function park(board, tag) {
  await tab('Slides');
  await control(`Frame ${board==='A' ? 1 : 2}`);
  await sleep(590);
  await editor(`${tag}-framed`);
  await control('Zoom level');
  await sleep(180);
  const actual=(await state()).controls.find(c=>c.role==='menuitem' && c.text.startsWith('Zoom to 100%'));
  assert(actual,'Zoom to 100%');
  await point(actual.rect[0]+actual.rect[2]/2,actual.rect[1]+actual.rect[3]/2);
  await sleep(525);
  await pan(0,board==='A' ? 75 : -75);
  await editor(`${tag}-parked`);
}

async function exercise(name, route, {flip=false, edit=false}={}) {
  await editor(`${name}-before`);
  const launch = {rail:()=>control('Present'), top:()=>control('Start presentation'), key:()=>press('Enter',primary)}[route];
  assert(match(await record(`${name}-launch`,launch),'Stop Presenting'),name);
  if (flip) await record(`${name}-flip`,()=>press('ArrowRight'));
  const back = await record(`${name}-return`,()=>press('Escape'));
  assert(!match(back,'Stop Presenting') && back.focus?.tag==='BODY',name);
  if (edit) {
    const before = await panel();
    await record(`${name}-nudge`,()=>press('ArrowRight'),320);
    const nudged = await panel();
    await record(`${name}-undo`,()=>press('z',primary),340);
    const undone = await panel();
    assert.notDeepEqual(nudged,before,name);
    assert.deepEqual(undone,before,name);
    await json(out,`${name}-edit.json`,{before,nudged,undone});
  }
}

async function record(name, action, duration=720) {
  const trace = await cast.watch(browser,join(out,name),action,duration);
  assert(trace.events.some(e=>e.trusted),name);
  return editor(name);
}

try {
  await browser.call('Page.enable');
  await viewport(browser,wide);
  await media(browser,false);
  const nav = await browser.call('Page.navigate',{url:`${origin}/`});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,`location.origin==='${origin}' && document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label="Frame"]')`),
    'fresh anonymous editor not available',24000);
  await observe(browser);
  const start = await state();
  assert(start.color && !start.reduced && start.zoom===1 && /untitled\.pen/i.test(start.text));
  assert(!start.controls.some(c=>c.role==='treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert(!(await state()).online);
  await evaluate(browser,`window.r43Wheel = []; addEventListener('wheel', e => r43Wheel.push({
    timestamp:e.timeStamp,dx:e.deltaX,dy:e.deltaY,trusted:e.isTrusted,x:e.clientX,y:e.clientY}),
    {capture:true,passive:true});`);
  await sleep(360);
  await draw('Frame',390,180,640,420);
  await waitFor(async()=>(await panel())[0]?.value==='Frame 1','Frame 1 did not author',3500);
  const x1 = Number((await panel())[1].value);
  const y1 = Number((await panel())[2].value);
  await editor('authored-a');
  await press('d',primary);
  await sleep(320);
  await editor('duplicated');
  if ((await panel())[0]?.value!=='Frame 2') await field(0,'Frame 2');
  await field(1,x1);
  await field(2,y1+960);
  await field(4,600);
  await field(5,300);
  await editor('authored-b');
  await pan(0,1440);
  await editor('panned-to-make-b');
  if (!match(await state(),'Layers')) {
    await control('Sidebar');
    await sleep(450);
  }
  await control('Layers');
  await sleep(380);
  await viewport(browser,view);
  await waitFor(()=>evaluate(browser,`!document.body.innerText.includes('Failed to load font')`),'font toast remained',6000).catch(()=>{});
  await sleep(520);
  await json(out,'environment.json',{browser:browser.meta,start,view});
  await editor('layers');
  assert.deepEqual((await state()).controls.filter(c=>c.role==='treeitem').map(c=>c.label).sort(),['Frame 1','Frame 2']);
  cast = await openScreencast(out,origin);
  if (options.includes('--no-selection-controls')) {
    for (const [visible,previous,route] of [['A','B','rail'],['B','A','top']]) {
      const tag=`${route}-none-sees-${visible.toLowerCase()}-last-${previous.toLowerCase()}`;
      await park(visible,tag);
      await layer(previous,route);
      await editor(`${tag}-prior-selection`);
      await layer(null,route);
      await exercise(tag,route);
    }
    await json(out,'complete.json',{view,offline:!(await state()).online});
  } else {
    await park('B','camera-b');
    for (const route of ['rail','top','key']) {
      await layer('A',route);
      await exercise(`${route}-a-sees-b`,route,{edit:route==='rail'});
    }
    await park('A','camera-a');
    for (const route of ['rail','top','key']) {
      await layer('B',route);
      await exercise(`${route}-b-sees-a`,route,{edit:route==='key'});
    }
    for (const route of ['rail','top']) {
      await park('B',`${route}-no-selection-camera`);
      await layer(null,route);
      await exercise(`${route}-none-sees-b`,route);
    }
    await park('B','camera-b-before-blank');
    await layer(null,'rail');
    await pan(0,3300);
    await exercise('rail-neither','rail');
    await park('B','camera-b-before-blank-top');
    await layer(null,'top');
    await pan(0,3300);
    await exercise('top-neither','top');

    // Start from an actual Slides row fit, then change the lens by its
    // visible toolbar. Select B independently in Layers for the launch.
    await tab('Slides');
    await control('Frame 1');
    await sleep(600);
    await record('zoom-control',()=>control('Zoom In'));
    await layer('B','rail');
    await exercise('rail-b-zoom-flip','rail',{flip:true,edit:true});
    await layer('A','top');
    await exercise('top-a-flip','top',{flip:true,edit:true});
    await json(out,'complete.json',{view,offline:!(await state()).online});
  }
} catch (error) {
  await json(out,'blocked.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'blocked.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
