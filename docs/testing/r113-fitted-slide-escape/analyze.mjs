#!/usr/bin/env node
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,readdir} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {ink} from '../r69-slides-framing/optics.mjs';
import {framingDraft} from '../r69-slides-framing/matrix.mjs';
import {blueBoard} from '../r72-slides-escape/film-optics.mjs';

const [rootArg,...names]=process.argv.slice(2);
assert(rootArg,'Usage: analyze.mjs /replay-or-extracted-receipt [lane...]');
const root=resolve(rootArg);
const read=async path=>JSON.parse(await readFile(path,'utf8'));
const gap=(a,b)=>a&&b?Math.max(...a.map((x,i)=>Math.abs(x-b[i]))):null;
const close=(a,b,tolerance=1.5)=>{const d=gap(a,b);return d!==null&&d<=tolerance;};
const round=n=>Math.round(n*1000)/1000;
const box=(obj,id)=>obj[id]?.bounds??null;
const cache=new Map();

function wasmPin(pin,name) {
  assert(pin.valid,name+' cannot be treated as a pinned comparison');
  assert.deepEqual(pin.before.disk,pin.after.disk);
  assert.deepEqual(pin.before.replay,pin.after.replay);
  assert.deepEqual(pin.before.preview,pin.after.preview);
  assert.equal(pin.before.daemon,pin.after.daemon);
  for(const side of [pin.before,pin.after]) {
    if(pin.preview)assert.deepEqual(side.preview,side.replay);
    for(const [path,digest] of Object.entries(side.disk))assert.equal(side.replay[path],digest);
  }
  for(const path of Object.keys(pin.before.replay))assert(pin.browser.some(r=>
    r.path===path&&r.status===200&&!r.cached),path+' fetched by the isolated browser');
  const wasm=pin.before.replay['/pkg/op_host_web_bg.wasm'];
  if(pin.expect)assert.equal(wasm,pin.expect);
  return wasm;
}

function raster(png,view,mask) {
  const key=JSON.stringify([createHash('sha256').update(png).digest('hex'),view,mask]);
  if(!cache.has(key))cache.set(key,ink(png,view,mask));
  return cache.get(key);
}

function fit(view,id,reserve) {
  // Independently compare to R69's authored geometry and measured UI
  // margins. Do not use a displayed zoom label to classify an endpoint.
  const [w,h]=view,[,,bw,bh]=framingDraft('original').boards[id];
  const left=438+40,right=w-(reserve?229:0)-40;
  const factor=Math.min((right-left)/bw,(h-196)/bh);
  const x=(left+right)/2,y=h/2;
  return [x-bw*factor/2,y-bh*factor/2,x+bw*factor/2,y+bh*factor/2];
}

const overlap=([l,t,r,b],[x,y,s,n])=>l<s&&x<r&&t<n&&y<b;
const obscures=(toast,raster,models)=>Object.entries(raster).some(([id,{bounds}])=>
  overlap(toast.rect,bounds)||models.filter(model=>model.id===id).some(({rect})=>
    overlap(toast.rect,rect)&&bounds.filter((edge,i)=>Math.abs(edge-rect[i])<=1.5).length>=3));
function knownOcclusions(trial,start,end,view) {
  const reserved={id:'C',rect:fit(view,'C',true)};
  const target=trial.kind==='switch'?'B':'C';
  // A named overlay may cover an extremum and no longer intersect the
  // visible raster of that board. Require its other three edges to match
  // an independent model before treating that model as evidence of cover.
  return [
    ...trial.before.toasts.filter(t=>obscures(t,start,[reserved]))
      .map(toast=>({phase:'before',...toast})),
    ...trial.after.toasts.filter(t=>obscures(t,end,[reserved,{id:target,rect:fit(view,target,false)}]))
      .map(toast=>({phase:'after',...toast})),
  ];
}

async function opticalFilm(folder,trial,view) {
  if(!trial.frames)return null;
  const esc=trial.events.find(e=>e.key==='Escape');
  const up=trial.events.find(e=>e.type==='mouseup');
  const frames=await Promise.all(trial.frames.map(async f=>{
    const image=await readFile(join(folder,trial.tag,f.file));
    return {ms:round(f.timestamp*1000-(trial.origin+up.stamp)),
      c:blueBoard(image,view,trial.before.mask.left)?.bounds??null};
  }));
  const targetFrames=esc?frames.filter(f=>f.ms>=trial.elapsed):[];
  const visibleFrames=frames.filter(f=>f.c);
  const first=visibleFrames[0]?.c;
  const last=visibleFrames.at(-1)?.c;
  const diff=frames.filter(f=>!esc||f.ms<trial.elapsed).map(f=>gap(first,f.c)).filter(x=>x!==null);
  return {preEscapeMaxGap:diff.length?Math.max(...diff):null,
    firstMotionAfterEscapeMs:targetFrames.find(f=>gap(first,f.c)>3)?.ms??null,
    firstNearFinalMs:targetFrames.find(f=>close(last,f.c,3))?.ms??null,
    frames};
}

const lanes=[];
for(const name of names.length?names:(await readdir(root)).sort()) {
  const folder=join(root,name);
  const raw=await read(join(folder,'r113.json')).catch(error=>{
    if(!names.length&&['ENOENT','ENOTDIR'].includes(error.code))return null;
    throw error;
  });
  if(!raw)continue;
  const pin=raw.offline?null:await read(join(folder,'asset-pin.json'));
  const result={name,view:raw.view,profile:raw.profile,source:raw.source,
    browser:(raw.browser??(await read(join(folder,'complete.json'))).browser.version).product,
    wasm:pin?wasmPin(pin,name):null,
    trials:[]};
  for(const trial of raw.trials) {
    const {tag,kind,elapsed,before,after}=trial;
    assert.deepEqual(before.selected,['R48 C']);
    assert.deepEqual(after.selected,kind==='same-alone'?['R48 C']:[]);
    assert(trial.seed.trusted&&trial.events.every(e=>e.trusted),tag+' delivered input');
    const esc=trial.events.find(e=>e.key==='Escape');
    const up=trial.events.find(e=>e.type==='mouseup')??trial.seed;
    assert.equal(elapsed,esc?esc.stamp-up.stamp:null,tag+' actual delivery difference');
    const shot=phase=>readFile(join(folder,tag+'-'+phase+'.png'));
    const [a,b]=await Promise.all([shot('before'),shot('after')]);
    const old=raster(a,raw.view,before.mask),next=raster(b,raw.view,after.mask);
    assert.deepEqual(old,before.plates,tag+' independent source PNG');
    assert.deepEqual(next,after.plates,tag+' independent destination PNG');
    const commonMask={left:Math.max(before.mask.left,after.mask.left),
      top:Math.max(before.mask.top,after.mask.top),right:Math.min(before.mask.right,after.mask.right),
      bottom:Math.min(before.mask.bottom,after.mask.bottom)};
    const common=[box(raster(a,raw.view,commonMask),'C'),box(raster(b,raw.view,commonMask),'C')];
    const from=box(old,'C'),to=box(next,'C'),bEnd=box(next,'B');
    const occlusions=knownOcclusions(trial,old,next,raw.view);
    const outcome=occlusions.length?'obscured':close(common[0],common[1])?'kept':
      close(to,fit(raw.view,'C',false))?'reveal-c':close(bEnd,fit(raw.view,'B',false))?'reveal-b':
      close(to,fit(raw.view,'C',true))?'reserved-c':'other';
    const suppressed=trial.before.toasts.length+trial.after.toasts.length-occlusions.length;
    result.trials.push({tag,kind,elapsed:elapsed===null?null:round(elapsed),
      listenerElapsed:esc?round(esc.at-up.at):null,
      before:from,after:to,bEnd,sharedEdgeDelta:gap(...common),
      zoom:[before.zoom,after.zoom],outcome,occlusions,nonOverlappingToasts:suppressed,
      film:await opticalFilm(folder,{...trial,origin:raw.origin},raw.view)});
  }
  const fitted=result.trials.filter(t=>t.kind==='same');
  result.latestReveal=fitted.filter(t=>t.outcome==='reveal-c').sort((a,b)=>b.elapsed-a.elapsed)[0]?.elapsed??null;
  result.earliestKeep=fitted.filter(t=>t.outcome==='kept').sort((a,b)=>a.elapsed-b.elapsed)[0]?.elapsed??null;
  lanes.push(result);
}
assert(lanes.length>0,'at least one complete input receipt');

// Keep the summary diffable, one trial per line. The raw event times and
// independent screenshots are retained alongside this derived result.
console.log('[\n'+lanes.map(({trials,...l})=>
  '  '+JSON.stringify(l).slice(0,-1)+',"trials":[\n'+trials.map(t=>'    '+JSON.stringify(t)).join(',\n')+
  '\n  ]}').join(',\n')+'\n]');
