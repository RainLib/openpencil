#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {join} from 'node:path';

const root=process.argv[2];
assert(root,'Usage: analyze.mjs /unpacked-traces');
const read=(...parts)=>readFile(join(root,...parts),'utf8').then(JSON.parse);
const dirs=(await readdir(root,{withFileTypes:true})).filter(e=>e.isDirectory()).map(e=>e.name);
const round=(n,digits=3)=>Number(n.toFixed(digits));
const allEqual=xs=>xs.every(x=>JSON.stringify(x)===JSON.stringify(xs[0]));
const groups=frames=>{
  const bins=new Map();
  for(const f of frames) {
    if(!f.raf)continue;
    const stamp=f.raf.time;
    if(!bins.has(stamp))bins.set(stamp,[]);
    bins.get(stamp).push(f);
  }
  return [...bins.values()].filter(g=>g.length>1);
};
function editorSlice(raw,xy) {
  const down=raw.input.find(e=>e.type==='mousedown'&&e.trusted);
  const arrival=raw.input.find(e=>e.type==='mousemove'&&e.trusted&&e.x===xy[0]&&e.y===xy[1]);
  assert(arrival);
  const retreat=raw.input.find(e=>e.type==='mousemove'&&e.entry>arrival.entry);
  const endpoint=down?.entry??retreat?.entry??raw.ended;
  const frames=raw.submits.map((submit,i)=>({...submit,...raw.frames[i]}))
    .filter(x=>x.begin>=arrival.entry&&x.begin<endpoint);
  const first=frames.find(f=>f.topText.some(t=>t.text==='Preview'));
  const wash=frames.map(f=>({
    ms:round(f.begin-arrival.entry),
    value:round(f.topPaint?.find(p=>Math.abs(p[0]+p[2]/2-xy[0])<1)?.[8]??0,6),
  }));
  return {down,arrival,endpoint,frames,firstTipMs:first?round(first.begin-arrival.entry):null,wash};
}
const controls=[];
for(const size of ['wide','narrow'])for(const reduced of [false,true]) {
  const suffix=reduced?`reduce-${size}`:size;
  const b=`paired-base-${suffix}`,f=`fixed-${suffix}`;
  if(!dirs.includes(b)||!dirs.includes(f))continue;
  const before=await read(b,'complete.json'),after=await read(f,'complete.json');
  assert.deepEqual(before.view,after.view);
  assert(!before.fingerprint&&!after.fingerprint&&!before.attrib&&!after.attrib);
  assert.deepEqual(before.rows.map(r=>r.tag),after.rows.map(r=>r.tag));
  const xy=(await read(f,'environment.json')).play;
  const cases=[];
  for(const t of after.rows) {
    const olds=editorSlice(await read(b,`${t.tag}.json`),xy), next=editorSlice(await read(f,`${t.tag}.json`),xy);
    const a=groups(olds.frames),z=groups(next.frames);
    assert.equal(z.length,0);
    const stat=(q,g)=>({
      submits:q.frames.length,duplicateStamps:g.length,outsideRaf:q.frames.filter(f=>!f.raf).length,
      firstTipMs:q.firstTipMs,
      landingWindowMs:round(q.endpoint-q.arrival.entry),
      firstStableWashMs:q.wash.find(a=>a.value===.06)?.ms??null,
      uniqueIntermediateWash:[...new Set(q.wash.filter(a=>a.value>0&&a.value<.06).map(a=>a.value))].length,
    });
    cases.push({tag:t.tag,before:stat(olds,a),after:stat(next,z),deckLaunch:t.launch,deckEscape:t.exit});
  }
  controls.push({size,reduced,cases});
}

const paths=[], independent=[];
for(const lane of ['attr-tween-wide','attr-reduce-wide','stock-control-wide','fixed-fast-digest-wide']) {
  if(!dirs.includes(lane))continue;
  const env=await read(lane,'environment.json');
  const names=env.attrib?await read(lane,'symbols.json'):{};
  for(const tag of ['hover-only','press-0']) {
    const raw=await read(lane,`${tag}.json`);
    const stage=editorSlice(raw,env.play);
    const g=groups(stage.frames);
    const same=g.filter(pair=>allEqual(pair.map(f=>f.signature)));
    const unchanged=g.filter(pair=>!raw.input.some(event=>event.trusted&&
      event.entry>=pair[0].begin&&event.entry<=pair.at(-1).end));
    const label=frame=>{
      if(!env.attrib)return [];
      return raw.stacks[frame.stack].flatMap(([index])=>{
        const s=names[index];
        return s&&/tooltip_pump|repaint_coalescer|raf_pump|canvaskit::inner|web_fonts/.test(s)?[s]:[];
      });
    };
    paths.push({lane,tag,variant:env.probe.variant,commandDigest:true,
      duplicateStamps:g.length,noBetweenInput:unchanged.length,identicalSignatures:same.length,
      example:(same[0]??g[0]??[]).map(f=>({
        begin:f.begin,raf:f.raf,signature:f.signature,topPaint:f.topPaint,stack:label(f),
      })),
      ...(stage.down?{mousedown:{time:stage.down.time,entry:stage.down.entry}}:{}),
    });
    for(const f of stage.frames.filter(f=>!f.raf)) {
      independent.push({lane,tag,msAfterLanding:round(f.begin-stage.arrival.entry),stack:label(f)});
    }
  }
}

const reference=[];
for(const lane of ['pen-wide-final','pen-narrow-final']) {
  if(!dirs.includes(lane))continue;
  const env=await read(lane,'environment.json');
  for(const tag of ['hold-1','hold-2','leave-early']) {
    const raw=await read(lane,`${tag}.json`);
    const landing=raw.events.find(e=>e.type==='mousemove'&&e.trusted&&e.x===env.end[0]&&e.y===env.end[1]);
    const samples=raw.samples.filter(s=>s.at>=landing.entry);
    const wash=samples.find(s=>s.background.endsWith('/ 0.1)'));
    const first=samples.find(s=>s.tips.some(t=>t.opacity>.015&&t.visibility==='visible'));
    reference.push({lane,tag,reduced:env.reduced,settledWashMs:wash?round(wash.at-landing.entry):null,
      firstVisibleTooltipMs:first?round(first.at-landing.entry):null,first:first?.tips??[]});
  }
}

const play=[];
if(dirs.includes('r15-play'))for(const rep of [1,2,3]) {
  for(const tag of ['a-replay','a-to-b','b-settled','b-to-a','closed-idle']) {
    const {trace}=await read('r15-play',`trial-${rep}`,`${tag}.json`);
    const r=trace.submits.map(f=>f.raf?.time);
    assert(r.every(t=>t!==undefined)&&new Set(r).size===r.length);
    play.push({rep,tag,submits:r.length,observedRaf:trace.raf.length});
  }
}
const compact=process.argv.includes('--compact');
const summary=compact?controls.map(({size,reduced,cases})=>({
  size,reduced,controls:cases.length,
  beforeDuplicateStamps:cases.reduce((n,r)=>n+r.before.duplicateStamps,0),
  afterDuplicateStamps:cases.reduce((n,r)=>n+r.after.duplicateStamps,0),
  hover:cases.find(r=>r.tag==='hover-only'),
  pressingWithTip:cases.find(r=>r.tag==='press-after-tip'),
})) : controls;
const owners=compact?paths.map(p=>({...p,example:p.example.map(f=>({
  begin:f.begin,rafTime:f.raf.time,callbackId:f.raf.id,signature:f.signature,
  washAlpha:f.topPaint.at(-1)?.[8]??0,stack:f.stack,
}))})):paths;
console.log(JSON.stringify({controls:summary,paths:owners,independent,reference,play},null,2));
