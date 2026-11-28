#!/usr/bin/env node
// Fresh anonymous UI, disconnected before drawing our own scratch deck.
import assert from 'node:assert/strict';
import {mkdir, readFile, readdir} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome, waitFor} from '../r11-render-performance/cdp.mjs';
import {button, click, clickControl, evaluate, key, move, observe, snapshot} from '../r27-presentation/capture.mjs';
import {chrome, json, media, narrow, viewport, wide} from '../r32-presentation-camera/capture.mjs';
import {draft, palette} from '../r48-deck-fallback/matrix.mjs';
import {photograph} from '../r48-deck-fallback/optics.mjs';

const [dir, width] = process.argv.slice(2);
assert(dir && ['wide','narrow'].includes(width), 'Usage: pen-reference.mjs /tmp/new-dir wide|narrow');
const out = resolve(dir), view = width === 'wide' ? wide : narrow;
const spec = draft('east'), primary = process.platform === 'darwin' ? 4 : 2;
const phases = {};
await mkdir(out);
const b = await openChrome(chrome, out);
const point = (x,y) => click(b,x,y);
const press = (k,m) => key(b,k,m);
const ctrl = name => clickControl(b,name);
const named = id => 'R48 '+id;
const controls = async () => (await snapshot(b)).controls;
const find = async name => (await controls()).find(c => c.label === name || c.text === name);
const fields = () => evaluate(b,`[...document.querySelectorAll('input')]
  .filter(e=>e.getBoundingClientRect().width>12).map(e=>({value:e.value, label:e.getAttribute('aria-label'),
  rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect())}))`);
const centre = ([x,y,w,h]) => [x+w/2,y+h/2];
const row = async id => centre((await find(named(id))).rect);

async function field(i, v) {
  await point(...centre((await fields())[i].rect));
  await press('a',primary);
  await b.call('Input.insertText',{text:String(v)});
  await press('Enter');
  await waitFor(async () => (await fields())[i]?.value === String(v),'inspector value '+v,3000);
}

async function drag([x,y],[x1,y1],during) {
  await move(b,x,y);
  await button(b,x,y,true);
  for(let i=1;i<=12;i++) {
    await move(b,x+(x1-x)*i/12,y+(y1-y)*i/12,true);
    await sleep(18);
  }
  await during?.();
  await button(b,x1,y1,false);
  await sleep(300);
}

function observePublicUi() {
  const describe = e => e instanceof Element ? {
    tag:e.tagName, role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
    text:e.tagName==='BUTTON'?e.textContent.trim().slice(0,80):null,
    domId:e.id||null, nodeId:e.getAttribute('data-node-id'),
    rowId:e.getAttribute('data-item-id'), selected:e.getAttribute('aria-selected'),
    focusVisible:e.matches(':focus-visible'),
    rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect()),
  } : null;
  const events=[];
  for (const t of ['pointerdown','pointerup','click','keydown','focusin','wheel']) {
    addEventListener(t,e=>events.push({kind:t,trusted:e.isTrusted, key:e.key, x:e.clientX, y:e.clientY,
      dy:e.deltaY, target:describe(e.target), focus:describe(document.activeElement)}),true);
  }
  window.r66 = () => {
    const list=document.querySelector('[role=tree]'), scroll=list?.parentElement;
    return {focus:describe(document.activeElement), online:navigator.onLine, fullscreen:!!document.fullscreenElement,
      scroll:scroll&&[scroll.scrollTop,scroll.scrollHeight,scroll.clientHeight],
      rows:[...document.querySelectorAll('[role=treeitem]')].map(describe), events:events.splice(0)};
  };
}

async function record(name, {shot=false, stage=false}={}) {
  await sleep(250);
  const found=await evaluate(b,'r66()'), f=await fields(), ui=await controls();
  const inspector=f.find(x=>x.value.startsWith('R48 '));
  const zoom=ui.find(c=>c.label==='Zoom level')?.text ?? null;
  const selection=found.rows.filter(r=>r.selected==='true').map(r=>({name:r.label,domId:r.domId,nodeId:r.nodeId,rowId:r.rowId}));
  const mask=stage?null:{left:387,right:inspector?inspector.rect[0]-18:view[0],top:52,bottom:view[1],strict:true};
  const plates=await photograph(b,shot?join(out,name+'.png'):undefined,mask);
  return phases[name]={...found,selection,zoom,plates,inspector:inspector?{name:inspector.value,values:f.slice(1,6).map(i=>i.value)}:null,
    menu:ui.filter(c=>c.role==='menuitem').map(c=>({text:c.text,disabled:c.disabled})), stage};
}

const names = r => r.selection.map(s=>s.name);
const expect = async (name, ids, options) => {
  const data=await record(name,options);
  assert.deepEqual(names(data),ids.map(named),name);
  return data;
};
const wheel = dy => b.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:180,y:466,deltaX:0,deltaY:dy,modifiers:0});

try {
  await b.call('Page.enable'); await viewport(b,wide); await media(b,false);
  const nav=await b.call('Page.navigate',{url:'https://app.pen.dev/'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(b,`location.origin==='https://app.pen.dev' && !!document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label="Frame"]')`),'anonymous blank editor',30000);
  await observe(b);
  const initial=await snapshot(b);
  assert(/untitled\.pen/i.test(initial.text) && !initial.controls.some(c=>c.role==='treeitem'));
  await b.call('Network.enable');
  await b.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await evaluate(b,'navigator.onLine'),false);
  await evaluate(b,`(${observePublicUi})()`);
  await sleep(350);
  await ctrl('Move'); await ctrl('Frame');
  await drag([395,175],[915,475]);
  await waitFor(async()=> (await fields())[0]?.value==='Frame 1','first frame',4000);
  for(const [i,id] of spec.order.entries()) {
    if(i) { await press('d',primary); await sleep(325); }
    const [x,y,w,h]=spec.boards[id];
    for(const [j,v] of [[0,named(id)],[1,x],[2,y],[4,w],[5,h]]) await field(j,v);
    const fill=(await fields()).findIndex(f=>/^#?(FFFFFF|F27264|45BB89|70A9F8)$/i.test(f.value));
    assert(fill>5,'solid color field');
    await field(fill,palette[id].slice(1));
  }
  await viewport(b,view);
  if(!await find('Layers')) {await ctrl('Sidebar');await sleep(350);}
  await ctrl('Slides'); await waitFor(()=>find(named('A')),'Slides tree',5000);

  await press('Escape');
  const blank=await expect('none',[],{shot:true});
  const a=await row('A'), c=await row('C');
  await move(b,...a);
  await expect('hover-none',[]);
  await button(b,...a,true); await expect('down-from-none',[]); await button(b,...a,false);
  const first=await expect('click-a-from-none',['A'],{shot:true});
  assert.equal(first.inspector?.name,named('A'));
  await point(...a); await expect('click-a-again',['A']);
  await move(b,...c); await expect('hover-c',['A']);
  await button(b,...c,true); await expect('down-switch',['A']); await button(b,...c,false);
  const change=await expect('click-c-from-a',['C'],{shot:true});
  assert.equal(change.inspector?.name,named('C'));
  await ctrl('Layers'); await expect('layers-receipt',['C']); await ctrl('Slides');

  await point(...c);
  await press('Tab'); assert.equal((await expect('tab-present',['C'])).focus?.text,'Present');
  await press('Tab'); assert.equal((await expect('tab-pdf',['C'])).focus?.text,'Export PDF');
  await ctrl('Export PDF'); await expect('pdf-open',['C'],{shot:true});
  await press('Escape'); assert.equal((await expect('esc-pdf',['C'])).focus?.text,'Export PDF');
  const downloads=join(out,'downloads');
  await mkdir(downloads);
  await b.call('Page.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  await ctrl('Export PDF'); await ctrl('Export selected slides (1)');
  const leaf=await waitFor(async()=> (await readdir(downloads)).find(x=>x.endsWith('.pdf')),'real selected PDF',9000);
  const path=(typeof leaf==='string')?leaf:(await readdir(downloads)).find(x=>x.endsWith('.pdf'));
  const bytes=await readFile(join(downloads,path));
  const raw=bytes.toString('latin1');
  const pdf={file:path,pages:[...raw.matchAll(/\/Type\s*\/Page\b/g)].length,
    mediaBoxes:[...raw.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(m=>m[1].trim().split(/\s+/).map(Number))};
  assert.deepEqual(pdf.mediaBoxes,[[0,0,500,260]]);
  await expect('after-pdf',['C']);
  await ctrl('Present');
  const stage=await record('present-c',{shot:true,stage:true});
  assert(!stage.rows.length && stage.zoom===null && stage.plates.C?.area>10000,'visible C stage');
  await press('Escape'); await expect('return-c',['C'],{shot:true});

  await point(...c); await press('Escape'); await expect('esc-row',[]);
  await point(...c); await press('Tab'); await press('Tab',8);
  const focused=await record('keyboard-row-focus');
  if(focused.focus?.role==='treeitem') {
    await press('ArrowUp'); await record('keyboard-arrow-up');
    await press('Enter'); await record('keyboard-enter');
    await press(' '); await record('keyboard-space');
  }

  await point(...c);
  await drag(a,[c[0],c[1]+37],()=>record('during-reorder-attempt'));
  await record('reorder-attempt',{shot:true});

  // Positive scroll on an 11-board draft without modifying the three
  // original boards in the measurement above.
  await ctrl(named('A'));
  for(let i=0;i<8;i++) { await press('d',primary); await sleep(240); }
  await wheel(-2500); await sleep(250);
  await ctrl(named('A'));
  await wheel(-2500); await sleep(250);
  const before=await record('scroll-before');
  await wheel(620);
  const after=await record('scroll-after',{shot:true});
  assert.notEqual(before.scroll?.[0],after.scroll?.[0]);
  assert.deepEqual(names(after),names(before));
  assert.deepEqual(after.plates,before.plates);
  assert.equal(await evaluate(b,'navigator.onLine'),false);
  await json(out,'trace.json',{view,browser:b.meta,spec,pdf,phases,initialZoom:blank.zoom});
} catch(failure) {
  await json(out,'failure.json',{message:String(failure),phases,fields:await fields().catch(()=>null),snapshot:await snapshot(b).catch(()=>null)});
  throw failure;
} finally {
  await b.close();
}
