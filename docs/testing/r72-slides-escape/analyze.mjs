#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';

const [dir]=process.argv.slice(2);
assert(dir,'Usage: analyze.mjs /replay-root');
const root=resolve(dir);
const read=async path=>JSON.parse(await readFile(join(root,path,'complete.json')));
const lanes=['original-wide','original-narrow','portrait-wide','portrait-narrow','portrait-holdout'];
const round=x=>Math.round(x*100)/100;
const maxEdge=(a,b)=>a&&b?Math.max(...a.map((v,i)=>Math.abs(v-b[i]))):null;
const bounds=(p,id)=>p.plates[id]?.bounds??null;
const clip=([l,t,r,b],mask)=>mask?[Math.max(l,mask.left),Math.max(t,mask.top),Math.min(r,mask.right),Math.min(b,mask.bottom)]:[l,t,r,b];
function commonPose(before,after,id) {
  const a=bounds(before,id), b=bounds(after,id);
  return a&&b?maxEdge(clip(clip(a,before.mask),after.mask),clip(clip(b,before.mask),after.mask)):null;
}
function fit([,,boardW,boardH],left,right,h) {
  const wx=(right-left-80)/boardW,hy=(h-196)/boardH;
  const zoom=Math.min(wx,hy);
  const x=(left+right)/2,y=h/2;
  return {zoom:round(100*zoom),axis:wx<hy?'width':'height',
    bounds:[x-boardW*zoom/2,y-boardH*zoom/2,x+boardW*zoom/2,y+boardH*zoom/2]};
}

const pairs=[
  ...['A','C','B'].flatMap(id=>[[id+'-row',id+'-escape',id],[id+'-escape',id+'-second',id]]),
  ['c-zoomed','c-panned-escape','C'],
  ['c-unselected-panned','c-unselected-escape','C'],
  ['c-collapsed-panned','c-collapsed-escape','C'],
  ['c-name-focus','c-name-escape','C'],
  ['c-canvas-focus','c-canvas-escape','C'],
  ['c-pdf-open','c-pdf-escape','C'],
  ['c-before-play','play-return','C'],
];
const focus=p=>({role:p.focus?.role??null,label:p.focus?.label??null,node:p.focus?.node??null,
  tag:p.focus?.tag??null,id:p.focus?.id??null});
function steady(t) {
  assert(t.measures.wheelChangedZoom&&t.measures.playRestored&&t.measures.pdfMenuClosed);
  return pairs.map(([from,to,id])=>{
    const a=t.phases[from],b=t.phases[to];
    const error=commonPose(a,b,id);
    // The status is an integer percentage. A repeated frame can cross a
    // half-integer rounding boundary without a visible camera change.
    assert(Math.abs(parseFloat(a.zoom)-parseFloat(b.zoom))<=1,
      JSON.stringify({view:t.view,shape:t.shape,from,to,zoom:[a.zoom,b.zoom]}));
    assert(error!==null&&error<=2,JSON.stringify({view:t.view,shape:t.shape,from,to,error}));
    return {from,to,id,zoom:[a.zoom,b.zoom],bounds:[bounds(a,id),bounds(b,id)],commonEdgeError:error,
      selected:[a.selected,b.selected],focus:[focus(a),focus(b)],
      actor:b.actorSelection??null,inspector:[!!a.panel.inspector,!!b.panel.inspector]};
  });
}
function optics(p,before,expect) {
  const actual=bounds(p,expect.id);
  const openError=maxEdge(actual,expect.open.bounds),closedError=maxEdge(actual,expect.closed.bounds);
  const startError=commonPose(before,p,'C');
  const originKept=startError!==null&&startError<=2&&p.zoom===before.zoom;
  const result=openError!==null&&openError<=2?'unreserved-fit':
    closedError!==null&&closedError<=2?'reserved-fit':originKept?'kept-start':'other';
  return {result,openError,closedError,startError,actual};
}
function observations(t,reference) {
  const [w,h]=t.view;
  const rail=reference.panel.tools,inspector=reference.panel.inspector;
  assert(rail&&inspector);
  const left=rail[0]+rail[2]+8, expanded=inspector[0];
  function model(id) {
    const dims=t.spec.boards[id];
    return {id,open:fit(dims,left,w,h),closed:fit(dims,left,expanded,h)};
  }
  function probe(trial) {
    const {id,wait,perturb,i,frames}=trial;
    const tag=trial.tag??'phase-'+i;
    const a=t.phases[tag+'-before'],b=t.phases[tag+'-after'];
    const up=b.events.find(e=>e.kind==='pointerup'&&e.trusted);
    const esc=b.events.find(e=>e.kind==='keydown'&&e.key==='Escape'&&e.trusted);
    assert(up&&esc&&esc.stamp>=up.stamp);
    const expected=model(id);
    const measured=optics(b,a,expected);
    let previous='';
    const changes=frames.flatMap(f=>{
      const key=JSON.stringify([f.zoom,f.selected,f.focus]);
      if(previous===key)return [];
      previous=key;
      return [{afterRelease:round(f.at-up.at),zoom:f.zoom,selected:f.selected,focus:f.focus}];
    });
    return {id,tag,wait,perturb,before:a.zoom,after:b.zoom,gap:round(esc.stamp-up.stamp),
      eventClockGap:round(esc.at-up.at),snapshotsBeforeKey:frames.filter(f=>f.at>=up.at&&f.at<esc.at).length,
      expected,selected:b.selected,focus:focus(b),inspectorBefore:!!a.panel.inspector,
      ...measured,changes};
  }
  return {band:[left,expanded,w],replays:t.measures.trials.map(probe)};
}

const cases=[];
for(const lane of lanes) {
  const pen=await read('pen-'+lane),product=await read('product-'+lane);
  assert.deepEqual(pen.view,product.view);
  assert(pen.offline);
  assert.deepEqual(product.measures.version,[1,1]);
  if(lane.startsWith('original')) {
    assert.deepEqual(pen.measures.pdf.boxes,[[0,0,500,260]]);
    assert.deepEqual(product.measures.pdf.boxes,[[0,0,500,260]]);
  }
  const ref=pen.phases['C-row'];
  const p=observations(pen,ref),o=observations(product,ref);
  assert.deepEqual(o.band,p.band);
  const prior=pen.phases['play-return'],candidate=pen.phases['immediate-after-play-escape'];
  cases.push({lane,view:pen.view,band:p.band,penSteady:steady(pen),productSteady:steady(product),
    pen:p.replays,product:o.replays,
    afterPlay:{pen:{before:prior.zoom,after:candidate.zoom,afterBounds:bounds(candidate,'C')},
      product:{before:product.phases['play-return'].zoom,after:product.phases['immediate-after-play-escape'].zoom,
        afterBounds:bounds(product.phases['immediate-after-play-escape'],'C')}},
    arrow:{penFocus:focus(pen.phases['c-arrow']),penSelected:pen.phases['c-arrow'].selected,
      productFocus:focus(product.phases['c-arrow']),productSelected:product.phases['c-arrow'].selected},
  });
}
const sweeps=[];
for(const size of ['wide','narrow']) {
  const data=await read('sweep-original-'+size);
  const reference=(await read('pen-original-'+size)).phases['C-row'];
  sweeps.push({size,view:data.view,...observations(data,reference),films:data.measures.films.map(f=>f.frames)});
}
const format=(name,rows)=>JSON.stringify(name)+':[\n'+rows.map(r=>'  '+JSON.stringify(r)).join(',\n')+'\n]';
console.log('{'+format('cases',cases)+',\n'+format('sweeps',sweeps)+'}');
