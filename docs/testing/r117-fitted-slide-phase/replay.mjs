// Cross delivery phase with a known renderer gap on the anonymous R69 deck.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {waitFor} from '../r11-render-performance/cdp.mjs';
import {button,evaluate,key,move} from '../r27-presentation/capture.mjs';

const modes={normal:null,mid:92,tail:169};
const duration=37;
const offsets={front:0,back:9};
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const round=x=>Math.round(x*1000)/1000;
const names=['R48 C'];

function shuffled(items,seed) {
  const result=[...items];
  for(let j=result.length-1;j>0;j--) {
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    const k=seed%(j+1);
    [result[j],result[k]]=[result[k],result[j]];
  }
  return result;
}

function schedule() {
  const boundary=Object.keys(modes).flatMap(mode=>[206,211,216].flatMap(ms=>
    Object.keys(offsets).map(phase=>({kind:'boundary',mode,phase,ms}))));
  const controls=Object.keys(modes).flatMap(mode=>['idle','quiet','immediate'].map(kind=>
    ({kind,mode,ms:kind==='idle'?211:0})));
  // Each interleaved block contains each phase/condition cell once.
  return [0,1,2].flatMap(i=>shuffled(boundary.concat(i===1?[]:controls.map(c=>
    ({...c,phase:i===0?'front':'back'}))),117+i*31).map(c=>({
    ...c,i,tag:[c.kind,c.mode,c.phase,c.ms,i].join('-'),
  })));
}

function install() {
  const colorNames=()=>[...document.querySelectorAll('[role=treeitem][aria-selected=true]')]
    .map(e=>e.getAttribute('aria-label'));
  const time=()=>performance.now();
  const until=(t,f)=>new Promise(resolve=>setTimeout(()=>resolve(f()),Math.max(0,t-time())));
  let trace=null,seed=null;

  function arm(t,at) {
    t.anchor=at;
    if(t.gapAt===null)return;
    const intended=at+t.gapAt;
    t.timer=setTimeout(()=>{
      const began=time();
      // A single bounded main-thread task. Do not wrap rAF, clocks, or Pen's paint path.
      while(time()<began+t.gapLength) { /* hold this renderer task */ }
      t.gap=[intended,began,time()];
    },Math.max(0,intended-time()));
  }
  for(const type of ['mousedown','mouseup','click','keydown','keyup'])addEventListener(type,e=>{
    const at=time();
    if(!trace&&type!=='mouseup')return;
    const event={type,stamp:e.timeStamp,at,trusted:e.isTrusted,key:e.key??null,
      row:e.target.closest?.('[role=treeitem]')?.getAttribute('aria-label')??null,
      x:e.clientX??null,y:e.clientY??null,selected:colorNames(),
      focus:document.activeElement?.getAttribute('aria-label')??null};
    if(type==='mouseup')seed=event;
    if(!trace)return;
    trace.events.push(event);
    if(type==='mouseup'&&e.isTrusted&&trace.anchor===null)arm(trace,e.timeStamp);
  },{capture:true,passive:true});
  window.r117={
    seed:()=>seed,
    toasts:()=>[...document.querySelectorAll('body *')].flatMap(el=>{
      if(![...el.childNodes].some(n=>n.nodeType===3&&/^\s*Failed to load font\b/.test(n.textContent)))return [];
      const host=el.closest('[data-sonner-toast],[role=alert],[role=status]')??el.parentElement;
      const r=host.getBoundingClientRect(),style=getComputedStyle(host);
      return r.width>0&&r.height>0&&style.visibility!=='hidden'&&style.display!=='none'
        ?[{text:host.innerText,rect:[r.left,r.top,r.right,r.bottom]}]:[];
    }),
    start(gapAt,gapLength) {
      const t=trace={base:time(),anchor:null,gapAt,gapLength,events:[],frames:[],gap:null};
      function tick(stamp) {
        t.frames.push([stamp,time()]);
        t.raf=requestAnimationFrame(tick);
      }
      t.raf=requestAnimationFrame(tick);
    },
    gate(offset,idle) {
      return new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(stamp=>{
        const at=time();
        const finish=()=>{
          const ready=time();
          if(idle)arm(trace,ready);
          return [stamp,at,ready];
        };
        resolve(offset?until(at+offset,finish):finish());
      })));
    },
    keyGate(ms) {
      if(trace.anchor===null)throw new Error('Missing trusted release/idle anchor');
      return until(trace.anchor+ms,()=>[trace.anchor+ms,time()]);
    },
    finish() {
      return until((trace.anchor??time())+265,()=>{
        const t=trace;
        cancelAnimationFrame(t.raf);
        clearTimeout(t.timer);
        trace=null;
        return {base:t.base,events:t.events,frames:t.frames,gap:t.gap};
      });
    },
  };
}

export async function exercise({b,out,view,size,shape,record,select,locate}) {
  assert(shape==='original'&&['wide','narrow'].includes(size),'R117 uses only original R69 wide and narrow');
  const ev=expression=>evaluate(b,expression);
  const offline=await ev('!navigator.onLine');
  assert(offline,'use only the offline anonymous scratch deck');
  await ev(`(${install})()`);
  await select('C');
  await delay(650);
  await waitFor(async()=>!(await ev('r117.toasts()')).length,'named font toast cleared before first trial',14000);
  const origin=await ev('performance.timeOrigin');
  const source=await ev(`performance.getEntriesByType('resource')
    .map(e=>new URL(e.name).pathname).find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1)??null`);
  const fixture=sha(await readFile(new URL('../r48-deck-fallback/east.op',import.meta.url)));
  const receipt={version:1,size,view,offline,source,chrome:b.meta.version.product,fixture,
    modes,duration,offsets,origin,events:['type','stamp','listener','trusted','row','key','x','y','selected','focus'],
    frames:['rafStamp','callbackEntry'],trials:[]};
  const serial=()=>[
    JSON.stringify({...receipt,trials:undefined}).slice(0,-1)+',"trials":[',
    receipt.trials.map(t=>JSON.stringify(t)).join(',\n'),
    ']}\n',
  ].join('\n');
  const save=()=>writeFile(join(out,'r117.json'),serial());
  for(const plan of schedule()) {
    const {kind,mode,phase,ms,tag}=plan;
    await select('C');
    const seed=await ev('r117.seed()');
    assert(seed?.trusted&&seed.row==='R48 C',tag+' trusted seed is C');
    await delay(430);
    const [x,y]=await locate('C');
    await move(b,x,y);
    const before=await record(tag+'-before',null,{wait:30,shot:true});
    const beforeToast=await ev('r117.toasts()');
    await ev(`r117.start(${JSON.stringify(modes[mode])},${duration})`);
    const gate=await ev(`r117.gate(${offsets[phase]},${kind==='idle'})`);
    if(kind!=='idle') {
      await button(b,x,y,true);
      await button(b,x,y,false);
    }
    const keyGate=kind==='idle'||kind==='boundary'?await ev(`r117.keyGate(${ms})`):null;
    if(kind!=='quiet')await key(b,'Escape');
    const seen=await ev('r117.finish()');
    const after=await record(tag+'-after',null,{wait:335,shot:true});
    const afterToast=await ev('r117.toasts()');
    const snapshot=async (phase,found,toast)=>{
      const png=await readFile(join(out,tag+'-'+phase+'.png'));
      return {selected:found.selected,mask:found.mask,toast,sha:sha(png),bounds:found.plates.C?.bounds??null};
    };
    const base=seen.base;
    const relative=t=>round(t-base);
    const pack=e=>[e.type,relative(e.stamp),relative(e.at),e.trusted,e.row,e.key,e.x,e.y,e.selected,e.focus];
    const trial={...plan,base:round(base),seed:pack(seed),gate:gate.map(relative),
      keyGate:keyGate?.map(relative)??null,gap:seen.gap?.map(relative)??null,
      events:seen.events.map(pack),frames:seen.frames.map(f=>f.map(relative)),
      before:await snapshot('before',before,beforeToast),after:await snapshot('after',after,afterToast)};
    receipt.trials.push(trial);
    await save();
    // Fail invalid delivery, never an endpoint. The partial receipt stays available.
    const expected=kind==='idle'?['keydown','keyup']:kind==='quiet'?['mousedown','mouseup','click']:
      ['mousedown','mouseup','click','keydown','keyup'];
    assert.deepEqual(seen.events.map(e=>e.type),expected,tag+' actual trusted event sequence');
    assert(seen.events.every(e=>e.trusted&&(e.key===null||e.key==='Escape')),tag+' actual trusted input');
    const mouse=seen.events.filter(e=>['mousedown','mouseup','click'].includes(e.type));
    assert(mouse.every(e=>e.row==='R48 C'&&e.x===mouse[0].x&&e.y===mouse[0].y&&
      Math.abs(e.x-x)<=1&&Math.abs(e.y-y)<=1),tag+' card hit without drag');
    assert.deepEqual(before.selected,names,tag+' seed selected before the action');
  }
  return {memo:'See r117.json for the compact input and independent screenshot receipts.',count:receipt.trials.length};
}
