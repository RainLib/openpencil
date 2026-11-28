#!/usr/bin/env node
// Recompute the hypothesis and the visual residuals from the replay receipts.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';

const [rootArg]=process.argv.slice(2);
assert(rootArg,'Usage: analyze.mjs /replay-root');
const root=resolve(rootArg);
const read=async name=>JSON.parse(await readFile(join(root,name,'complete.json')));
const lanes=['original-wide','original-narrow','portrait-wide','portrait-narrow','portrait-holdout'];
const clicks={
  'first-a':'A','switch-c':'C','same-c':'C','refit-c':'C','switch-b':'B',
  'b-with-hidden-inspector':'B','c-with-hidden-inspector':'C','a-after-esc':'A',
};
const between=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
const center=([l,t,r,b])=>[(l+r)/2,(t+b)/2];
const edges=(c,[ww,hh],z)=>[c[0]-ww*z/2,c[1]-hh*z/2,c[0]+ww*z/2,c[1]+hh*z/2];
const round=x=>Math.round(x*1e4)/1e4;
const bounds=(t,phase,id)=>t.phases[phase].plates[id]?.bounds??null;
const model=(ww,hh,l,r,h)=>{
  const wx=(r-l-80)/ww, hy=(h-196)/hh;
  return {zoom:Math.min(wx,hy),axis:wx<hy?'width':'height',center:[(l+r)/2,h/2],widthOnly:wx};
};
const keys=(t,p)=>Object.keys(t.phases[p].plates).sort();
function comparePose(t,a,b,id) {
  const l=bounds(t,a,id),r=bounds(t,b,id);
  assert(l&&r, t.shape+' '+a+' '+b+' contains '+id);
  return between(l,r);
}

const cases=[];
for(const lane of lanes) {
  const pen=await read('pen-exact-'+lane),before=await read('base-exact-'+lane),after=await read('final-'+lane);
  assert.deepEqual(pen.view,before.view);assert.deepEqual(after.view,before.view);
  const [w,h]=pen.view;
  assert(pen.offline&&pen.inspectorTest.changed);
  const panel=pen.phases['first-a'].panel;
  const l=panel.tools[0]+panel.tools[2]+8,r=panel.inspector[0];
  const clickChecks=[];
  for(const [p,id] of Object.entries(clicks)) {
    const dim=pen.spec.boards[id].slice(2);
    const m=model(...dim,l,r,h);
    const ideal=edges(m.center,dim,m.zoom);
    const p0=bounds(pen,p,id),p1=bounds(after,p,id),base=bounds(before,p,id);
    assert(p0&&p1,lane+' '+p+' shows '+id);
    assert.deepEqual(pen.phases[p].selected,['R48 '+id]);
    assert.deepEqual(after.phases[p].selected,['R48 '+id]);
    assert(between(p0,ideal)<=1.5,JSON.stringify({lane,p,p0,ideal}));
    assert(between(p1,ideal)<=1.5,JSON.stringify({lane,p,p1,ideal}));
    assert(between(p0,p1)<=1.5,JSON.stringify({lane,p,p0,p1}));
    clickChecks.push({
      phase:p,id,axis:m.axis,targetZoom:round(m.zoom),widthOnlyZoom:round(m.widthOnly),
      base:before.phases[p].zoom,pen:pen.phases[p].zoom,after:after.phases[p].zoom,
      penBounds:p0,beforeBounds:base,afterBounds:p1,center:center(p0),
      penFitMaxEdgeError:between(p0,ideal),afterFitMaxEdgeError:between(p1,ideal),
      afterVsPenMaxEdgeError:between(p0,p1),
    });
  }
  for(const t of [pen,before,after]) {
    assert.deepEqual(t.phases['first-a-held'].selected,[]);
    assert.deepEqual(t.phases['c-held'].selected,['R48 A']);
    assert.deepEqual(t.phases['first-a-held'].plates,t.phases['initial-none'].plates);
    assert.deepEqual(t.phases['c-held'].plates,t.phases['first-a'].plates);
    assert(comparePose(t,'pan-c','switch-c','C')>10,'the pointer pan really displaced C');
    assert(comparePose(t,'refit-c','switch-c','C')<=1.5,'same-row click must refit');
    assert(comparePose(t,'inspector-toggle','before-collapse','C')<=1.5,'disclosure must not move the camera');
    assert.deepEqual(keys(t,'play'),['C']);
    assert.deepEqual(keys(t,'panned-play'),['C']);
    assert(comparePose(t,'return-c','before-play','C')<=1.5);
    assert(comparePose(t,'panned-return-c','panned-before-play','C')<=1.5);
    assert.deepEqual(t.phases['return-c'].selected,['R48 C']);
    assert.deepEqual(t.phases['panned-return-c'].selected,['R48 C']);
  }
  assert(between(bounds(before,'play','C'),bounds(after,'play','C'))<=0.5,
    'stage Fit did not change');
  if(lane.startsWith('original')) for(const t of [pen,before,after]) {
    assert.deepEqual(t.pdf.boxes,[[0,0,500,260]]);
  }
  const neighbor=lane.endsWith('narrow')?Object.fromEntries([['pen',pen],['before',before],['after',after]].map(([name,t])=>
    [name,{open:bounds(t,'switch-c','B'),hidden:bounds(t,'c-with-hidden-inspector','B')}])):null;
  if(neighbor) {
    assert(between(neighbor.pen.open,neighbor.after.open)<=1.5);
    assert(between(neighbor.pen.hidden,neighbor.after.hidden)<=1.5);
  }
  cases.push({
    lane,view:pen.view,penPanels:panel,workBand:[l,r],targetCenter:[(l+r)/2,h/2],clickChecks,neighbor,
    return: [pen,before,after].map(t=>({
      stage:t.phases.play.plates.C.bounds,
      stableError:comparePose(t,'return-c','before-play','C'),
      pannedError:comparePose(t,'panned-return-c','panned-before-play','C'),
      priorPanWitness:t.phases['panned-before-play'].plates.C.bounds,
      unrelatedRowEscapeZoom:t.phases['esc-from-row'].zoom,
    })),
    pdf:lane.startsWith('original')?{pen:pen.pdf,before:before.pdf,after:after.pdf}:null,
    chrome:{pen:pen.browser.version.product,before:before.browser.product,after:after.browser.product},
    productInput:{before:before.trusted,after:after.trusted},
  });
}
// One lane per line so the committed summary stays compact. The detailed
// view is jq '.cases[]' or any other JSON viewer.
console.log('{"cases":[\n'+cases.map(c=>'  '+JSON.stringify(c)).join(',\n')+'\n]}');
