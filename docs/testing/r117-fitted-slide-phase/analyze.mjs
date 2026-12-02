#!/usr/bin/env node
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {ink} from '../r69-slides-framing/optics.mjs';

const args=process.argv.slice(2);
const capture=args[0]==='--capture';
const file=args[capture?1:0];
assert(file&&args.length===(capture?2:1),'Usage: analyze.mjs --capture REPLAY_ROOT | RECEIPT_JSON');
const read=async p=>JSON.parse(await readFile(p,'utf8'));
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const sizes=['wide','narrow'],modes=['normal','mid','tail'],phases=['front','back'];
const fixture=hash(await readFile(new URL('../r48-deck-fallback/east.op',import.meta.url)));
const r113=await read(new URL('../r113-fitted-slide-escape/evidence/analysis.json',import.meta.url));
const r113Anchors=Object.fromEntries(sizes.map(size=>{
  const lane=r113.find(x=>x.name==='pen-'+size);
  const rest=lane.trials.find(t=>t.tag==='rest-0-0');
  const immediate=lane.trials.find(t=>t.tag==='same-0-0');
  return [size,{fitted:rest.before,kept:rest.after,revealed:immediate.after}];
}));
const close=(a,b,tolerance=1.5)=>a&&b&&Math.max(...a.map((x,i)=>Math.abs(x-b[i])))<=tolerance;
const round=x=>Math.round(x*1000)/1000;
const actions={boundary:['mousedown','mouseup','click','keydown','keyup'],
  immediate:['mousedown','mouseup','click','keydown','keyup'],
  idle:['keydown','keyup'],quiet:['mousedown','mouseup','click']};

async function verifyImages(root) {
  const cache=new Map();
  const lanes=[];
  for(const size of sizes) {
    const dir=join(root,size), lane=await read(join(dir,'r117.json'));
    for(const t of lane.trials) {
      const pairs=await Promise.all(['before','after'].map(async name=>{
        const png=await readFile(join(dir,t.tag+'-'+name+'.png'));
        const meta=t[name];
        assert.equal(hash(png),meta.sha,t.tag+' independent PNG '+name);
        return {png,meta};
      }));
      const [a,b]=pairs.map(p=>p.meta.mask);
      const common={left:Math.max(a.left,b.left),right:Math.min(a.right,b.right),
        top:Math.max(a.top,b.top),bottom:Math.min(a.bottom,b.bottom)};
      const bounds=(png,meta,mask)=>{
        const key=JSON.stringify([meta.sha,mask,lane.view]);
        if(!cache.has(key))cache.set(key,ink(png,lane.view,mask).C?.bounds??null);
        return cache.get(key);
      };
      t.common=pairs.map(({png,meta})=>{
        assert.deepEqual(bounds(png,meta,meta.mask),meta.bounds,t.tag+' measured fill envelope');
        return bounds(png,meta,common);
      });
    }
    lanes.push(lane);
  }
  return {version:1,lanes};
}

function validate({lanes}) {
  assert.deepEqual(lanes.map(l=>l.size),sizes);
  for(const l of lanes) {
    assert(l.offline&&l.fixture===fixture&&l.source&&l.chrome,l.size+' clean scratch source');
    assert.equal(l.trials.length,72,l.size+' complete design');
    assert.equal(new Set(l.trials.map(t=>t.tag)).size,72);
    for(const mode of modes)for(const phase of phases) {
      const group=l.trials.filter(t=>t.mode===mode&&t.phase===phase);
      for(const k of ['quiet','idle','immediate'])assert.equal(group.filter(t=>t.kind===k).length,1);
      for(const ms of [206,211,216])assert.equal(group.filter(t=>t.kind==='boundary'&&t.ms===ms).length,3);
    }
    for(const t of l.trials) {
      assert(t.common?.length===2,t.tag+' independently measured common viewport');
      assert.deepEqual(t.events.map(e=>e[0]),actions[t.kind],t.tag+' trusted sequence');
      assert(t.seed[3]&&t.seed[4]==='R48 C'&&t.events.every(e=>e[3]),t.tag+' trusted C seed/input');
      const mouse=t.events.filter(e=>e[4]==='R48 C'&&e[6]!==null);
      assert.equal(mouse.length,t.kind==='idle'?0:3,t.tag+' actual C card');
      assert(mouse.every(e=>e[6]===mouse[0][6]&&e[7]===mouse[0][7]),t.tag+' no drag');
      const keys=t.events.filter(e=>e[0].startsWith('key'));
      assert(keys.every(e=>e[5]==='Escape'),t.tag+' Escape delivery');
    }
  }
}

function endpoint(t,size) {
  const anchors=r113Anchors[size];
  if(!close(t.before.bounds,anchors.fitted)||t.before.selected.join()!=='R48 C')return 'other';
  if(t.kind==='quiet') {
    return t.after.selected.join()==='R48 C'&&close(...t.common,0)?'kept':'other';
  }
  if(t.after.selected.length)return 'other';
  if(close(t.after.bounds,anchors.kept)&&close(...t.common))return 'kept';
  if(close(t.after.bounds,anchors.revealed))return 'reveal';
  return 'other';
}

const classifiers={
  event:'Escape stamp − mouseup stamp',
  listener:'Escape listener − mouseup listener',
  press:'Escape stamp − mousedown stamp',
  fromFirstStamp:'Escape stamp − first post-click rAF stamp',
  fromFirstCallback:'Escape listener − first post-click callback entry',
  sampledFromMouseup:'Last pre-Escape rAF stamp − mouseup stamp',
  sampledFromMouseupCallback:'Last pre-Escape callback entry − mouseup listener',
  sampledBetweenFrames:'Last pre-Escape rAF stamp − first post-click rAF stamp',
  callbackCount:'Post-click callbacks before the Escape listener',
};

function measure(t,size) {
  const get=kind=>t.events.find(e=>e[0]===kind);
  const down=get('mousedown'),up=get('mouseup'),click=get('click'),esc=get('keydown');
  const anchor=click??t.seed;
  const first=t.frames.find(f=>f[1]>=anchor[2]);
  const previous=t.frames.findLast(f=>f[1]<anchor[2]);
  const last=esc&&t.frames.findLast(f=>f[1]<esc[2]);
  const next=esc&&t.frames.find(f=>f[1]>=esc[2]);
  const frames=t.frames.filter(f=>f[1]>=anchor[2]&&(!esc||f[1]<esc[2]));
  const near=previous&&next?t.frames.filter(f=>f[1]>=previous[1]&&f[1]<=next[1]):t.frames;
  const steps=near.slice(1).map((r,i)=>r[0]-near[i][0]);
  const entries=near.slice(1).map((r,i)=>r[1]-near[i][1]);
  const span=(a,b)=>a!==undefined&&b!==undefined?round(a-b):null;
  const metrics={
    event:span(esc?.[1],up?.[1]),listener:span(esc?.[2],up?.[2]),press:span(esc?.[1],down?.[1]),
    fromFirstStamp:span(esc?.[1],first?.[0]),fromFirstCallback:span(esc?.[2],first?.[1]),
    sampledFromMouseup:span(last?.[0],up?.[1]),sampledFromMouseupCallback:span(last?.[1],up?.[2]),
    sampledBetweenFrames:last&&first&&last[1]>=first[1]?span(last[0],first[0]):null,
    callbackCount:frames.length,
  };
  return {t,size,outcome:endpoint(t,size),metrics,
    upToCallback:span(first?.[1],up?.[2]),afterPrevious:span(up?.[2],previous?.[1]),
    keyToCallback:span(next?.[1],esc?.[2]),delivery:span(esc?.[2],esc?.[1]),
    keyGateLate:span(t.keyGate?.[1],t.keyGate?.[0]),
    idleFromSeed:span(esc?.[1],t.seed[1]),
    largestFrameStep:steps.length?round(Math.max(...steps)):null,
    largestCallbackStep:entries.length?round(Math.max(...entries)):null,
    largestCallbackLag:near.length?round(Math.max(...near.map(f=>f[1]-f[0]))):null,
    hold:span(t.gap?.[2],t.gap?.[1]),
    gapEndToKey:span(esc?.[2],t.gap?.[2])};
}

const sorted=values=>values.filter(x=>x!==null).sort((a,b)=>a-b);
const range=values=>{const x=sorted(values);return x.length?[x[0],x.at(-1)]:null;};
const median=values=>{
  const x=sorted(values);
  return x.length?round((x[Math.floor((x.length-1)/2)]+x[Math.floor(x.length/2)])/2):null;
};
const count=(data,fn)=>data.filter(fn).length;
const outcomes=data=>Object.fromEntries(['kept','reveal','other'].map(o=>[o,count(data,r=>r.outcome===o)]));
const brief=r=>({size:r.size,tag:r.t.tag,outcome:r.outcome,event:r.metrics.event,listener:r.metrics.listener,
  first:r.upToCallback,lastAge:r.metrics.sampledFromMouseup,frames:r.metrics.callbackCount,
  sampledSpan:r.metrics.sampledBetweenFrames,frameStep:r.largestFrameStep,
  entryStep:r.largestCallbackStep,end:r.t.after.bounds});

function score(domain,training,field,tests) {
  // Treat every legal threshold as a separator with reveal on its early side.
  // Including held-out values in the grid enumerates ambiguous training ties,
  // rather than choosing a threshold inside a gap with knowledge of labels.
  const knots=[...new Set(sorted(domain.map(r=>r.metrics[field])))];
  const cuts=knots.map((x,i)=>i===0?x-1:(knots[i-1]+x)/2).concat((knots.at(-1)??0)+1);
  const error=(group,k)=>count(group,r=>r.metrics[field]===null||
    (r.metrics[field]<k?'reveal':'kept')!==r.outcome);
  const ranked=cuts.map(k=>[k,error(training,k)]);
  const best=Math.min(...ranked.map(([,n])=>n));
  const tied=ranked.filter(([,n])=>n===best).map(([k])=>k);
  return {training:best,heldOut:Object.fromEntries(Object.entries(tests).map(([n,g])=>[
    n,range(tied.map(k=>error(g,k))),
  ]))};
}

function paired(data,name) {
  const reference=r=>name==='mid'||name==='tail'?r.t.mode==='normal':r.t.phase==='front';
  const comparison=r=>name==='mid'||name==='tail'?r.t.mode===name:r.t.phase==='back';
  const key=r=>[r.size,r.t.i,r.t.ms,name==='mid'||name==='tail'?r.t.phase:r.t.mode].join(':');
  const index=new Map(data.filter(comparison).map(r=>[key(r),r]));
  const pairs=data.filter(reference).map(r=>[r,index.get(key(r))]);
  assert(pairs.every(([,other])=>other),name+' complete blocked pairs');
  const eligible=pairs.filter(([a,b])=>['event','listener'].every(k=>
    Math.abs(a.metrics[k]-b.metrics[k])<=1.5));
  const flip=(ps,a,b)=>count(ps,([x,y])=>x.outcome===a&&y.outcome===b);
  return {pairs:pairs.length,matchedClocks:eligible.length,
    absoluteEventDifference:median(pairs.map(([a,b])=>Math.abs(a.metrics.event-b.metrics.event))),
    absoluteListenerDifference:median(pairs.map(([a,b])=>Math.abs(a.metrics.listener-b.metrics.listener))),
    keptToReveal:[flip(pairs,'kept','reveal'),flip(eligible,'kept','reveal')],
    revealToKept:[flip(pairs,'reveal','kept'),flip(eligible,'reveal','kept')],
    sameClockExample:eligible.find(([a,b])=>a.outcome!==b.outcome)?.map(brief)??null};
}

function result({lanes}) {
  const all=lanes.flatMap(l=>l.trials.map(t=>measure(t,l.size)));
  const data=all.filter(r=>r.t.kind==='boundary');
  const among=(mode,size)=>(r=>r.t.mode===mode&&(!size||r.size===size));
  const groups=sizes.flatMap(size=>modes.map(mode=>{
    const g=data.filter(among(mode,size));
    const phaseStats=Object.fromEntries(phases.map(phase=>{
      const p=g.filter(r=>r.t.phase===phase);
      return [phase,{outcomes:outcomes(p),fromPreviousCallback:median(p.map(r=>r.afterPrevious)),
        toNextCallback:median(p.map(r=>r.upToCallback)),eventMedian:median(p.map(r=>r.metrics.event))}];
    }));
    return {size,mode,outcomes:outcomes(g),phaseStats,rangeEvent:range(g.map(r=>r.metrics.event)),
      largestStampStepMedian:median(g.map(r=>r.largestFrameStep)),
      largestEntryStepMedian:median(g.map(r=>r.largestCallbackStep)),
      callbackLagMedian:median(g.map(r=>r.largestCallbackLag)),
      deliveryMedian:median(g.map(r=>r.delivery)),gateLateMedian:median(g.map(r=>r.keyGateLate)),
      gapLength:range(g.map(r=>r.hold)),gapEndToKey:range(g.map(r=>r.gapEndToKey)),
      stampGapOver30:count(g,r=>r.largestFrameStep>30),
      entryGapOver30:count(g,r=>r.largestCallbackStep>30)};
  }));
  const fit=Object.fromEntries(Object.keys(classifiers).map(field=>[field,{
    meaning:classifiers[field],
    pooled:score(data,data,field,{}).training,
    normal:score(data,data.filter(among('normal')),field,
      {mid:data.filter(among('mid')),tail:data.filter(among('tail'))}),
    wideNormal:score(data,data.filter(among('normal','wide')),field,
      {narrowNormal:data.filter(among('normal','narrow'))}),
  }]));
  const controls=Object.fromEntries(Object.keys(actions).filter(k=>k!=='boundary').map(k=>{
    const c=all.filter(r=>r.t.kind===k);
    return [k,{...outcomes(c),bySize:Object.fromEntries(sizes.map(s=>[
      s,[...new Set(c.filter(r=>r.size===s).map(r=>JSON.stringify(r.t.after.bounds)))].map(x=>JSON.parse(x)),
    ])),fromSeed:k==='idle'?range(c.map(r=>r.idleFromSeed)):undefined,
      event:k==='immediate'?range(c.map(r=>r.metrics.event)):undefined}];
  }));
  const reversals=data.filter(among('normal')).flatMap(k=>k.outcome==='kept'?data.filter(r=>
    r.outcome==='reveal'&&r.t.mode==='normal'&&r.size===k.size&&
    r.metrics.event>k.metrics.event&&r.metrics.listener>k.metrics.listener).map(r=>[k,r]):[]);
  return {counts:{all:all.length,boundary:data.length,boundaryOutcomes:outcomes(data)},
    endpoints:r113Anchors,groups,controls,fit,
    blocked:{phase:paired(data,'phase'),mid:paired(data,'mid'),tail:paired(data,'tail')},
    normalReversals:Object.fromEntries(sizes.map(size=>[size,
      reversals.find(([k])=>k.size===size)?.map(brief)??null])),
    unclassified:all.filter(r=>r.outcome==='other').map(brief),
    namedToasts:count(all,r=>r.t.before.toast.length||r.t.after.toast.length)};
}

const observed=capture?await verifyImages(resolve(file)):await read(file);
validate(observed);
const calculated=result(observed);
if(capture) {
  // One trial per line, with source/phase/timestamps and bounds kept together.
  console.log('{"version":1,"lanes":[\n'+observed.lanes.map(({trials,...meta})=>
    JSON.stringify(meta).slice(0,-1)+',"trials":[\n'+trials.map(t=>JSON.stringify(t)).join(',\n')+'\n]}'
  ).join(',\n')+'\n]}');
} else {
  console.log(JSON.stringify(calculated,null,2));
}
