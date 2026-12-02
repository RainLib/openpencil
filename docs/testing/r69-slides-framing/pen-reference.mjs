#!/usr/bin/env node
// Calibrate public, offline scratch geometry using only delivered UI inputs.
import assert from 'node:assert/strict';
import {mkdir,readFile,readdir} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,click,clickControl,evaluate,key,move,observe,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,media,viewport,wide} from '../r32-presentation-camera/capture.mjs';
import {photograph} from './optics.mjs';
import {framingDraft,palette,sizes} from './matrix.mjs';
import {append,extraFill} from '../r76-slides-keyboard/long-draft.mjs';

const [dir,size,shape='original',probe]=process.argv.slice(2);
assert(dir&&sizes[size]&&(['original','portrait'].includes(shape)||shape==='long'&&['--r76','--r77'].includes(probe))&&
  (!probe||['--r72','--r72-sweep','--r73','--r76','--r77','--r81','--r90','--r111','--r113','--r117'].includes(probe)),
  'Usage: pen-reference.mjs /new-output wide|narrow|holdout original|portrait|long [--r72|--r72-sweep|--r73|--r76|--r77|--r81|--r90|--r111|--r113|--r117]');
const out=resolve(dir), view=sizes[size], spec=shape==='long'?append(framingDraft('original')):framingDraft(shape);
const theme=probe==='--r77'&&process.env.R77_THEME==='light'?'light':'dark';
const primary=process.platform==='darwin'?4:2, phases={};
await mkdir(out);
const b=await openChrome(chrome,out);
const ev=js=>evaluate(b,js), press=(k,m)=>key(b,k,m), point=xy=>click(b,...xy);
const control=n=>clickControl(b,n), named=id=>'R48 '+id;
const peeks=async()=>(await snapshot(b)).controls;
const find=async n=>(await peeks()).find(c=>c.label===n||c.text===n);
const midpoint=([x,y,w,h])=>[x+w/2,y+h/2];
const row=async id=>midpoint((await find(named(id))).rect);
const fields=()=>ev(`[...document.querySelectorAll('input')].filter(e=>e.getBoundingClientRect().width>12)
  .map(e=>({value:e.value,label:e.getAttribute('aria-label'),
  rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect())}))`);
async function field(i,v) {
  await point(midpoint((await fields())[i].rect));
  await press('a',primary);
  await b.call('Input.insertText',{text:String(v)});
  await press('Enter');
  await waitFor(async()=>(await fields())[i]?.value===String(v),'field '+v,3500);
}
async function build() {
  await control('Move');await control('Frame');
  await move(b,395,175);await button(b,395,175,true);
  for(let i=1;i<=12;i++){await move(b,395+i*520/12,175+i*300/12,true);await sleep(18);}
  await button(b,915,475,false);
  await waitFor(async()=>(await fields())[0]?.value==='Frame 1','new scratch frame',4500);
  for(const [i,id] of spec.order.entries()) {
    if(i) {await press('d',primary);await sleep(325);}
    const [x,y,w,h]=spec.boards[id];
    for(const [j,v] of [[0,named(id)],[1,x],[2,y],[4,w],[5,h]])await field(j,v);
    const fill=(await fields()).findIndex(f=>/^#?(FFFFFF|F27264|45BB89|70A9F8|D9A545)$/i.test(f.value));
    assert(fill>5);
    await field(fill,(palette[id]??extraFill).slice(1));
  }
}

function instrument() {
  const rect=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
  const describe=e=>e instanceof Element?{
    tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
    title:e.getAttribute('title'),text:e.tagName==='BUTTON'?e.textContent.trim().slice(0,60):null,
    selected:e.getAttribute('aria-selected'),rect:rect(e),visible:getComputedStyle(e).visibility,
  }:null;
  const chain=e=>{
    const values=[];
    for(let n=e;n&&n!==document.body;n=n.parentElement)values.push(describe(n));
    return values;
  };
  let events=[];
  for(const kind of ['pointerdown','pointerup','click','keydown','focusin','wheel']) {
    addEventListener(kind,e=>events.push({kind,trusted:e.isTrusted,stamp:e.timeStamp,at:performance.now(),
      x:e.clientX,y:e.clientY,key:e.key,dx:e.deltaX,dy:e.deltaY,
      target:describe(e.target.closest?.('button,[role=treeitem]')??e.target),
    }),true);
  }
  window.r69={
    ui(){
      const input=[...document.querySelectorAll('input')].find(e=>/^R48 [A-K]$/.test(e.value)&&rect(e)[2]>12);
      const buttons=[...document.querySelectorAll('button,[role=button]')].map(describe);
      const inspectorTrigger=buttons.find(e=>/inspector|properties.panel/i.test([e.label,e.title].join(' '))&&
        e.rect[0]>innerWidth-465&&e.rect[1]>50&&e.rect[1]<95);
      const nearInspector=buttons.filter(e=>e.rect[0]>=innerWidth-50&&e.rect[1]>50&&e.rect[1]<95);
      const result={rail:chain(document.querySelector('[role=tree]')),
        tools:chain(document.querySelector('[aria-label="Move"]')),inspector:chain(input),
        inspectorTrigger,nearInspector,focus:describe(document.activeElement),
        rows:[...document.querySelectorAll('[role=treeitem]')].map(describe),events};
      events=[];
      return result;
    },
  };
}
// Mask only opaque regions we can observe; these edges are not assumed to
// be the internal fit bounds. The analyzer checks alternate fit bounds.
function bands(ui) {
  const rail=ui.rail.filter(e=>e.rect[0]>=0&&e.rect[0]<15&&e.rect[2]>200&&e.rect[2]<view[0]&&
    e.rect[1]>=49&&e.rect[1]<=59).find(e=>e.rect[3]>400);
  const tool=ui.tools.find(e=>e.rect[0]>380&&e.rect[0]<410&&e.rect[2]>=30&&e.rect[2]<45&&e.rect[3]>=150);
  const inspector=ui.inspector.filter(e=>e.rect[0]>view[0]-.5*view[0]&&e.rect[1]>=50&&e.rect[1]<61&&
    e.rect[2]>=170&&e.rect[2]<=350).find(e=>e.rect[3]>360);
  return {rail:rail?.rect??null,tools:tool?.rect??null,inspector:inspector?.rect??null};
}
async function record(tag,want,{stage=false,shot=false,wait=540}={}) {
  await sleep(wait);
  const found=await ev('r69.ui()'), buttons=await peeks(), f=await fields();
  const panel=bands(found);
  const mask=stage?null:{left:panel.rail?panel.rail[0]+panel.rail[2]+1:0,
    right:panel.inspector?panel.inspector[0]:view[0],top:52,bottom:view[1],strict:true};
  const zoom=buttons.find(e=>e.label==='Zoom level')?.text??null;
  const selected=found.rows.filter(e=>e.selected==='true').map(e=>e.label);
  if(want)assert.deepEqual(selected,want.map(named),tag);
  const plates=await photograph(b.call.bind(b),view,mask,shot?join(out,tag+'.png'):undefined);
  phases[tag]={...found,selected,panel,zoom,plates,mask,
    fields:f.slice(0,6),stage};
  await json(out,'partial.json',{view,shape,spec,phases});
  return phases[tag];
}
async function wheel(dx,dy,modifiers=0) {
  await b.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:view[0]>1000?802:516,y:view[1]*.56,
    deltaX:dx,deltaY:dy,modifiers});
}
const select=async id=>point(await row(id));
async function selectedPdf() {
  const downloads=join(out,'downloads');await mkdir(downloads);
  await b.call('Page.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  await control('Export PDF');await control('Export selected slides (1)');
  const leaf=await waitFor(async()=>(await readdir(downloads)).find(x=>x.endsWith('.pdf')),'public PDF',11000);
  const text=(await readFile(join(downloads,leaf))).toString('latin1');
  const boxes=[...text.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(m=>m[1].trim().split(/\s+/).map(Number));
  assert.deepEqual(boxes,[[0,0,...spec.boards.C.slice(2)]]);
  return {leaf,boxes,length:text.length};
}
async function calibrateRowClick() {
  await press('Escape');await record('initial-none',[],{shot:true});
  const a=await row('A');await move(b,...a);await button(b,...a,true);
  await record('first-a-held',[],{wait:260});await button(b,...a,false);
  const opened=await record('first-a', ['A'],{shot:true});
  await select('A');await record('same-a',['A']);
  const c=await row('C');await move(b,...c);await button(b,...c,true);
  await record('c-held',['A'],{wait:260});await button(b,...c,false);
  await record('switch-c',['C'],{shot:true});
  await select('C');await record('same-c',['C']);
  await wheel(28,-19);await wheel(31,14);await record('pan-c',['C'],{shot:true});
  await select('C');await record('refit-c',['C'],{shot:true});
  if(shape==='original') {
    await control('Zoom level');
    const actual=await waitFor(async()=>(await peeks()).find(c=>c.role==='menuitem'&&c.text.startsWith('Zoom to 100%')),
      'live 100% Zoom menu action');
    await point(midpoint(actual.rect));await record('zoom-c',['C']);
    await select('C');await record('refit-after-zoom',['C']);
  }
  await select('B');await record('switch-b',['B'],{shot:true});
  await select('C');const before=await record('before-collapse',['C']);
  const toggle=before.inspectorTrigger??before.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
  let inspectorTest=null;
  if(toggle) {
    await point(midpoint(toggle.rect));
    const hidden=await record('inspector-toggle',['C'],{shot:true});
    inspectorTest={entry:toggle,changed:JSON.stringify(before.panel.inspector)!==JSON.stringify(hidden.panel.inspector)};
    if(inspectorTest.changed) {
      await select('B');await record('b-with-hidden-inspector',['B'],{shot:true});
      await select('C');await record('c-with-hidden-inspector',['C'],{shot:true});
      const compact=phases['c-with-hidden-inspector'];
      const back=compact.inspectorTrigger??compact.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
      if(back&&!compact.panel.inspector){await point(midpoint(back.rect));await record('inspector-reopen',['C'],{shot:true});}
    }
  }
  // PDF is a negative control on the original, unmodified A/C/B.
  const pdf=shape==='original'?await selectedPdf():null;
  await record('before-play',['C']);
  await control('Present');await record('play',undefined,{stage:true,shot:true});
  await press('Escape');await record('return-c',['C'],{shot:true,wait:850});
  await wheel(48,41);await record('panned-before-play',['C']);
  await control('Present');await record('panned-play',undefined,{stage:true});
  await press('Escape');await record('panned-return-c',['C'],{shot:true,wait:850});
  await select('C');await press('Escape');await record('esc-from-row',[],{shot:true});
  await select('A');await record('a-after-esc',['A'],{shot:true});
  await json(out,'complete.json',{view,shape,spec,phases,inspectorTest,pdf,browser:b.meta,
    offline:!(await snapshot(b)).online});
  console.log(JSON.stringify({shape,size,open:opened.panel,inspectorTest,
    phases:Object.fromEntries(Object.entries(phases).map(([n,v])=>[n,{zoom:v.zoom,plates:v.plates}]))}));
}

try {
  await b.call('Page.enable');await viewport(b,wide);await media(b,false);
  if(theme==='light')await b.call('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
  const nav=await b.call('Page.navigate',{url:'https://app.pen.dev/'});
  assert(!nav.errorText);
  await waitFor(()=>ev(`location.origin==='https://app.pen.dev'&&!!document.querySelector('canvas')&&
    /Sign In/.test(document.body.innerText)&&!!document.querySelector('[aria-label=Frame]')`),'anonymous blank editor',26000);
  await observe(b);
  const initial=await snapshot(b);
  assert(/untitled\.pen/i.test(initial.text)&&!initial.controls.some(c=>c.role==='treeitem'));
  await b.call('Network.enable');
  await b.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert(!(await snapshot(b)).online);
  await build();
  if(probe==='--r77'&&theme==='light') {
    // As in the R63 replay, browser media alone does not switch Pen's theme.
    await control('Settings');
    const choice=await waitFor(()=>ev(`[...document.querySelectorAll('button,[role=radio]')].filter(e=>
      e.textContent.trim()==='Light').map(e=>{
        const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]
      }).find(r=>r[2]>8&&r[3]>8)`),'visible Light appearance choice');
    await point(midpoint(choice));await sleep(210);await press('Escape');await sleep(330);
    assert.equal(await ev("document.documentElement.classList.contains('dark')"),false);
  }
  await viewport(b,view);
  if(!await find('Layers')){await control('Sidebar');await sleep(380);}
  await control('Slides');await waitFor(()=>find(named('A')),'Slides with our frames',6500);
  await ev(`(${instrument})()`);

  if(probe) {
    const cases=probe==='--r117'?await import('../r117-fitted-slide-phase/replay.mjs'):
      probe==='--r113'?await import('../r113-fitted-slide-escape/cases.mjs'):
      probe==='--r111'?await import('../r111-slides-easing/paired-optics.mjs'):
      probe==='--r90'?await import('../r90-slides-reorder/replay.mjs'):
      probe==='--r81'?await import('../r81-canvas-wheel-pose/cases.mjs'):
      probe==='--r77'?await import('../r77-slide-card-visual/cases.mjs'):
      probe==='--r76'?await import('../r76-slides-keyboard/cases.mjs'):
      probe==='--r73'?await import('../r73-slides-camera/pen-curves.mjs'):
      await import('../r72-slides-escape/pen-cases.mjs');
    const run=probe==='--r72-sweep'?cases.sweep:cases.exercise;
    const measures=await run({
      b,out,view,size,shape,spec,theme,record,select,locate:row,press,point,control,find,wheel,selectedPdf,fields,
    });
    await json(out,'complete.json',{view,shape,spec,phases,measures,browser:b.meta,
      offline:!(await snapshot(b)).online});
  } else {
    await calibrateRowClick();
  }
} catch(error) {
  await json(out,'failed.json',{error:String(error),snapshot:await snapshot(b).catch(()=>null)});
  throw error;
} finally {await Promise.race([b.close(),sleep(3600)]);}
process.exit(0);
