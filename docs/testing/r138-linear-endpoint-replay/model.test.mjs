import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { predict } from '../r137-linear-box/model.mjs';
import { baseline, cases, checkDocument, checkFill, checkSaved, fixture, paint, path, placement, primary, reference, witness } from './model.mjs';
import { whiteGrips } from './session.mjs';

test('both reference lanes supply both grips, both sides, and both actual sides of the 5 CSS px threshold',()=>{
  const wide=cases('wide');
  assert.deepEqual(cases('narrow'),wide);
  assert.equal(wide.edges.length,16);
  assert.equal(wide.centers.length,8);
  for(const t of [...wide.edges,...wide.centers]) {
    const i=t.grip==='start'?0:1;
    assert.deepEqual(t.landed[1-i],baseline[1-i]);
    assert.equal(t.landed[i][0],t.to[0]);
    assert.equal(Math.abs(t.to[1]-t.landed[i][1]),t.landing==='edge'?4.75:0);
    assert.equal(Math.abs(t.to[1]-t.landmark),t.landing==='edge'?4.75:5);
  }
  assert.equal(wide.objectsOff.length,7);
  for(const t of wide.objectsOff)assert.deepEqual(t.landed[t.grip==='start'?0:1],t.to);
  assert.deepEqual(wide.shifted.map(t=>[t.to[1],t.landed[1][1],t.shift]),
    [[19,22,true],[31,31,true],[3,0,true]]);
  assert.deepEqual(wide.escape.landed,[[-17,-15],[68,0]]);
  assert.deepEqual(wide.escape.afterEscape,[-30,-25]);
  assert.deepEqual(wide.midpoint.landed,baseline);
});

test('canonical readback rejects rounded angle, moved opposite point, and replaced shape or stops',()=>{
  const initial=fixture(), edited=structuredClone(initial), [normal]=cases('wide').anchors;
  checkFill(primary(initial),baseline);
  Object.assign(primary(edited),placement(normal.landed));
  checkDocument(edited,initial,normal.landed);
  checkSaved({...edited,editorMeta:{activePageIndex:0,preserveAuthoredGeometry:false}},initial,normal.landed);
  const rounded=structuredClone(edited);
  primary(rounded).angle=Math.fround(primary(rounded).angle);
  assert.throws(()=>checkDocument(rounded,initial,normal.landed),/operator f64 angle/);
  const moved=structuredClone(edited);
  primary(moved).boxGeometry.center[0]+=.01;
  assert.throws(()=>checkDocument(moved,initial,normal.landed),/normalized center/);
  const absent=structuredClone(edited);
  delete primary(absent).boxGeometry;
  assert.throws(()=>checkDocument(absent,initial,normal.landed),/undefined/);
  path(edited).x+=1;
  assert.throws(()=>checkDocument(edited,initial,normal.landed),/no node/);
  path(edited).x-=1;
  const siblingAdded=structuredClone(edited);
  siblingAdded.pages[0].children[0].children[0].children.push({type:'rectangle',id:'unexpected'});
  assert.throws(()=>checkDocument(siblingAdded,initial,normal.landed),/no node/);
  primary(edited).stops[1].offset=.95;
  assert.throws(()=>checkDocument(edited,initial,normal.landed),/no stop/);
});

test('the DPR2 raster witness ignores overlay sites and rejects a physical-point shader',()=>{
  // Pure oracle test on synthetic pixels with purposely fractional phase,
  // not a substitute app frame or a product result.
  const origin=[38.25,41.5], dpr=2;
  for(const spec of cases('wide').anchors.filter(t=>t.tag.includes('free'))) {
    const shape={...witness,...placement(spec.landed)};
    const fakeImage=projection=>({width:300,height:150,
      pixel:(x,y)=>predict(shape,[(x-origin[0])/dpr,(y-origin[1])/dpr],dpr,projection)});
    const correct=paint(fakeImage('box'),origin,dpr,spec.landed,true);
    const physical=paint(fakeImage('physical'),origin,dpr,spec.landed,true);
    assert.equal(correct.maxError,0);
    assert(correct.samples.length<35,'guide and grips exclude affected pixel sites');
    assert(correct.baselineGap>20&&correct.physicalGap>24,'discriminating raster distances');
    assert(physical.maxError>24);
    assert.equal(correct.samples[0].centerLocal[0]%1,.125);
  }
});

test('the white-grip probe finds both grips in the unscaled Pen ownership crops',async()=>{
  const bytes=await readFile(new URL('../r138-linear-endpoint-reference/ownership.png',import.meta.url));
  const img=screenPng(bytes.toString('base64'));
  const {size,dpr,gap,offset}=reference.meta.tile;
  const origin=offset.map(v=>-v*dpr);
  const crop=(column,row)=>({pixel:(x,y)=>img.pixel(x+column*(size[0]*dpr+gap),y+row*(size[1]*dpr+gap))});
  for(const row of [0,1]) {
    const closed=crop(4,row);
    assert.deepEqual(whiteGrips(closed,closed,origin,dpr),[0,0]);
    for(const [column,shape] of [[0,[[0,0],[86,31]]],[1,[[-17,-15],[68,0]]]])
      assert(whiteGrips(closed,crop(column,row),origin,dpr,shape).every(n=>n>=8));
  }
});
