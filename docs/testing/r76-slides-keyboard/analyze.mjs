#!/usr/bin/env node
// Recompute the keyboard receipts from the paired anonymous/product runs.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [directory,...only]=process.argv.slice(2);
assert(directory,'Usage: analyze.mjs /receipt-root [lanes...]');
const root=resolve(directory);
const lanes=['original-wide','original-narrow','portrait-holdout','long-narrow'];
const read=async(folder,leaf)=>JSON.parse(await readFile(join(root,folder,leaf)));
const names=ids=>ids.map(id=>'R48 '+id);
const nameFrom=key=>key===' '?'Space':key;

const sceneCases={
  'geometry-up':['A','geometry-focus'],
  'none-forward-down':['A','none-forward'],
  'none-reverse-down':['A','none-reverse'],
  'none-up':['A','none-up-focus'],
  'none-left':['A','none-left-focus'],
  'none-right':['A','none-right-focus'],
  'entry-forward-up':['A','entry-forward'],
  'entry-reverse-up':['A','entry-reverse'],
  'mouse-c-up':['A','mouse-c-panned'],
  'mouse-after-up-down':['C','mouse-c-up'],
  'mouse-after-down-down':['B','mouse-after-up-down'],
  'mouse-tail-down':['A','mouse-after-down-down'],
  'first-up':['B','first-click'],
  'last-down':['A','last-click'],
  'left':['A','left-focus'],
  'right':['B','right-focus'],
};

function summarize(phase) {
  const {focus,selected,zoom,doc,fields,scroll,visibleRows,plates,menus}=phase;
  const key=phase.events.find(e=>e.name==='keydown'&&e.key!=='Tab');
  return {focus:focus?.label??focus?.tag,focusVisible:focus?.focusVisible,selected,
    key:key?{key:nameFrom(key.key),target:key.target?.label??key.target?.tag,at:key.at,
      mods:[key.shift,key.alt,key.ctrl,key.meta],trusted:key.trusted}:null,
    zoom,docVersion:doc?.version,actor:doc?.selection,fields,scroll,
    rows:visibleRows.map(r=>r.label),plates,menus:menus.map(m=>m.label)};
}
function trustworthy(phase) {
  const events=phase.events.filter(e=>e.name==='keydown'||e.name==='keyup');
  assert(events.length>=2&&events.every(e=>e.trusted),'engine-delivered key events');
}
function expectedBox(spec,id,phase,selected,w,h) {
  const [,,bw,bh]=spec.boards[id], right=w-(selected?229:0), left=438;
  const zoom=Math.min((right-left-80)/bw,(h-196)/bh);
  const x=(left+right-bw*zoom)/2, y=(h-bh*zoom)/2;
  const mask=phase.mask;
  return [Math.max(mask.left,x),Math.max(mask.top,y),Math.min(mask.right,x+bw*zoom),Math.min(mask.bottom,y+bh*zoom)];
}
function placed(stage) {
  return Object.entries(stage.plates).sort((a,b)=>b[1].area-a[1].area)[0]?.[0];
}
async function focusStroke(folder,phase,view,tag) {
  const {pixel}=screenPng(await readFile(join(root,folder,`${tag}.png`)));
  const [, ,dpr]=view;
  const rows=phase.visibleRows.filter(r=>['R48 A','R48 C','R48 B'].includes(r.label));
  const isRing=(x,y)=>{
    const p=pixel(x,y);
    return p[0]===59&&p[1]===130&&p[2]===246;
  };
  return Object.fromEntries(rows.map(({label,rect:[l,t,r,b]})=>{
    let ink=0;
    for(let y=Math.ceil((t+15)*dpr);y<Math.floor((b-15)*dpr);y++) {
      for(const x of [l,l+.5,l+1,l+1.5,r-2,r-1.5,r-1,r-.5]) {
        if(isRing(Math.round(x*dpr),y))ink++;
      }
    }
    return [label,ink];
  }));
}

const output=[];
for(const lane of (only.length?only:lanes)) {
  const folder=side=>side+'-'+lane;
  const [p,b,a]=await Promise.all(['pen','before','after'].map(side=>read(folder(side),'keyboard.json')));
  assert.deepEqual(p.view,a.view);assert.deepEqual(b.view,a.view);
  const [w,h]=a.view;
  const pairs={};
  function keep(tag) {
    assert(p.phases[tag]&&b.phases[tag]&&a.phases[tag],lane+' '+tag);
    pairs[tag]=[p,b,a].map(run=>summarize(run.phases[tag]));
  }
  if(lane==='long-narrow') {
    const path=[...Array.from('CBDEFGHIJKA',(id,i)=>['long-down-'+(i+1),id]),
      ...Array.from('KJIHG',(id,i)=>['long-up-'+(i+1),id])];
    for(const [tag,id] of path) {
      const next=a.phases[tag];
      assert.deepEqual(next.selected,names([id]),tag);
      assert.equal(next.focus.label,'R48 '+id,tag+' retained row focus');
      assert(next.visibleRows.some(r=>r.label===next.focus.label),tag+' semantic row is on screen');
      const key=(['A','C','B'].includes(id)?'r48-':'r76-')+id.toLowerCase();
      assert.deepEqual(next.doc.selection,[key]);
      assert.equal(next.doc.version,a.phases['long-entry'].doc.version);
      assert.equal(next.doc.hash,a.phases['long-entry'].doc.hash);
      trustworthy(next);keep(tag);
    }
    for(const tag of ['long-entry','long-wheel-top','long-wheel-bottom'])keep(tag);
    for(const tag of ['long-wheel-top','long-wheel-bottom']) {
      assert.deepEqual(a.phases[tag].doc.selection,['r76-g'],tag+' wheel did not change the document selection');
      assert.equal(a.phases[tag].doc.version,a.phases['long-entry'].doc.version);
    }
    output.push({lane,view:a.view,pairs});continue;
  }
  const product=await read(folder('after'),'complete.json');
  assert(product.contexts.some(c=>c.canvas==='op'&&c.kind==='webgl2'&&c.ok));
  assert(product.wasm.some(url=>url.includes('canvaskit.wasm')));
  const errors={}, referenceEdgeErrors={};
  for(const [tag,[id,origin]] of Object.entries(sceneCases)) {
    const phase=a.phases[tag], from=a.phases[origin];
    assert.deepEqual(p.phases[tag].selected,names([id]),lane+' public '+tag);
    assert.deepEqual(phase.selected,names([id]),tag+' visual/semantic selection');
    assert.equal(phase.focus.label,'R48 '+id,tag+' actual semantic focus follows');
    assert.deepEqual(phase.doc.selection,['r48-'+id.toLowerCase()],tag+' real REST selection');
    assert.equal(phase.doc.version,from.doc.version,tag+' version');
    assert.equal(phase.doc.hash,from.doc.hash,tag+' no document nudge');
    trustworthy(phase);keep(tag);
    const fit=expectedBox(product.spec,id,phase,!!from.selected.length,w,h);
    const painted=phase.plates[id]?.bounds;
    assert(painted,lane+' '+tag+' real canvas pixels');
    const error=Math.max(...fit.map((x,i)=>Math.abs(x-painted[i])));
    assert(error<=1.75,JSON.stringify({lane,tag,error,fit,painted}));
    errors[tag]=Math.round(error*1000)/1000;
    const reference=p.phases[tag].plates[id]?.bounds;
    if(reference)referenceEdgeErrors[tag]=Math.max(...reference.map((x,i)=>Math.abs(x-painted[i])));
  }
  for(const tag of ['geometry-source','geometry-source-reread','geometry-focus','none-forward','none-reverse',
    'enter-panned','enter','space-panned','space','home','end','shift-up','alt-down','primary-up','control-down',
    'name-focus','name-left','name-up','name-escape','pdf-open','pdf-down','pdf-up','pdf-escape',
    'stage-c','stage-down','stage-up','stage-right','stage-left','stage-escape']) {
    if([p,b,a].every(x=>x.phases[tag]))keep(tag);
  }
  const keyControls=['enter','space','home','end','shift-up','primary-up','control-down',
    'name-left','name-up','name-escape','pdf-down','pdf-up','pdf-escape','stage-escape'];
  for(const tag of keyControls.filter(t=>a.phases[t])) {
    assert.deepEqual(a.phases[tag].selected,names(['C']),tag+' old selection unaffected');
    assert.deepEqual(a.phases[tag].doc.selection,['r48-c']);
  }
  for(const [tag,origin] of Object.entries({
    'enter':'enter-panned','space':'space-panned','home':'home-focus','end':'end-focus',
    'name-left':'name-focus','name-up':'name-focus','name-escape':'name-focus',
    'pdf-down':'before-pdf','pdf-up':'before-pdf','pdf-escape':'before-pdf','stage-escape':'before-play',
  })) {
    const pose=a.phases[tag], before=a.phases[origin];
    assert.equal(pose.doc.hash,before.doc.hash,tag+' does not edit the document');
    assert.equal(pose.doc.version,before.doc.version,tag+' does not publish a document edit');
    if(tag!=='enter'&&tag!=='space')assert.equal(pose.zoom,before.zoom,tag+' keeps existing framing');
  }
  assert.equal(a.phases['name-up'].focus.tag,'INPUT');
  assert(a.phases['pdf-open'].menus.some(m=>m.label.startsWith('Export selected slides')));
  assert.equal(a.phases['pdf-escape'].menus.length,0);
  assert.equal(a.phases.home.focus.label,'R48 A');
  assert.equal(a.phases.end.focus.label,'R48 B');
  for(const tag of ['enter','space']) {
    assert.deepEqual(p.phases[tag].plates.C.bounds,p.phases[tag+'-panned'].plates.C.bounds);
    assert.notDeepEqual(a.phases[tag].plates.C.bounds,a.phases[tag+'-panned'].plates.C.bounds);
  }
  for(const [tag,id] of Object.entries({'stage-c':'C','stage-down':'C','stage-up':'C','stage-right':'B','stage-left':'C'})) {
    assert.equal(placed(a.phases[tag]),placed(b.phases[tag]),tag+' unchanged product presentation');
    assert.equal(placed(p.phases[tag]),id,tag+' public presentation');
  }
  const stroke=await focusStroke(folder('after'),a.phases['geometry-up'],a.view,'geometry-up');
  assert(stroke['R48 A']>120&&stroke['R48 C']===0,'actual R76 CanvasKit outline moves to A');
  let pdf=null;
  if(lane.startsWith('original')) {
    const files=await Promise.all(['before','after'].map(side=>readFile(join(root,folder(side),'selected.pdf'))));
    const masks=files.map(bytes=>[...bytes.toString('latin1').matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)]
      .map(m=>m[1].trim().split(/\s+/).map(Number)));
    assert.deepEqual(masks,[[[0,0,500,260]],[[0,0,500,260]]],'selected PDF still means one C-sized page');
    const sameDocument=b.phases['before-pdf'].doc.hash===a.phases['before-pdf'].doc.hash;
    const sameBytes=files[0].equals(files[1]);
    if(sameDocument)assert(sameBytes,'PDF bytes match when input document matches');
    pdf={sameDocument,sameBytes,mediaBox:masks[0][0]};
  }
  output.push({lane,view:a.view,errors,referenceEdgeErrors,stroke,pdf,pairs});
}
console.log('[\n'+output.map(l=>JSON.stringify(l)).join(',\n')+'\n]');
