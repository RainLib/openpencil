#!/usr/bin/env node
// A fresh anonymous editor, made offline before authoring any shape.
import assert from 'node:assert/strict';
import { mkdir, readdir, readFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { button, click, clickControl, evaluate, key, move, observe, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';
import { draft, palette } from '../r48-deck-fallback/matrix.mjs';

const [dir, width] = process.argv.slice(2);
assert(dir && ['wide', 'narrow'].includes(width), 'Usage: pen-reference.mjs /tmp/new-dir wide|narrow');
const out = resolve(dir);
const view = width === 'wide' ? wide : narrow;
await mkdir(out);
const b = await openChrome(chrome, out);
const point = (x,y) => click(b,x,y);
const press = (k,m) => key(b,k,m);
const primary = process.platform === 'darwin' ? 4 : 2;
const ctrl = name => clickControl(b,name);
const spec = draft('east');
const named = id => 'R48 ' + id;
const events = [];
const check = async () => (await snapshot(b)).controls;
const find = async name => (await check()).find(c => c.label === name || c.text === name);
const keys = async (sequence, label) => {
  for (const k of sequence) {
    await press(k);
    await sleep(125);
    events.push([label, k, await evaluate(b,'r60.focus()')]);
  }
};
const fields = () => evaluate(b,`[...document.querySelectorAll('input')].filter(e=>e.getBoundingClientRect().width>12)
  .map(e=>({value:e.value, rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect())}))`);
async function field(i, v) {
  const [x,y,w,h] = (await fields())[i].rect;
  await point(x+w/2,y+h/2);
  await press('a',primary);
  await b.call('Input.insertText',{text:String(v)});
  await press('Enter');
  await waitFor(async () => (await fields())[i]?.value === String(v),'inspector value '+v,3000);
}
async function drag(x,y,x1,y1, during) {
  await move(b,x,y);
  await button(b,x,y,true);
  for (let i=1;i<=12;i++) {
    await move(b,x+(x1-x)*i/12,y+(y1-y)*i/12,true);
    await sleep(18);
  }
  if (during) await during();
  await button(b,x1,y1,false);
  await sleep(290);
}
async function record(name) {
  await sleep(195);
  await shot(b,join(out,name+'.png'));
  const measurement = await evaluate(b,'r60.measure()');
  await json(out,name+'.json',measurement);
  return measurement;
}
function instrumentation() {
  const desc = e => {
    if (!(e instanceof Element)) return null;
    const r = e.getBoundingClientRect(), st = getComputedStyle(e);
    return {tag:e.tagName, role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
      name:e.tagName==='BUTTON' ? e.textContent.trim().slice(0,45) : null,
      text:e.children.length ? '' : e.textContent.trim().slice(0,45), rect:[r.x,r.y,r.width,r.height],
      cursor:st.cursor, fill:st.backgroundColor, border:st.border, radius:st.borderRadius, outline:st.outline,
      opacity:st.opacity, overflow:st.overflowY, tab:e.getAttribute('tabindex'), hover:e.matches(':hover'),
      focusVisible:e.matches(':focus-visible'), selected:e.getAttribute('aria-selected'), state:e.getAttribute('data-state'),
      scroll:[e.scrollTop,e.scrollHeight,e.clientHeight]};
  };
  const parents = e => {
    const p = []; for (let i=0;e&&i<6;i++,e=e.parentElement) p.push(desc(e)); return p;
  };
  const trusted = [];
  for (const t of ['keydown','click','mousedown','mouseup','focusin','wheel']) {
    window.addEventListener(t,e=>trusted.push([t,e.isTrusted,e.key,e.clientX,e.clientY,e.deltaY,
      e.target.getAttribute?.('aria-label'),e.target.getAttribute?.('role')]),true);
  }
  window.r60 = {
    focus:()=>desc(document.activeElement),
    measure(){
      const root = [...document.querySelectorAll('[aria-label^="R48 "],[aria-label="Slides"],[aria-label="Present"],[aria-label*="Export"],h1,h2,h3,[role=menuitem],[role=menu],[role=splitter]')];
      for (const e of document.querySelectorAll('button,span,div')) if ((e.tagName==='BUTTON'||!e.children.length) &&
        /^(Slides|Present|Export PDF|Export all.*|Export selected.*)$/.test(e.textContent.trim())) root.push(e);
      const controls = root.filter(e => {
        const r=e.getBoundingClientRect(); return r.width>0 && r.height>0 && r.x<430 && r.y<innerHeight;
      }).map(e => ({path:parents(e), children:[...e.children].slice(0,6).map(c=>({self:desc(c), children:[...c.children].slice(0,4).map(desc)}))}));
      return {viewport:[innerWidth,innerHeight,devicePixelRatio], online:navigator.onLine, focus:desc(document.activeElement),
        controls, edge:[382,384,386,388,390].flatMap(x=>[115,330,735].map(y=>({x,y,stack:document.elementsFromPoint(x,y).slice(0,4).map(desc)}))),
        trusted:trusted.splice(0)};
    }
  };
}

try {
  await b.call('Page.enable');
  await viewport(b,wide);
  await media(b,false);
  const nav = await b.call('Page.navigate',{url:'https://app.pen.dev/'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(b,`location.origin==='https://app.pen.dev' && !!document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label="Frame"]')`),'anonymous blank editor',30000);
  await observe(b);
  const initial = await snapshot(b);
  assert(/untitled\.pen/i.test(initial.text) && !initial.controls.some(c => c.role === 'treeitem'));
  await b.call('Network.enable');
  await b.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await evaluate(b,'navigator.onLine'),false);
  await evaluate(b,`(${instrumentation})()`);
  await sleep(350);
  await ctrl('Move');
  await ctrl('Frame');
  await drag(395,175,915,475);
  await waitFor(async () => (await fields())[0]?.value==='Frame 1','first frame',4000);
  for (const [i,id] of spec.order.entries()) {
    if(i) { await press('d',primary); await sleep(325); }
    const [x,y,w,h]=spec.boards[id];
    for(const [j,v] of [[0,named(id)],[1,x],[2,y],[4,w],[5,h]]) await field(j,v);
    const f=(await fields()).findIndex(f=>/^#?(FFFFFF|F27264|45BB89|70A9F8)$/i.test(f.value));
    assert(f>5,'solid hex field');
    await field(f,palette[id].slice(1));
  }
  await viewport(b,view);
  if (!await find('Layers')) { await ctrl('Sidebar'); await sleep(350); }
  await ctrl('Slides');
  await waitFor(async()=>!!await find(named('A')),'Slides tree',5000);
  await ctrl(named('B'));
  await move(b,496,141);
  await record('default');
  const a = await find(named('A')), c = await find(named('C'));
  const centre = row => [row.rect[0]+row.rect[2]/2,row.rect[1]+row.rect[3]/2];
  const focusStart = await find('Present');
  assert(focusStart);
  const edge = a.rect[0] + a.rect[2] + 12;
  for (const [idx,to] of [edge-64,edge+74].entries()) {
    await drag(edge-2,394,to,394);
    await record('width-attempt-'+idx);
  }
  await move(b,...centre(a));
  await record('hover');
  await ctrl(named('B'));
  await keys(['Tab'],'after selected row');
  await record('keyboard-present');
  await keys(['Tab'],'after selected row');
  await record('keyboard-export');
  await keys(['Tab','Tab'],'after selected row');
  const pdf=(await check()).find(e=>e.text==='Export PDF'||e.label==='Export PDF');
  assert(pdf,'visible Export PDF');
  await point(pdf.rect[0]+pdf.rect[2]-14,pdf.rect[1]+pdf.rect[3]/2);
  await record('pdf-menu');
  await keys(['Tab','Escape'],'PDF');
  await record('pdf-escape');
  const pdfResults=[];
  for(const name of ['Export all slides','Export selected slides (1)']) {
    const downloads=join(out,'pdf-'+pdfResults.length);
    await mkdir(downloads);
    await b.call('Page.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await ctrl(named('B'));
    await point(pdf.rect[0]+pdf.rect[2]-14,pdf.rect[1]+pdf.rect[3]/2);
    await sleep(270);
    if(await find(name)) await ctrl(name);
    await sleep(760);
    const files=(await readdir(downloads)).filter(f=>f.endsWith('.pdf'));
    const receipts=await Promise.all(files.map(async file=>{
      const bytes=await readFile(join(downloads,file));
      return {file,bytes:bytes.length,pageObjects:[...bytes.toString('latin1').matchAll(/\/Type\s*\/Page\b/g)].length};
    }));
    pdfResults.push({name,receipts,visibleMenu:(await check()).filter(e=>e.role==='menuitem').map(e=>e.text)});
    await keys(['Escape'],'after '+name);
  }
  await ctrl('Present');
  await record('present');
  await keys(['Escape'],'Present');
  await record('return');
  await drag(...centre(a),centre(c)[0],centre(c)[1]+37,()=>record('reorder-drag'));
  await record('reorder');
  await drag(a.rect[0]+19,a.rect[1]+19,centre(c)[0],centre(c)[1]+43,()=>record('reorder-number-drag'));
  await record('reorder-number');
  // Duplicate the actually selected board with the normal keyboard
  // shortcut; decide from rendered tree count whether the pose scrolled.
  await ctrl(named('A'));
  const counts = [];
  for(let i=0;i<8;i++) {
    await press('d',primary);
    await sleep(260);
    counts.push((await check()).filter(c=>c.role==='treeitem'&&c.rect[0]<380).length);
  }
  await b.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:180,y:468,deltaX:0,deltaY:-2500,modifiers:0});
  await record('before-wheel');
  await b.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:180,y:468,deltaX:0,deltaY:620,modifiers:0});
  await record('after-wheel');
  await json(out,'complete.json',{view,counts,events,pdfResults,offline:await evaluate(b,'!navigator.onLine'),browser:b.meta});
} catch (failure) {
  await json(out,'failed.json',{error:String(failure), state:await snapshot(b).catch(()=>null), fields:await fields().catch(()=>null)});
  throw failure;
} finally {
  await b.close();
}
