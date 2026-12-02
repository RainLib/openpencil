#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {join} from 'node:path';

const root=process.argv[2];
assert(root,'Usage: analyze.mjs /raw');
const dirs=(await readdir(root,{withFileTypes:true})).filter(x=>x.isDirectory()).map(x=>x.name).sort();
const read=(d,f)=>readFile(join(root,d,f+'.json'),'utf8').then(JSON.parse);
const round=(x,p=2)=>x===undefined?null:Number(x.toFixed(p));
const delta=(f,e)=>f&&e?round(f.at-e.entry):null;
const shown=t=>t.visibility==='visible'&&t.opacity>.015;
const penTip=(s,label)=>s.tips.find(t=>t.label===label);
const play='Start presentation';

function mouse(trace,label,point) {
  const events=trace.input??trace.events;
  return events.find(e=>e.type==='mousemove'&&e.trusted&&
    (label===undefined||e.target?.label===label)&&
    (!point||(e.x===point[0]&&e.y===point[1])));
}
function penReveal(t,arrival,label) {
  const frames=t.samples.filter(f=>f.at>=arrival.entry);
  const sample=frames.filter(s=>penTip(s,label));
  const first=sample.find(s=>shown(penTip(s,label)));
  const peak=sample.find(s=>penTip(s,label).opacity>=.999);
  const wash=frames.filter(s=>s.buttons.some(b=>b.label===label&&b.hover))
    .map(s=>({at:s.at,value:s.buttons.find(b=>b.label===label).background}));
  const settledWash=wash.find(w=>w.value===wash.at(-1)?.value);
  const visible=sample.flatMap(s=>{const q=penTip(s,label);return q.opacity>0&&q.opacity<.999?
    [[round(s.at-arrival.entry),round(q.opacity,4),round(q.rect[3],3)]]:[]});
  return {firstMs:delta(first,arrival),stableMs:delta(peak,arrival),firstStyleMs:delta(sample[0],arrival),
    washMs:delta(settledWash,arrival),wash:settledWash?.value??null,visible,
    rect:peak?penTip(peak,label).rect:null,boxColor:peak?penTip(peak,label).fill:null,
    textColor:peak?penTip(peak,label).foreground:null,caption:peak?penTip(peak,label).text:null};
}
async function penRun(dir) {
  const c=await read(dir,'complete');
  const lanes={};
  for(const [mode,lane] of Object.entries(c.lanes)) {
    const h=[];
    for(let i=1;i<=2;i++){
      const t=await read(dir,`${mode}-hold-${i}`), e=await read(dir,`${mode}-leave-${i}`);
      const a=mouse(t,play,lane.target), leave=mouse(e);
      const gone=e.samples.find(s=>s.at>=leave.entry&&!s.tips.some(x=>x.label===play&&shown(x)));
      h.push({...penReveal(t,a,play),leaveMs:delta(gone,leave)});
    }
    const short=await read(dir,mode+'-short');
    assert(!short.samples.some(s=>s.tips.some(t=>t.label===play&&shown(t))));
    const next=await read(dir,mode+'-neighbor-alone'), swap=await read(dir,mode+'-neighbor-to-play');
    const nextHold=penReveal(next,mouse(next,'Settings'),'Settings');
    const swapReveal=penReveal(swap,mouse(swap,play),play);
    lanes[mode]={
      holds:h, pointer:lane.info.rects[play], gap:lane.hits.gap, boundaries:[lane.hits.inside,lane.hits.outside],
      next:nextHold,switchMs:swapReveal.firstMs,tab:lane.keyboard?.focused??null,
      tabIndex:lane.info.tabs?.[play]??null,
    };
  }
  const warm=[];
  if(dir.endsWith('warm-boundary')) {
    for(const length of [15,120,195,330,400,500,650,'cold']) {
      const name=length==='cold'?'normal-cold-switch':`normal-switch-${length}`;
      const t=await read(dir,name), a=mouse(t,play), moves=t.events.filter(e=>e.type==='mousemove');
      warm.push({name,actualMs:round(a.entry-moves.at(-2).entry),shownAfterMs:penReveal(t,a,play).firstMs});
    }
  }
  return {dir,view:c.view,theme:c.theme,lanes,warm};
}
function preEditor(trace,arrival,last) {
  const submitted=trace.submits.filter(s=>s.begin>=arrival.entry&&s.begin<last);
  const times=submitted.flatMap(s=>s.raf?[s.raf.time]:[]);
  return {submits:submitted.length,outside:submitted.length-times.length,duplicate:times.length-new Set(times).size};
}
async function productRun(dir) {
  const c=await read(dir,'complete'), env=await read(dir,'environment');
  const [mode]=Object.keys(c.lanes), lane=c.lanes[mode], label=c.fixed?(c.locale==='zh-CN'?'开始放映':play):'Preview';
  const holds=[];
  for(let i=1;i<=lane.holds.length;i++) {
    const t=await read(dir,`${mode}-hold-${i}`), a=mouse(t,undefined,env.playPoint);
    const e=await read(dir,`${mode}-leave-${i}`), exit=mouse(e,undefined,env.canvas);
    const text=f=>f.text.find(x=>x[0]===label);
    const visible=t.decoration.flatMap((f,i)=>text(f)?.[10]>.015?
      [[round(t.submits[i].begin-a.entry),round(text(f)[10],4),...f.boxes.slice(-1).map(b=>round(b[3],3))]]:[]);
    const leaving=e.decoration.flatMap((f,i)=>text(f)?.[10]>.015&&e.submits[i].begin>=exit.entry?
      [[round(e.submits[i].begin-exit.entry),round(text(f)[10],4)]]:[]);
    const cleared=e.decoration.findIndex((f,i)=>e.submits[i].begin>=exit.entry&&!text(f));
    const faded=e.decoration.findIndex((f,i)=>e.submits[i].begin>=exit.entry&&(text(f)?.[10]??0)<=.015);
    const boxes=lane.holds[i-1].settled.boxes;
    const b=boxes.at(-1);
    holds.push({firstMs:visible[0]?.[0]??null,stableMs:visible.find(x=>x[1]>=.999)?.[0]??null,
      clearedMs:cleared>=0?round(e.submits[cleared].begin-exit.entry):null,visible,leaving,
      belowThresholdMs:faded>=0?round(e.submits[faded].begin-exit.entry):null,
      rect:b.slice(0,4).map(x=>round(x)),fill:b.slice(5,8).map(x=>Math.round(x*255)),radius:round(b[4]),
      ...preEditor(t,a,t.ended)});
  }
  return {dir,theme:c.theme,view:c.view,mode,locale:c.locale,holds,edit:c.edited,
    switchMs:round(lane.arcs.switchMs),tab:{hops:lane.arcs.tab?.focused??[],tip:lane.arcs.tab?.tip??false},
    presses:[lane.arcs.early,lane.arcs['after-tip']],
    passiveVersion:c.passiveVersion??null,versions:lane.versions??null};
}
const pen=[],product=[];
for(const dir of dirs) {
  if(dir.startsWith('pen-'))pen.push(await penRun(dir));
  if(dir.startsWith('base-')||dir.startsWith('fixed-'))product.push(await productRun(dir));
}
const compact=process.argv.includes('--compact');
function collapse(v) {
  const {visible,leaving,...rest}=v;
  return rest;
}
const results={
  pen:compact?pen.map(p=>({...p,lanes:Object.fromEntries(Object.entries(p.lanes).map(([name,l])=>[
    name,{holds:l.holds.map(collapse),pointer:l.pointer,next:collapse(l.next),switchMs:l.switchMs,tab:l.tab,tabIndex:l.tabIndex}
  ]))})):pen,
  product:compact?product.map(p=>({...p,holds:p.holds.map(collapse),
    tab:{target:p.tab.hops.at(-1)??null,hops:p.tab.hops.length,tip:p.tab.tip}})):product,
};
const films=[];
for(const dir of ['pen-film-wide-dark','blurred-wide-dark-normal','blurred-film-wide-dark',
  'shadow-control-wide-dark','contour-wide-dark-normal','fixed-wide-dark-normal']) {
  if(!dirs.includes(dir))continue;
  const px=await read(dir,'film-pixels');
  const film={dir,firstPixelMs:px.enter.ms,settledPixelMs:px.settled.ms,maskPixels:px.maskPixels};
  if(!dir.startsWith('pen-')) {
    const trace=await read(dir,'normal-film');
    const arrival=mouse(trace,undefined,[1264,26]);
    const i=trace.decoration.findIndex(f=>f.text.some(t=>t[0]===play&&t[10]>.015));
    const s=trace.submits[i];
    film.paintBeginsMs=round(s.begin-arrival.entry);
    film.paintEndsMs=round(s.end-arrival.entry);
    film.paintSpanMs=round(s.end-s.begin);
  }
  films.push(film);
}
if(compact) {
  // A direct line per lane keeps the checked-in receipt compact. The full
  // pretty-printed data can be recomputed from the archive.
  console.log('{"pen":[\n'+results.pen.map(x=>JSON.stringify(x)).join(',\n')+
    '\n],"product":[\n'+results.product.map(x=>JSON.stringify(x)).join(',\n')+
    '\n],"films":'+JSON.stringify(films)+'}');
} else {
  console.log(JSON.stringify({...results,films},null,2));
}
