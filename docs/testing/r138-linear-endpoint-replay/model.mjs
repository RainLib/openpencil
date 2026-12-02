// Expectations come from the signed-out Pen Copy packets, not the app under test.
import assert from 'node:assert/strict';
import { json, here, frame, markers as r137Marks, stops, specs, endpoints, predict, delta } from '../r137-linear-box/model.mjs';

export const reference=await json(here('../r138-linear-endpoint-reference/reference.json'));
export const r137Control=(await json(here('integrated-receipts.json'))).artifacts.wasm;
export const board={...frame,id:'r138-board',name:'R138 Endpoint Proof'};
export const markers=r137Marks.map((m,i)=>({...m,id:'r138-mark-'+i,at:i?[124,158]:[0,0]}));
export const witness={...specs[0],id:'r138-path',name:'R138 Editable Path',x:40,y:80};
export const baseline=[[0,0],[68,0]];
export const plan=[['wide',[1100,760,2]],['narrow',[760,760,2]]];
export const path=d=>d.pages[0].children.find(n=>n.id===board.id)?.children.find(n=>n.id===witness.id);
export const primary=d=>path(d)?.fill?.[0];

export function fixture() {
  // Use canonical empty container children from the start. The initial
  // bound snapshot and the first whole-document push must compare exactly.
  const nodes=markers.map(({id,at:[x,y],color})=>({
    type:'rectangle',id,name:id,x,y,width:6,height:6,children:[],fill:[{type:'solid',color}],
  }));
  const {id,name,x,y,width,height,angle,boxGeometry}=witness;
  nodes.push({type:'path',id,name,x,y,width,height,d:'M 0 0 L 68 0 L 68 22 L 0 22 Z',closed:true,
    fill:[{type:'linear_gradient',angle,boxGeometry:structuredClone(boxGeometry),stops:structuredClone(stops)}]});
  return {version:'1.0.0',pages:[{id:'r138-page',name:'Endpoint proof',children:[
    {type:'frame',...board,layout:'none',children:nodes},
  ]}]};
}

const snapSpec=t=>{
  const i=t.grip==='start'?0:1;
  return {tag:t.tag,grip:t.grip,from:baseline[i],to:t.went,landed:t.landed,landing:t.landing,
    landmark:t.edge,side:t.side};
};
const named=(r,tag)=>{
  const t=r.trials.find(n=>n.tag===tag);
  assert(t,`recorded Pen trial ${tag}`);
  return t;
};

export function cases(lane) {
  const {full:r,landmarks:c}=reference[lane];
  const pairs=Object.values(r.brackets).flatMap(s=>{
    const [pair]=s.bracket;
    assert.equal(pair.length,2);
    return pair.map(tag=>named(r,tag));
  });
  const centers=c.trials.filter(t=>t.edge===11&&t.mode==='default');
  const controls=[...r.trials,...c.trials].filter(t=>t.mode==='snap-to-objects-off');
  const shifted=r.trials.filter(t=>t.modifier==='Shift').map(t=>({...snapSpec(t),shift:true}));
  const anchors=['start-r135-free','end-bottom-below-9-r135-free','end-bottom-above-3-r135-near']
    .map(tag=>snapSpec(named(r,tag)));
  const mid=named(r,'white-midpoint'), held=named(r,'escape-and-move');
  return {anchors,edges:pairs.map(snapSpec),centers:centers.map(snapSpec),objectsOff:controls.map(snapSpec),shifted,
    midpoint:{...snapSpec(mid),from:mid.from},escape:{...snapSpec(held),to:held.to,afterEscape:held.afterEscape}};
}

export function placement([[x1,y1],[x2,y2]]) {
  const [ax,ay]=[x1/witness.width,y1/witness.height];
  const [bx,by]=[x2/witness.width,y2/witness.height];
  return {
    angle:Math.atan2(bx-ax,ay-by)*180/Math.PI,
    boxGeometry:{center:[(ax+bx)/2,(ay+by)/2],length:Math.hypot(bx-ax,by-ay)},
  };
}

export function checkFill(fill,expected) {
  const {angle,boxGeometry:b}=placement(expected);
  assert.equal(fill?.type,'linear_gradient');
  assert.deepEqual(fill.stops,stops);
  assert(Math.abs(fill.angle-angle)<1e-9,`operator f64 angle ${fill.angle}, expected ${angle}`);
  assert.equal(fill.boxGeometry?.center?.length,2);
  for (let i=0;i<2;i++) assert(Math.abs(fill.boxGeometry.center[i]-b.center[i])<1e-10,
    `normalized center ${fill.boxGeometry.center}, expected ${b.center}`);
  assert(Math.abs(fill.boxGeometry.length-b.length)<1e-10,`normalized length ${fill.boxGeometry.length}, expected ${b.length}`);
  const actual=endpoints({...witness,...fill},'physical');
  for(let j=0;j<2;j++)for(let i=0;i<2;i++)
    assert(Math.abs(actual[j][i]-expected[j][i])<1e-7,`endpoint ${j} at ${actual[j]}, expected ${expected[j]}`);
  return actual;
}

export function checkDocument(actual,initial,expected) {
  const fill=primary(actual), before=primary(initial);
  assert(fill&&before,'original editable Path and first fill retained');
  const {angle,boxGeometry,...rest}=fill;
  const {angle:a,boxGeometry:b,...base}=before;
  assert.deepEqual(rest,base,'no stop or non-placement fill changes');
  const next=structuredClone(actual);
  path(next).fill[0]=structuredClone(before);
  assert.deepEqual(next,initial,'no node, sibling or other document changes');
  return {fill,segment:checkFill(fill,expected)};
}

// File Save writes editor UI metadata that the managed document readback
// omits. Strip only that envelope for storage vs authored-content equality.
export function checkSaved(actual,initial,expected) {
  const {editorMeta,...content}=actual;
  const {editorMeta:before,...baselineContent}=initial;
  assert.equal(editorMeta?.activePageIndex??0,0,'same single page on disk');
  assert.equal(editorMeta?.preserveAuthoredGeometry??false,before?.preserveAuthoredGeometry??false);
  return checkDocument(content,baselineContent,expected);
}

const points=[17,24,30,36,42,48,55].flatMap(x=>[5,8,11,14,17].map(y=>[x,y]));
const distance=(p,a,b)=>{
  const d=b.map((v,i)=>v-a[i]);
  const t=Math.min(1,Math.max(0,d.reduce((s,v,i)=>s+v*(p[i]-a[i]),0)/Math.hypot(...d)**2));
  return Math.hypot(...p.map((v,i)=>v-a[i]-d[i]*t));
};
function clearOfGuide(point,segment) {
  const [a,b]=segment;
  const [dx,dy]=b.map((v,i)=>v-a[i]);
  const normal=[-dy,dx].map(v=>18*v/Math.hypot(dx,dy));
  const colors=segment.map(p=>p.map((v,i)=>v+normal[i]));
  return distance(point,a,b)>3
    && segment.every((p,i)=>Math.hypot(...point.map((v,j)=>v-p[j]))>14
      && Math.hypot(...point.map((v,j)=>v-colors[i][j]))>14
      && distance(point,p,colors[i])>3);
}

// origin is the measured Path origin in DEVICE coordinates, before rounding a
// sampled pixel. R137's oracle uses the device pixel's centre, not the pointer.
export function paint(image,origin,dpr,expected,overlay) {
  const model={...witness,...placement(expected)};
  const original={...witness,...placement(baseline)};
  const samples=points.flatMap(at=>{
    const screen=at.map((v,i)=>Math.round(origin[i]+v*dpr));
    const local=screen.map((v,i)=>(v-origin[i])/dpr);
    if(overlay&&!clearOfGuide(local.map(v=>v+.5/dpr),expected))return [];
    assert(screen[0]>=0&&screen[0]<image.width&&screen[1]>=0&&screen[1]<image.height);
    const actual=[...image.pixel(...screen)].slice(0,3);
    return [{at,screen,centerLocal:local.map(v=>v+.5/dpr),actual,
      expected:predict(model,local,dpr),baseline:predict(original,local,dpr),
      physical:predict(model,local,dpr,'physical')}];
  });
  assert(samples.length>=9,'enough actual Path pixels outside the guide and its knobs');
  return {samples,maxError:Math.max(...samples.map(p=>delta(p.actual,p.expected))),
    baselineGap:Math.max(...samples.map(p=>delta(p.actual,p.baseline))),
    physicalGap:Math.max(...samples.map(p=>delta(p.actual,p.physical)))};
}
