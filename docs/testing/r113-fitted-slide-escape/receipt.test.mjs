import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';

const source=process.env.R113_ANALYSIS??new URL('evidence/analysis.json',import.meta.url);
const lanes=JSON.parse(await readFile(source,'utf8'));
const lane=name=>{
  const result=lanes.find(l=>l.name===name);
  assert(result,name+' measured');
  return result;
};
const matches=(l,kind,outcome,filter=()=>true)=>l.trials.filter(t=>
  t.kind===kind&&t.outcome===outcome&&filter(t));
const edgeGap=(a,b)=>Math.max(...a.map((x,i)=>Math.abs(x-b[i])));

for(const size of ['wide','narrow']) {
  test(size+' trusted click distinguishes fitted reselect from ordinary clear and card switch',()=>{
    const pen=lane('pen-'+size);
    const baseline=lane('product-'+size);
    assert.equal(pen.wasm,null);
    assert.match(baseline.wasm,/^[0-9a-f]{64}$/);
    assert.equal(matches(pen,'rest','kept',t=>t.elapsed>400).length,2);
    assert.equal(matches(pen,'same-alone','kept',t=>t.sharedEdgeDelta===0).length,2);
    assert.equal(matches(pen,'same','reveal-c',t=>t.elapsed<4).length,2);
    assert(matches(pen,'same','reveal-c',t=>t.elapsed>20&&t.elapsed<160).length>=4);
    assert(matches(pen,'same','kept',t=>t.elapsed>300).length>=4);

    const [rest]=matches(pen,'rest','kept');
    const [immediate]=matches(pen,'same','reveal-c',t=>t.elapsed<4);
    const [panned]=matches(pen,'refit','reveal-c',t=>t.elapsed>80);
    assert.equal(edgeGap(rest.before,immediate.before),0);
    assert(edgeGap(panned.before,immediate.before)>15);
    assert.equal(edgeGap(panned.after,immediate.after),0);
    assert(immediate.after[2]-rest.after[2]>225);
    assert.equal(matches(pen,'switch','kept',t=>t.elapsed<6).length,2);
    assert.equal(matches(pen,'switch','reveal-b',t=>t.elapsed>80).length,2);

    assert.equal(matches(baseline,'same','kept').length,10);
    assert.equal(matches(baseline,'switch','kept').length,1);
    assert.equal(matches(baseline,'switch','reveal-b').length,1);
    assert.equal(matches(baseline,'refit','reveal-c').length,2);
  });

  test(size+' equal-pose phase is invisible before Escape in independent film',()=>{
    const filmed=lane('pen-film-'+size);
    const [alone]=matches(filmed,'same-alone','kept');
    const [later]=matches(filmed,'same','reveal-c',t=>t.elapsed>80&&t.elapsed<160);
    assert(alone.film.frames.filter(f=>f.c).length>1);
    assert(alone.film.preEscapeMaxGap<=2);
    assert(later.film.frames.some(f=>f.ms>=0&&f.ms<later.elapsed&&f.c));
    assert(later.film.preEscapeMaxGap<=2);
    assert(later.film.firstMotionAfterEscapeMs>later.elapsed);
    assert(later.film.firstNearFinalMs>=later.film.firstMotionAfterEscapeMs);
  });

  test(size+' elapsed time alone does not separate the measured boundary',()=>{
    const scans=lanes.filter(l=>l.name.startsWith('pen-')&&l.name.endsWith('-'+size)&&
      ['boundary','fine'].includes(l.profile));
    const same=scans.flatMap(l=>l.trials).filter(t=>t.kind==='same'&&t.occlusions.length===0&&
      t.nonOverlappingToasts===0);
    const revealed=same.filter(t=>t.outcome==='reveal-c');
    const kept=same.filter(t=>t.outcome==='kept');
    assert(kept.some(k=>revealed.some(r=>k.elapsed<r.elapsed&&k.listenerElapsed<r.listenerElapsed)),
      'a retained fit precedes a reveal on both measured clocks, without a toast');
  });
}
