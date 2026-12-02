#!/usr/bin/env node
// Recompute the evidence from the captured Chrome compositor pixels.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {basename,join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [mode,...dirs]=process.argv.slice(2);
assert(['baseline','candidate'].includes(mode)&&dirs.length,
  'Usage: measure.mjs baseline|candidate /one-capture-dir [/other-capture-dir ...]');
const near=(a,b)=>a.every((c,i)=>Math.abs(c-b[i])<=1);
const withStroke=phase=>phase.stroke.width>240;
const report={};
for(const dir of dirs){
  const r=JSON.parse(await readFile(join(dir,'reorder.json')));
  const [,,dpr]=r.view;
  const rects=r.phases.before.rows.map(row=>row.rect);
  assert.equal(rects.length,3);
  async function visual(tag){
    const {pixel}=screenPng(await readFile(join(dir,tag+'.png')));
    const rgb=(x,y)=>[...pixel(Math.round(x*dpr),Math.round(y*dpr))];
    const centers=rects.map(([l,t,r,b])=>rgb((l+r)/2,(t+b)/2));
    const edges=rects.map(([,t,r,b])=>rgb(r-14,(t+b)/2));
    let width=0,y=null;
    for(let v=Math.floor((rects[0][1]-8)*dpr);v<(rects[2][3]+8)*dpr;v++){
      let run=0;
      for(let x=Math.floor(rects[0][0]*dpr);x<rects[0][2]*dpr;x++){
        const [a,b,c]=pixel(x,v);
        run=a===59&&b===130&&c===246?run+1:0;
        if(run>width){width=run;y=v/dpr;}
      }
    }
    const phase=r.phases[tag];
    return {order:phase.rows.map(e=>e.name.at(-1)).join(''),
      selected:phase.rows.filter(e=>e.selected==='true').map(e=>e.name.at(-1)).join(''),
      centers,edges,stroke:{width:width/dpr,y}};
  }
  const tags=['before','pressed','between','held','released','settled','undo','outside-held','escape-held','same-slot-held',
    'number-held','number-settled','edge-held','edge-settled','selected-held','selected-settled','return'];
  const phases={};
  for(const tag of tags)if(r.phases[tag])phases[tag]=await visual(tag);
  const {before,held,released,settled}=phases;
  const pen=!r.metadata.online;
  const pressOrder=before.order;
  assert.equal(pressOrder,'ACB');
  assert.equal(held.order,pressOrder,'held order on the semantic surface');
  if(pen){
    assert(!r.reordered&&settled.order==='ACB'&&!withStroke(held));
    assert(held.centers.every((p,i)=>near(p,before.centers[i])));
    for(const lane of ['number','edge','selected']){
      assert.equal(phases[lane+'-settled'].order,'ACB');
      assert(!withStroke(phases[lane+'-held']));
    }
  }else{
    assert(r.reordered&&settled.order==='CAB');
    assert(withStroke(held)&&!withStroke(settled));
    assert(near(settled.centers[1],before.centers[0]));
    assert(near(settled.centers[0],before.centers[1]));
    if(mode==='candidate'){
      assert(near(held.centers[0],before.centers[1]),'C is already above the landing');
      assert(near(held.edges[0],before.edges[1]),'C keeps its selected surface in the projected slot');
      assert(held.centers[1][0]<settled.centers[1][0]-10,'A stays ghosted in the destination slot while held');
      assert(held.stroke.y<rects[1][1],'the insertion cue tops the projected destination');
      assert(!withStroke(phases['outside-held'])&&!withStroke(phases['escape-held'])&&!withStroke(phases['same-slot-held']));
      for(const outcome of Object.values(r.cancellations))assert(outcome.actorUnchanged&&outcome.selected.join('')==='R48 C');
      if(r.metadata.reduced&&!withStroke(released)&&near(released.centers[0],settled.centers[0])){
        assert(near(released.centers[1],settled.centers[1]),'a reduced-motion committed frame is already solid');
      }
      if(!r.metadata.reduced&&r.phases.released.captureMs[1]<80&&!withStroke(released)
          &&near(released.centers[0],settled.centers[0])){
        assert(released.centers[1][0]<settled.centers[1][0]-5,'an early committed frame still carries the landing tint');
      }
    }else{
      assert(near(held.centers[1],before.centers[1]),'baseline C stays at its old slot');
      assert(held.centers[0][0]<before.centers[0][0]-10,'baseline fades only the source');
    }
  }
  const trusted=[...r.phases.between.events,...r.phases.held.events]
    .filter(e=>e[0]==='mousemove'&&e[1]&&e[4]===1).length;
  assert.equal(trusted,8);
  report[basename(dir)]={view:r.view,browser:r.chrome,...r.metadata,
    ...(!pen?JSON.parse(await readFile(join(dir,'bundle.json'))):{}),reordered:r.reordered,
    initialRows:rects,heldButtonsOneMoves:trusted,cancellations:r.cancellations,
    stageVisibleEditorRows:r.phases['on-stage']?.rows.length,
    earlyCaptureBracketMs:r.phases.released.captureMs.map(Math.round),phases};
}
console.log(JSON.stringify(report,null,2));
