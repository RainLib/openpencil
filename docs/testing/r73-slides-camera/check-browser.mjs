#!/usr/bin/env node
// Independent screenshot endpoints plus sampled CanvasKit draw geometry.
// The last three fills are the three known sidebar thumbnails, not the canvas.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';

const [dir,...only]=process.argv.slice(2);
assert(dir,'Usage: check-browser.mjs /replay-root [lanes...]');
const root=resolve(dir);
const read=async(p)=>JSON.parse(await readFile(join(root,p,'complete.json')));
const cases=['original-wide','original-narrow','portrait-holdout'];
const edge=(a,b)=>a&&b?Math.max(...a.map((v,i)=>Math.abs(v-b[i]))):Infinity;
const clip=([l,t,r,b],m)=>m?[Math.max(l,m.left),Math.max(t,m.top),Math.min(r,m.right),Math.min(b,m.bottom)]:[l,t,r,b];
const round=n=>Math.round(n*1000)/1000;
const rawBox=(t,name,id)=>t.phases[name].plates[id]?.bounds;
function fitted(t,id,reserved) {
  const [w,h]=t.view,[,,bw,bh]=t.spec.boards[id],r=w-(reserved?229:0);
  const z=Math.min((r-438-80)/bw,(h-196)/bh),cx=(438+r)/2,cy=h/2;
  return [cx-bw*z/2,cy-bh*z/2,cx+bw*z/2,cy+bh*z/2];
}
function strokeError(t,name,id,reserved) {return edge(rawBox(t,name,id),fitted(t,id,reserved));}
function apertureError(t,name,reference,id) {
  const p=t.phases[reference];
  const next=rawBox(t,name,id),old=rawBox(t,reference,id);
  return next&&old?edge(clip(next,p.mask),clip(old,p.mask)):Infinity;
}
function motion(t,segment) {
  const proof=t.measures.controls[segment],dpr=t.view[2];
  const {submits,events}=proof.raw;
  const release=events.find(e=>e.type==='mouseup');
  const key=events.find(e=>e.type==='keydown'&&e.key==='Escape');
  const aperture=t.phases[segment+'-before']?.mask;
  assert.equal(proof.frames.length,submits.length);
  assert(submits.every(f=>f.raf)&&new Set(submits.map(f=>f.raf.time)).size===submits.length);
  const rows=proof.frames.flatMap((f,i)=>{
    const tail=f.fills.slice(-3).map(e=>e.id).join('');
    assert.equal(tail,'ACB',segment+' sidebar color-matched suffix');
    const main=f.fills.slice(0,-3);
    if(!main.length)return [];
    const pose=main[0].pose.map(n=>n/dpr);
    assert(main.every(x=>edge(x.pose.map(n=>n/dpr),pose)<.01),segment+' shared stage transform');
    const blue=main.find(x=>x.id==='C');
    const box=blue?.rect.map(n=>n/dpr);
    const cBox=box?clip([box[0],box[1],box[0]+box[2],box[1]+box[3]],aperture):null;
    return [{pose,cBox,at:submits[i].begin,ms:release?round(submits[i].begin-release.entry):null}];
  }).filter(x=>x.ms===null||x.ms>=0);
  assert(rows.length>0,segment+' actual main canvas draws');
  const distinct=[rows[0]];
  for(const r of rows.slice(1))if(edge(r.pose,distinct.at(-1).pose)>.001)distinct.push(r);
  const z0=rows[0].pose[0],z1=rows.at(-1).pose[0];
  const zoomCrossings=Math.abs(z1-z0)<.002?null:[.25,.5,.75,.9].map(progress=>({
    progress,ms:rows.find(r=>(r.pose[0]-z0)/(z1-z0)>=progress)?.ms??null,
  }));
  const start=rows[0].cBox,end=rows.at(-1).cBox;
  // Comparable scale in CSS pixels, but this is the submitted fill
  // clipped to the initial mask, not a hardware presentation timestamp.
  const blueEdge3=start&&end&&edge(start,end)>=3?{
    first:rows.find(r=>r.cBox&&edge(r.cBox,start)>=3)?.ms??null,
    nearEnd:rows.find(r=>r.cBox&&edge(r.cBox,end)<=3)?.ms??null,
  }:null;
  return {submits:submits.length,stageSamples:rows.length,distinct:distinct.length,
    first:rows[0],firstMovement:distinct[1]??null,end:rows.at(-1),events,
    keyAfterMs:key&&release?round(key.entry-release.entry):null,zoomCrossings,blueEdge3,rows};
}

const data=[];
for(const lane of only.length?only:cases) {
  const pen=await read('pen-'+lane),before=await read('before-'+lane),after=await read('after-'+lane);
  assert.deepEqual(pen.view,after.view);
  assert.deepEqual(before.view,after.view);
  assert.equal(after.measures.version,1);
  const summary={lane,view:after.view,compares:[]};
  if(lane.startsWith('original')) {
    for(const t of [before,after])assert.deepEqual(t.measures.controls.pdf.boxes,[[0,0,500,260]]);
    const pdf=prefix=>readFile(join(root,prefix+'-'+lane,'selected.pdf'));
    const [a,b]=await Promise.all([pdf('after'),pdf('before')]);
    assert(a.equals(b),lane+' selected-slide PDF unchanged byte for byte');
    summary.selectedPdfSha256=createHash('sha256').update(a).digest('hex');
  }
  const targets={
    'same-1':['C',true],'same-2':['C',true],'switch-a':['A',true],'switch-b':['B',true],
    'same-escape':['C',false],'switch-escape-A':['A',false],'switch-escape-B':['B',false],
    'collapsed-same':['C',true],'collapsed-escape':['C',false],
    'reduced-same':['C',true],'reduced-escape':['C',true],'live-reduce':['C',true],
  };
  for(const [tag,[id,reserved]] of Object.entries(targets)) {
    const b=motion(before,tag),a=motion(after,tag);
    const lens=strokeError(after,tag+'-after',id,reserved);
    assert(lens<=2,JSON.stringify({lane,tag,lens,actual:rawBox(after,tag+'-after',id)}));
    if(['same-1','same-2','switch-a','switch-b','collapsed-same','same-escape'].includes(tag))assert(a.distinct>=5);
    if(['reduced-same','reduced-escape'].includes(tag))assert(a.distinct===1);
    summary.compares.push({tag,board:id,expectedFit:reserved?'R69':'unreserved',error:lens,before:b,after:a});
  }
  for(const tag of ['early-a','early-b','identical-escape']) {
    const b=motion(before,tag),a=motion(after,tag);
    assert(a.distinct===1,tag+' must not publish camera movement');
    const last=tag==='identical-escape'?'identical-before':tag+'-before';
    assert(apertureError(after,tag+'-after',last,'C')<=2,tag+' retains the old composition');
    summary.compares.push({tag,board:'C',expectedFit:'keep',before:b,after:a});
  }
  for(const tag of ['pan-interrupt','zoom-interrupt']) {
    const b=motion(before,tag),a=motion(after,tag);
    const lastWheel=a.events.findLast(e=>e.type==='wheel');
    assert(lastWheel);
    const first=a.rows.find(r=>r.at>=lastWheel.entry);
    assert(first&&a.rows.filter(r=>r.at>=lastWheel.entry).every(r=>edge(r.pose,first.pose)<.005));
    summary.compares.push({tag,expectedFit:'manual-wins',before:b,after:a});
  }
  summary.checked=after.measures.checked;
  data.push(summary);
}
console.log('[\n'+data.map(d=>'  '+JSON.stringify(d)).join(',\n')+'\n]');
