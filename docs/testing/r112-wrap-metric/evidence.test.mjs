import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {r112Matrix} from './candidate-specs.mjs';

const receipt=JSON.parse(readFileSync(new URL('observed.json',import.meta.url)));
const pen=id=>receipt.samples.find(s=>s.id===id);
const fixed=(id,w)=>pen(id).fixed.find(s=>s.w===w);
const op=(id,w,phase)=>receipt.baseline.cases.find(s=>s.id===id&&s.w===w&&s.phase===phase);

test('matched warmed advances distinguish shape, optical axis, ink and active paint',()=>{
  assert.deepEqual(receipt.firstLoad.inspector,[138,22]);
  assert.deepEqual(receipt.firstLoad.outlineTag,[137,19]);
  assert.deepEqual(pen('sentence16').auto,[137,19]);
  assert.deepEqual([op('sentence16',null).measure.width,op('sentence16',null).measure.height],[138,19]);
  assert.deepEqual(pen('alignment16').caret,
    [0,8.984375,12.859375,16.734375,26.546875,36,50.015625,59.34375,68.796875,74.03125]);
  assert.equal(pen('alignment16').cssOpsz14,74.03125);
  assert(pen('alignment16').cssOpticalAuto<74);
  assert.equal(pen('alignment16').liveAdvance,73);
  assert.equal(pen('n16').ink[2],8.5);
  assert.equal(pen('n16').caret.at(-1),9.453125);
  assert.equal(pen('av16').shapedAdvance,20.984375);
  assert.equal(pen('av16').hmtx,22.078125);
  assert.equal(pen('office16').shapedAdvance,43.15625);
});

test('the Inspector width is preserved while shaping jumps at the next doc pixel',()=>{
  const token=[['fraction-band16',68,68.01],['go-edge16',38,38.01],['spaced16',94,94.01],
    ['alignment24',103,103.01],['alignment24',111,111.01],['av16',20,20.01],
    ['office16',43,43.01],['alignment-tracked',83,83.01]];
  for(const [id,lo,hi] of token){
    assert.equal(fixed(id,lo).inlineWidth,lo);
    const next=fixed(id,hi);
    assert.equal(next.w,hi);
    assert.equal(next.inlineWidth,lo+1);
    assert.notDeepEqual(next.lines,next.raw,id+' disambiguates snapped versus raw shaping');
  }
  assert.deepEqual(fixed('fraction-band16',68).lines,['alignme','nt']);
  assert.deepEqual(fixed('fraction-band16',68.01).lines,['alignmen','t']);
  assert.deepEqual(fixed('fraction-band16',73.99).lines,['alignmen','t']);
  assert.deepEqual(fixed('fraction-band16',74.01).lines,['alignment']);
  assert.equal(pen('alignment-tracked').caret.at(-1)-pen('alignment16').caret.at(-1),9);
});

test('candidate expectations split only scoped text and preserve the legacy control lines',()=>{
  const expected=(id,w)=>r112Matrix.find(s=>s.id===id).ranges[w];
  assert.deepEqual(expected('sentence16',68),['Text for ','alignme','nt']);
  assert.deepEqual(op('sentence16',68).lines,['Text for ','alignment']);
  assert.equal(op('sentence16',68).measure.height,38);
  for(const [id,w] of [['spaced16',72],['spaced16',92],['hyphen16',88],['another-word16',88]]){
    assert.deepEqual(expected(id,w),op(id,w).lines);
  }
  for(const row of receipt.baseline.cases){
    assert.equal(row.measure.authored.height,null);
    if(row.w!==null)assert.equal(Math.fround(row.measure.authored.width),Math.fround(row.w));
  }
  assert.deepEqual(op('alignment16',74,'after-edit').lines,['alignmen']);
  assert(op('alignment16',74,'after-edit').trusted.includes('alignmen'));
  assert.equal(op('one-cluster16',38.01).widthSource,'fixture');
  assert.equal(op('one-cluster16',38.01).measure.authored.width,38.01);
  if(receipt.baseline.finalWasmSha256===receipt.wasmSha256){
    assert(receipt.baseline.saved.some(row=>row.width===38.01&&row.autoHeight));
  }
});
