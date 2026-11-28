#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {join} from 'node:path';
import {fitCamera,difference,predictCamera} from './camera-fit.mjs';
import {qualified} from './wheel-reveal.mjs';

const root=process.argv[2];
assert(root,'Usage: analyze.mjs /unpacked-traces');
const read=(...p)=>readFile(join(root,...p),'utf8').then(JSON.parse);
const round=(x,n=3)=>Number(x.toFixed(n));
const rounded=a=>a.map(x=>round(x));
const prior=new Set([
  'east-narrow/blank-split-certified','east-wide/blank-split-certified',
  'east-wide/blank-above','west-narrow/blank-split-certified',
  'west-wide/blank-above','west-wide/blank-half',
]);
const dirs=(await readdir(root,{withFileTypes:true})).filter(d=>d.isDirectory()).map(d=>d.name).sort();
const rows=[];
for(const lane of dirs.filter(l=>/^(pen|base|fixed|reduced|saved|reopened)-/.test(l))) {
  const done=await read(lane,'complete.json');
  const env=await read(lane,'environment.json');
  const [w,h]=done.view,boards=env.spec.boards,name=lane.split('-').slice(-2).join('-');
  for(const key of done.cases) {
    const state=await read(lane,`${key}.json`);
    const entry=await read(lane,`${key}.entry-recovery.json`);
    const exit=await read(lane,`${key}.recovery.json`);
    for(const photo of [entry,exit]) {
      assert(photo.events.every(e=>e.trusted),'not all wheel inputs were trusted');
      const again=fitCamera(photo.samples,boards,photo.mask);
      assert.deepEqual(JSON.parse(JSON.stringify(again)),photo.fit,`${lane}/${key}: raw camera fit mismatch`);
    }
    const visibility=state.after.plates[state.shown]?'target':
      Object.keys(state.after.plates).length?'other-only':'no-board';
    const accepted=qualified(entry)&&qualified(exit);
    const row={lane,key,previouslyUnresolved:prior.has(`${name}/${key}`),
      launchLabel:state.before.zoom,returnLabel:state.after.zoom,shown:state.shown,
      visible:Object.keys(state.after.plates),visibility,
      edited:state.edit?.changed??state.edited??null,qualified:accepted,
      entryRepeat:entry.drift,exitRepeat:exit.drift,entryRms:entry.fit?round(entry.fit.rms):null,
      exitRms:exit.fit?round(exit.fit.rms):null};
    if(accepted) {
      const a=entry.fit,b=exit.fit,factor=b.zoom/a.zoom;
      row.entry={pan:rounded(a.pan),zoom:round(a.zoom,6),gain:rounded(a.gain),edges:a.edges};
      row.exit={pan:rounded(b.pan),zoom:round(b.zoom,6),gain:rounded(b.gain),edges:b.edges};
      row.effectiveInset=round((1-factor)*(w-state.before.mask.left-52));
      row.inferredPivot=rounded(b.pan.map((p,i)=>(p-factor*a.pan[i])/(1-factor)));
      row.models=Object.fromEntries(['inspector','center','chrome-mid','full-width','keep'].map(mode=>{
        const d=difference(b,predictCamera(a.pan,a.zoom,[w,h],state.before.mask.left,mode));
        return [mode,{zoom:round(d.zoom,6),pan:rounded(d.pan)}];
      }));
    }
    rows.push(row);
  }
}
const pen=rows.filter(r=>r.lane.startsWith('pen-'));
const certified=pen.filter(r=>r.qualified);
const unresolved=certified.filter(r=>r.previouslyUnresolved);
const peak=(list,key)=>list.length?round(Math.max(...list.map(key))):null;
const median=values=>{
  const sorted=values.slice().sort((a,b)=>a-b),i=Math.floor(sorted.length/2);
  return !sorted.length?null:round(sorted.length%2?sorted[i]:(sorted[i-1]+sorted[i])/2);
};
const summary={
  reference:{trials:pen.length,qualified:certified.length,priorCases:unresolved.length,
    byVisibility:Object.fromEntries(['target','other-only','no-board'].map(k=>[k,certified.filter(r=>r.visibility===k).length])),
    worstAbsolutePan:peak(certified,r=>Math.max(...r.models.inspector.pan.map(Math.abs))),
    worstZoomPercent:peak(certified,r=>100*Math.abs(r.models.inspector.zoom)),
    worstRepeatedLanding:peak(certified,r=>Math.max(r.entryRepeat,r.exitRepeat)),
    medianAbsolutePanByModel:Object.fromEntries(['inspector','center','chrome-mid','full-width','keep'].map(mode=>[
      mode,[0,1].map(axis=>median(certified.map(r=>Math.abs(r.models[mode].pan[axis])))),
    ]))},
  product:Object.fromEntries(['base','fixed','reduced','saved','reopened'].map(kind=>{
    const data=rows.filter(r=>r.lane.startsWith(kind+'-'));
    return [kind,{trials:data.length,qualified:data.filter(r=>r.qualified).length,hidden:data.filter(r=>r.visibility!=='target').length,
      worstAbsolutePan:peak(data.filter(r=>r.qualified),r=>Math.max(...r.models.inspector.pan.map(Math.abs)))}];
  })),
  cases:rows,
};

if(process.argv.includes('--compact')) {
  const fixed=rows.filter(r=>r.lane.startsWith('fixed-'));
  const base=rows.filter(r=>r.lane.startsWith('base-'));
  const pairs=base.map(a=>[a,fixed.find(b=>b.key===a.key&&b.lane===a.lane.replace(/^base-/,'fixed-'))])
    .filter(([a,b])=>a.qualified&&b?.qualified);
  const byVisibility=data=>Object.fromEntries(['target','other-only','no-board'].map(k=>
    [k,data.filter(r=>r.visibility===k).length]));
  const compare={
    sharedLaunches:pairs.length,
    sameSlide:pairs.filter(([a,b])=>a.shown===b.shown).length,
    worstPrelaunchPanDifference:peak(pairs,([a,b])=>Math.max(...a.entry.pan.map((n,i)=>Math.abs(n-b.entry.pan[i])))),
    baseline:byVisibility(base),candidate:byVisibility(fixed),
  };
  const reduced=rows.filter(r=>r.lane.startsWith('reduced-'));
  const reduction=await Promise.all(reduced.map(async r=>{
    const a=await read(r.lane,`${r.key}.json`);
    return {lane:r.lane,launchSubmits:a.entry.submits,returnSubmits:a.exit.submits};
  }));
  const motion=[];
  if(dirs.includes('r15-play'))for(const i of [1,2,3]) {
    for(const phase of ['a-replay','a-to-b','b-settled','b-to-a','closed-idle']) {
      const {trace}=await read('r15-play',`trial-${i}`,`${phase}.json`);
      const stamps=trace.submits.map(s=>s.raf?.time);
      assert(stamps.every(t=>t!==undefined) && new Set(stamps).size===stamps.length);
      motion.push({trial:i,phase,submits:stamps.length,observerRaf:trace.raf.length});
    }
  }
  const brief={reference:summary.reference,product:summary.product,compare,reduction,motion,
    priorCases:unresolved.map(({lane,key,visibility,shown,entry,exit,effectiveInset,models})=>({
      lane,key,visibility,shown,entry,exit,effectiveInset,modelResidual:models.inspector,
    }))};
  console.log(JSON.stringify(brief,null,2));
} else console.log(JSON.stringify(summary,null,2));
