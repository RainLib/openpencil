#!/usr/bin/env node
// Compare normalized camera motion at the same compositor clock and input edge.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';

const [path,...sizes]=process.argv.slice(2);
assert(path,'Usage: node analyze.mjs CAPTURE_ROOT [wide narrow portrait]');
const root=resolve(path), lanes=sizes.length?sizes:['wide','narrow','portrait'];
const read=(side,lane)=>readFile(join(root,`${side}-${lane}`,'paired-optics.json'),'utf8').then(JSON.parse);
const exclusions=await readFile(join(root,'occlusions.json'),'utf8').then(JSON.parse).catch(error=>{
  if(error.code==='ENOENT')return [];
  throw error;
});
const round=(v,p=1000)=>Math.round(v*p)/p;
const clamp=x=>Math.min(1,Math.max(0,x));
const mean=a=>a.reduce((s,x)=>s+x,0)/a.length;
const rms=a=>Math.sqrt(mean(a.map(x=>x*x)));
const median=a=>{const s=[...a].sort((x,y)=>x-y), i=(s.length-1)/2;return (s[Math.floor(i)]+s[Math.ceil(i)])/2;};
const dots=(a,b)=>a.reduce((s,x,i)=>s+x*b[i],0);
const ease=(at,on,duration,power)=>1-(1-clamp((at-on)/duration))**power;
const poseError=(film,still)=>round(Math.max(...film.map((v,i)=>Math.abs(v-still[i]))));

function caseData(raw,view){
  const pressedAt=round(raw.press.at-raw.release.at);
  const frames=raw.frames.filter(f=>f.bounds).sort((a,b)=>a.at-b.at);
  const startFrame=frames.findLast(f=>f.at<pressedAt&&poseError(f.bounds,raw.source)<=3.5);
  const start=startFrame?.bounds;
  const end=frames.at(-1)?.bounds;
  assert(start&&end&&frames.length>=5,`${raw.tag} contains movement and endpoints`);
  // Do not accept a partly moved frame as the pre-input origin, even if its
  // compositor timestamp happens to precede the renderer's mouseup event.
  const endMismatch=poseError(end,raw.destination);
  assert(endMismatch<=3.5,`${raw.tag} captures destination viewport bounds ${endMismatch}`);
  assert(Math.min(start[1],end[1])>56&&Math.max(start[3],end[3])<view[1]-6,`${raw.tag} avoids vertical clip`);
  const delta=end.map((v,i)=>v-start[i]), length=Math.sqrt(dots(delta,delta));
  assert(length>=8,`${raw.tag} moves enough to resolve timing`);
  const samples=frames.filter(f=>f.at>=startFrame.at).map(({at,bounds})=>{
    const v=bounds.map((x,i)=>x-start[i]);
    const p=dots(v,delta)/(length*length);
    const offAxis=rms(v.map((x,i)=>x-p*delta[i]));
    return {at,p,offAxis};
  });
  const first=samples.find(f=>f.p>=3/length)?.at;
  const threshold=[.25,.5,.75,.9].map(q=>{
    const i=samples.findIndex(s=>s.p>=q);
    assert(i>0);
    const [a,b]=samples.slice(i-1,i+1);
    return round(a.at+(q-a.p)*(b.at-a.at)/(b.p-a.p));
  });
  return {tag:raw.tag,pressedAt,endMismatch,length,samples,threshold,first,
    endpoint:raw.destination,source:raw.source};
}

function fit(data,sets){
  const rows=data.flatMap(c=>c.samples.filter(({at})=>at>=-35&&at<=310));
  return sets.map(power=>{
    let best;
    for(let onset=-35;onset<=60;onset+=1)for(let duration=100;duration<=340;duration+=1){
      const error=mean(rows.map(({at,p})=>(p-ease(at,onset,duration,power))**2));
      if(!best||error<best.error)best={onset,duration,power,error};
    }
    return {...best,rms:round(Math.sqrt(best.error),10000)};
  });
}

function estimate(samples,at){
  const i=samples.findIndex(m=>m.at>=at);
  if(i===0)return samples[0].p;
  if(i===-1)return samples.at(-1).p;
  const [a,b]=samples.slice(i-1,i+1);
  return a.p+(b.p-a.p)*(at-a.at)/(b.at-a.at);
}

function compare(pen,other){
  assert.equal(pen.length,other.length);
  const pairs=pen.map((p,i)=>{
    const q=other[i];
    assert.equal(p.tag,q.tag);
    const pose=key=>poseError(p[key],q[key]);
    const timeGrid=Array.from({length:24},(_,i)=>10+i*10);
    const differences=timeGrid.map(t=>estimate(q.samples,t)-estimate(p.samples,t));
    return {tag:p.tag,startError:pose('source'),endError:pose('endpoint'),
      press:[p.pressedAt,q.pressedAt],first:[p.first,q.first],
      penMs:p.threshold,otherMs:q.threshold,rms:round(rms(differences),10000),
      maxProfileDelta:round(Math.max(...differences.map(Math.abs)))};
  });
  function band(seed){
    const cases=pairs.filter(cur=>cur.tag.startsWith(seed));
    assert(cases.length>=2,`at least two clear ${seed} captures`);
    const group=side=>[0,1,2,3].map(i=>round(median(cases.map(row=>row[side][i]))));
    const reference=group('penMs'), test=group('otherMs');
    return {reference,test,delta:test.map((x,i)=>round(x-reference[i])),medianRms:round(median(cases.map(r=>r.rms)),10000)};
  }
  return {pairs,bands:{near:band('near'),far:band('far')}};
}

function holdCases(receipt){
  return receipt.results.filter(r=>r.hold).map(r=>({
    tag:r.tag,heldMs:round(r.release.at-r.press.at),
    stillMovement:poseError(r.heldBounds,r.source),
    start:r.source,held:r.heldBounds,end:r.destination,
  }));
}

const output=[];
for(const lane of lanes){
  const a=await read('pen',lane), b=await read('before',lane);
  assert.deepEqual(a.view,b.view);
  const excluded=exclusions.filter(r=>r.lane===lane);
  for(const record of excluded){
    const hasTag=receipt=>receipt.results.some(r=>r.tag===record.tag&&!r.hold);
    assert(record.evidence&&record.reason&&hasTag(a)&&hasTag(b),`invalid occlusion ${record.tag}`);
  }
  const motion=receipt=>receipt.results.filter(r=>!r.hold&&!excluded.some(x=>x.tag===r.tag))
    .map(raw=>caseData(raw,receipt.view));
  const pen=motion(a), before=motion(b);
  assert.equal(pen.length,6-excluded.length);
  const holds={pen:holdCases(a),before:holdCases(b)};
  assert.deepEqual(holds.pen.map(r=>r.tag),holds.before.map(r=>r.tag));
  const fitBoth=seq=>fit(seq,[2,3,4,5]).map(({error,...other})=>other);
  const stats={lane,view:a.view,penAsset:a.penAsset,baselineHash:b.hash,
    models:{pen:fitBoth(pen),before:fitBoth(before)},before:compare(pen,before),holds,excluded};
  const after=await read('after',lane).catch(error=>{if(error.code==='ENOENT')return null;throw error;});
  if(after){
    assert.deepEqual(after.view,a.view);
    const cases=motion(after);
    stats.candidateHash=after.hash;
    stats.models.after=fitBoth(cases);
    stats.after=compare(pen,cases);
    stats.holds.after=holdCases(after);
  }
  output.push(stats);
}
console.log(JSON.stringify(output,null,2));
