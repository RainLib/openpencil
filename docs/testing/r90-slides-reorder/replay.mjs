#!/usr/bin/env node
// Real mouse events and composited pixels, never a synthetic reorder command.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,clickControl,evaluate,key,move,observe,shot,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,media,viewport} from '../r32-presentation-camera/capture.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {sizes} from '../r69-slides-framing/matrix.mjs';

const initial=['R48 A','R48 C','R48 B'], swapped=['R48 C','R48 A','R48 B'];
const initialIds=['r48-a','r48-c','r48-b'], swappedIds=['r48-c','r48-a','r48-b'];
const primary=process.platform==='darwin'?4:2;

function observeRail() {
  const events=[];
  let releaseAt;
  for(const kind of ['mousemove','mousedown','mouseup','dragstart','dragend','drop','keydown']){
    addEventListener(kind,e=>{
      if(kind==='mouseup')releaseAt=performance.now();
      events.push([kind,e.isTrusted,e.clientX,e.clientY,e.buttons,e.key]);
    },true);
  }
  const rows=()=>[...document.querySelectorAll('[role=treeitem]')].flatMap(e=>{
    const name=e.getAttribute('aria-label');
    if(!/^R48 [ACB]$/.test(name??''))return [];
    const r=e.getBoundingClientRect(), s=getComputedStyle(e);
    const rect=e.dataset.opBounds?.split(',').map(Number)??[r.left,r.top,r.right,r.bottom];
    if(rect[3]<=rect[1]||rect[2]<=rect[0])return [];
    return [{name,rect,selected:e.getAttribute('aria-selected'),cursor:s.cursor,
      transform:s.transform,opacity:s.opacity,draggable:[e,...e.querySelectorAll('[draggable=true]')]
        .filter(n=>n.draggable).map(n=>n.tagName)}];
  });
  const sinceUp=()=>releaseAt==null?null:performance.now()-releaseAt;
  window.r90={rows,sinceUp,take:()=>({rows:rows(),sinceUp:sinceUp(),
    events:events.splice(0)}),metadata:()=>({online:navigator.onLine,
    reduced:matchMedia('(prefers-reduced-motion: reduce)').matches,
    editorAsset:[...document.scripts].map(e=>e.src).filter(Boolean).map(src=>new URL(src).pathname)
      .find(p=>p.includes('/(editor)/page-'))??null})};
}

export async function exercise({b,out,view,select,api,file,expectCancellation=false}) {
  const ev=expr=>evaluate(b,expr), phases={};
  const order=rows=>rows.map(r=>r.name);
  const rows=()=>ev('r90.rows()');
  await ev(`(${observeRail})()`);
  const metadata=await ev('r90.metadata()');
  const report={view,metadata,chrome:b.meta.version.product,phases};
  const original=api?await api():null;
  const originalBytes=file?await readFile(file):null;
  const ids=doc=>doc.document.pages[0].children.map(n=>n.id);
  if(api)assert.deepEqual(ids(original),initialIds);
  const point=(row,dx,dy)=>[row.rect[0]+dx,row.rect[1]+dy];
  const center=row=>point(row,(row.rect[2]-row.rect[0])/2,(row.rect[3]-row.rect[1])/2);
  const row=async name=>(await rows()).find(r=>r.name===name);
  async function take(tag,delay=0) {
    if(delay)await sleep(delay);
    // Both timestamps are page-clock samples around an asynchronous compositor
    // capture. They bound sampling latency, not the exact compositor frame time.
    const state=await ev('r90.take()');
    assert(state.events.every(e=>e[1]),tag+' received only trusted input');
    await shot(b,join(out,tag+'.png'));
    phases[tag]={...state,captureMs:[state.sinceUp,await ev('r90.sinceUp()')]};
    return state;
  }
  async function drag(start,stop,step,release=stop) {
    await move(b,...start);await button(b,...start,true);
    if(step)await step('pressed');
    for(let i=1;i<=8;i++){
      await move(b,...start.map((v,j)=>v+(stop[j]-v)*i/8),true);
      if(i===4&&step)await step('between');
      await sleep(18);
    }
    if(step)await step('held');
    await button(b,...release,false);
    if(step)await step('released');
  }
  const rewind=async()=>{
    await key(b,'z',primary);
    if(api)await waitFor(async()=>JSON.stringify(ids(await api()))===JSON.stringify(initialIds),'Undo published order',7000);
    await waitFor(async()=>JSON.stringify(order(await rows()))===JSON.stringify(initial),'original Slides order');
  };

  await select('C');
  await move(b,503,146);
  assert.deepEqual(order((await take('before',440)).rows),initial);
  const a=await row('R48 A'), c=await row('R48 C');
  const [cx,cy]=center(c), to=[cx,cy+37];
  await drag(center(a),to,async tag=>{
    await take(tag,tag==='released'?0:85);
    if(api&&tag==='held')assert.deepEqual((await api()).document,original.document,'drag preview stays out of file actor');
  });
  const result=await take('settled',270);
  report.reordered=JSON.stringify(order(result.rows))!==JSON.stringify(initial);
  if(api){
    assert.deepEqual(order(result.rows),swapped);
    assert.deepEqual(phases.held.rows.filter(r=>r.selected==='true').map(r=>r.name),['R48 C']);
    const committed=await waitFor(async()=>{
      const next=await api();return JSON.stringify(ids(next))===JSON.stringify(swappedIds)&&next;
    },'one real reorder published by file actor',7000);
    assert.deepEqual(committed.document.pages[0].children,[original.document.pages[0].children[1],
      original.document.pages[0].children[0],original.document.pages[0].children[2]]);
  }
  if(report.reordered){
    await rewind();await take('undo',220);
  }
  if(!api){
    // Negative if these authoring surfaces are not a reorder affordance.
    for(const [tag,d] of [['number',[19,19]],['edge',[3,64]],['selected',null]]){
      if(!d)await select('A');
      await drag(d?point(a,...d):center(a),to,phase=>phase==='held'?take(tag+'-held',85):undefined);
      const end=await take(tag+'-settled',270);
      if(JSON.stringify(order(end.rows))!==JSON.stringify(initial))await rewind();
    }
  } else {
    const start=center(await row('R48 A'));
    const outside=[view[0]*.68,cy+37];
    report.cancellations={};
    async function cancellation(tag,run) {
      await select('C');await sleep(380);
      const before=await api();
      await run();
      const end=await take(tag+'-settled',300);
      const moved=JSON.stringify(order(end.rows))!==JSON.stringify(initial);
      const next=moved&&!expectCancellation
        ? await waitFor(async()=>{
          const current=await api();return JSON.stringify(ids(current))!==JSON.stringify(initialIds)&&current;
        },tag+' edit published',7000)
        : await api();
      report.cancellations[tag]={order:order(end.rows),selected:end.rows.filter(r=>r.selected==='true').map(r=>r.name),
        actorUnchanged:JSON.stringify(next.document)===JSON.stringify(before.document)};
      if(expectCancellation){
        assert.deepEqual(order(end.rows),initial,tag+' restores the canonical visual order');
        assert.deepEqual(report.cancellations[tag].selected,['R48 C'],tag+' preserves selection');
        assert.deepEqual(next.document,before.document,tag+' never changes the file actor');
      }
      if(moved)await rewind();
    }
    await cancellation('outside',()=>drag(start,outside,tag=>tag==='held'?take('outside-held',85):undefined));
    await cancellation('direct-up',()=>drag(start,to,undefined,outside));
    await cancellation('escape',()=>drag(start,to,async tag=>{
      if(tag==='held'){await key(b,'Escape');await take('escape-held',85);}
    }));
    await cancellation('same-slot',async()=>{
      await move(b,...start);await button(b,...start,true);
      await move(b,...to,true);await sleep(85);
      await move(b,...start,true);await take('same-slot-held',85);
      await button(b,...start,false);
    });
    await clickControl(b,'Present');
    await waitFor(async()=> (await rows()).length===0,'Play hides editor slide rows');
    await take('on-stage',240);
    await key(b,'Escape');
    await waitFor(async()=>JSON.stringify(order(await rows()))===JSON.stringify(initial),'Play returns to the original deck');
    await take('return',240);
    assert.deepEqual((await api()).document,original.document);
    assert.deepEqual(await readFile(file),originalBytes);
  }
  await json(out,'reorder.json',report);
  return {metadata,reordered:report.reordered,phases:Object.keys(phases)};
}

async function product() {
  const [bundle,dir,size,preference='normal',mode='candidate']=process.argv.slice(2);
  assert(bundle&&dir&&['wide','narrow'].includes(size)&&['normal','reduce'].includes(preference)&&['baseline','candidate'].includes(mode),
    'Usage: replay.mjs /bundle/pkg /fresh-output wide|narrow [normal|reduce] [baseline|candidate]');
  const out=resolve(dir), view=sizes[size];
  await mkdir(out);
  await json(out,'bundle.json',{wasmSha256:createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex')});
  await withDaemon(bundle,false,async(base,file)=>{
    const b=await openChrome(chrome,out);
    try {
      await b.call('Page.enable');await viewport(b,view);await media(b,preference==='reduce');
      await b.call('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
      await waitFor(()=>evaluate(b,`!!document.querySelector('[aria-label=Sidebar][data-op-a11y-id]')`),'CanvasKit editor',24000);
      await observe(b);
      if(!(await snapshot(b)).controls.some(e=>e.label==='Layers'))await clickControl(b,'Sidebar');
      await clickControl(b,'Slides');
      await waitFor(async()=> (await snapshot(b)).controls.some(e=>e.label==='R48 A'),'Slides rows');
      await exercise({b,out,view,select:id=>clickControl(b,'R48 '+id),api:()=>get(base,'/api/mcp/document'),file,
        expectCancellation:mode==='candidate'});
    } finally {await Promise.race([b.close(),sleep(3500)]);}
  });
}

if(process.argv[1]&&import.meta.url===pathToFileURL(resolve(process.argv[1])).href)await product();
