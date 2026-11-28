#!/usr/bin/env node
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,realpath,stat} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,click,clickControl,evaluate,key,move,observe,shot,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,media,narrow,viewport,wide} from '../r32-presentation-camera/capture.mjs';

const [url,scratch,dir,width,...flags]=process.argv.slice(2);
assert(dir && ['wide','narrow'].includes(width), 'Usage: replay.mjs http://127.0.0.1:PORT /scratch/deck.op /out wide|narrow [--reduce] [--attrib] [--fingerprint] [--fixed] [--quick]');
const base=new URL(url);
assert(base.protocol==='http:'&&base.hostname==='127.0.0.1'&&base.pathname==='/');
const out=resolve(dir),view=width==='wide'?wide:narrow,[w,h]=view;
const reduced=flags.includes('--reduce'), attrib=flags.includes('--attrib');
const fingerprint=attrib||flags.includes('--fingerprint'), fixed=flags.includes('--fixed');
const repo=await realpath(fileURLToPath(new URL('../../../',import.meta.url))), file=await realpath(scratch);
assert(!file.startsWith(repo+'/'));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const original=sha(await readFile(file)), mtime=(await stat(file)).mtimeMs;
assert.equal(original,sha(await readFile(new URL('../r48-deck-fallback/east.op',import.meta.url))));
const get=async path=>{
  const resp=await fetch(new URL(path,base));assert(resp.ok,path);
  return resp.json();
};
const document=()=>get('/api/mcp/document');
assert((await get('/api/mcp/server')).fileBound);
assert.equal((await document()).scenario,'slides');
await mkdir(out);
const browser=await openChrome(chrome,out);
const state=()=>snapshot(browser), press=(x,m)=>key(browser,x,m);
const call=(name,...args)=>evaluate(browser,`r58.${name}(${args.map(x=>JSON.stringify(x)).join(',')})`);
const point=(x,y)=>move(browser,x,y);
const play=[w-34,26], neighbor=[w-66,26], canvas=[Math.round(w*0.57),280];
const playing=s=>s.controls.some(c=>c.label==='Exit presentation');
const primary=process.platform==='darwin'?4:2;
let tool;
const rows=[];

async function segment(tag,action,take=true) {
  await call('start',tag,attrib,fingerprint);
  const result=await action();
  const trace=await call('stop');
  await json(out,`${tag}.json`,{...trace,action:result??null});
  if(take)await shot(browser,join(out,`${tag}.png`));
  return trace;
}

async function idle(tag) {
  const trace=await segment(tag,()=>sleep(240),false);
  assert.equal(trace.submits.length,0,tag);
}

async function approach(from,pacing) {
  // Travel through the canvas/rail gap until the last move enters the
  // TopBar. No synthetic click, event time, or forced beginFrame.
  const anchor=from==='tool'?tool:canvas;
  for(let i=1;i<=5;i++) {
    const u=i/5;
    await point(anchor[0]+(play[0]-anchor[0])*u,anchor[1]+(78-anchor[1])*u);
    if(pacing)await sleep(pacing);
  }
  await point(...play);
}

function deckBudget(trace,kind) {
  const e=trace.input.find(x=>x.trusted&&x.type===kind);
  assert(e,`${trace.label}: real delivery boundary`);
  const submits=trace.submits.filter(x=>x.begin>=e.entry);
  const stamps=submits.map(x=>x.raf?.time);
  assert(stamps.length>0 && stamps.every(x=>x!==undefined),trace.label);
  assert.equal(stamps.length,new Set(stamps).size,`${trace.label}: duplicate Deck frame`);
  return stamps.length;
}

async function reset(from) {
  await point(...(from==='tool'?tool:canvas));
  await sleep(275);
  assert(!playing(await state()));
}

async function exercise(t) {
  await reset(t.from);
  const before=await document();
  const traced=await segment(t.tag,async()=>{
    await approach(t.from,t.step??0);
    if(t.wait)await sleep(t.wait);
    if(t.press) {
      await button(browser,...play,true);
      await button(browser,...play,false);
      await sleep(620);
    } else if(t.rebound) {
      await point(...(t.rebound==='neighbor'?neighbor:canvas));
      await sleep(t.rebound==='neighbor'?190:570);
    }
    return t;
  });
  const landing=traced.input.find(e=>e.trusted&&e.type==='mousemove'&&e.x===play[0]&&e.y===play[1]);
  assert(landing,`${t.tag}: no actual Play hover`);
  assert(traced.input.some(e=>e.trusted&&e.type==='pointermove'&&e.x===play[0]&&e.y===play[1]));
  const after=await state();
  assert.equal(playing(after),!!t.press);
  let launch=null, exit=null;
  if(t.press) {
    launch=deckBudget(traced,'mousedown');
    if(reduced)assert.equal(launch,1);
    await idle(`${t.tag}-deck-idle`);
    await press('Tab');
    assert.equal((await state()).focus?.label,'Exit presentation');
    const returned=await segment(`${t.tag}-escape`,async()=>{await press('Escape');await sleep(635);});
    exit=deckBudget(returned,'keydown');
    if(reduced)assert.equal(exit,1);
    assert.equal((await state()).focus?.label,'Canvas');
  }
  await idle(`${t.tag}-idle`);
  assert.deepEqual(await document(),before,`${t.tag}: passive route wrote canonical data`);
  const end=traced.input.find(x=>x.trusted&&x.type==='mousedown')?.entry??
    traced.input.find(x=>x.type==='mousemove'&&x.entry>landing.entry)?.entry??traced.ended;
  const frames=traced.submits.filter(x=>x.begin>=landing.entry&&x.begin<end);
  const stamps=frames.filter(x=>x.raf).map(x=>x.raf.time);
  const duplicate=stamps.length-new Set(stamps).size;
  const firstTip=traced.frames.findIndex(f=>f.topText.some(t=>t.text==='Preview'));
  const firstTipMs=firstTip<0?null:traced.submits[firstTip].begin-landing.entry;
  if(['hover-only','row-switch','press-after-tip'].includes(t.tag)) {
    assert(firstTipMs!==null&&firstTipMs>=448&&firstTipMs<end-landing.entry,`${t.tag}: visible dwell`);
  }
  if(t.tag==='leave-early')assert.equal(firstTipMs,null,'left before due, no stale tooltip');
  if(t.tag==='row-switch') {
    assert(traced.frames.some(f=>f.topText.some(t=>t.text==='Light mode')),'same-row label swap');
  }
  const wash=traced.submits.map((s,i)=>({ms:s.begin-landing.entry,value:
    traced.frames[i].topPaint.find(p=>Math.abs(p[0]+p[2]/2-play[0])<1)?.[8]??0}));
  if(t.tag==='hover-only') {
    const present=wash.filter(a=>a.ms>=0&&a.value>0).map(a=>Number(a.value.toFixed(6)));
    assert(Math.abs(present.at(-1)-.06)<1e-5,'settled Play wash');
    assert(reduced?present.every(a=>a===.06):new Set(present).size>=3,'unchanged wash motion policy');
  }
  if(t.tag==='leave-early')assert.equal(wash.at(-1)?.value,0,'Play wash cleared on leaving');
  if(fixed)assert.equal(duplicate,0,`${t.tag}: duplicate hover frame`);
  if(fixed&&reduced&&t.tag==='hover-only')assert.equal(frames.length,2,'wash and tooltip only');
  const record={...t,editorSubmits:frames.length,duplicate,hoverWindow:end-landing.entry,firstTipMs,launch,exit};
  rows.push(record);
  console.log(JSON.stringify(record));
}

async function keyEditing() {
  const before=await document();
  const page=d=>d.document.pages[0].children;
  await segment('editor-nudge',async()=>{await press('ArrowRight');await sleep(265);});
  const d=await waitFor(async()=>{const next=await document();return next.version>before.version&&next;},'editable target after Escape');
  const edited=page(d).filter((b,i)=>b.x!==page(before)[i].x);
  assert.equal(edited.length,1);assert.equal(edited[0].x,page(before).find(q=>q.id===edited[0].id).x+1);
  await segment('editor-undo',async()=>{await press('z',primary);await sleep(265);});
  await waitFor(async()=>JSON.stringify(page(await document()))===JSON.stringify(page(before)),'one valid Undo');
  return edited[0].id;
}

async function keyTyping() {
  const before=await document();
  await clickControl(browser,'Command palette');
  await sleep(285);
  assert.equal((await state()).focus?.label,'Search actions…');
  const typed=await segment('editor-typing',async()=>{
    for(const k of 'r58key') {
      const code=/\d/.test(k)?`Digit${k}`:`Key${k.toUpperCase()}`;
      const windowsVirtualKeyCode=k.toUpperCase().charCodeAt(0);
      await browser.call('Input.dispatchKeyEvent',{type:'keyDown',key:k,code,text:k,windowsVirtualKeyCode});
      await browser.call('Input.dispatchKeyEvent',{type:'keyUp',key:k,code,windowsVirtualKeyCode});
      await sleep(23);
    }
    await sleep(260);
  });
  assert(typed.input.some(e=>e.trusted&&e.type==='keydown'&&e.key==='y'));
  assert(typed.frames.some(f=>f.keys.includes('r58key')),'typed palette query reached CanvasKit');
  await press('Escape');await sleep(430);
  await point(...canvas);await sleep(275);
  await idle('after-typing-idle');
  assert.deepEqual(await document(),before,'palette query must not edit the deck');
}

try {
  await browser.call('Page.enable');await viewport(browser,view);await media(browser,reduced);
  const nav=await browser.call('Page.navigate',{url:base.origin+'/pkg/r58.html?theme=dark&locale=en-US'});
  assert(!nav.errorText);
  await waitFor(()=>evaluate(browser,'window.r11?.ready || window.r11?.error'),'CanvasKit mount',30000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await waitFor(async()=>(await state()).controls.some(x=>x.label==='R48 A'),'scratch fixture',20000);
  const context=await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,view);assert(context.canvasKitGpu&&context.glVersion);
  const initial=await state();
  assert.equal(initial.reduced,reduced);
  const rect=initial.controls.find(x=>x.label==='Rectangle')?.rect;
  assert(rect,'physical tool origin');
  tool=[Math.floor(rect[0]+rect[2]/2),Math.floor(rect[1]+rect[3]/2)];
  const meta=await get('/pkg/r32-probe-manifest.json');
  if(attrib)assert.equal(meta.variant,'release-with-names');
  await json(out,'environment.json',{base:base.origin,probe:meta,build:await get('/pkg/r48-build.json'),
    context,browser:browser.meta,reduced,attrib,fingerprint,fixed,play,neighbor,canvas,tool,initial});
  if(attrib)await json(out,'symbols.json',await get('/pkg/r58-symbols.json'));
  await point(...canvas);await sleep(920);
  await idle('startup-idle');
  for(const t of [
    {tag:'hover-only',from:'canvas',wait:780},
    {tag:'leave-early',from:'tool',wait:90,rebound:'canvas'},
    {tag:'row-switch',from:'canvas',wait:645,rebound:'neighbor'},
    {tag:'press-after-tip',from:'canvas',wait:550,step:9,press:true},
    {tag:'press-0',from:'canvas',press:true},
    {tag:'press-4',from:'tool',wait:4,press:true},
    {tag:'press-19',from:'canvas',wait:19,step:6,press:true},
    {tag:'press-40',from:'tool',wait:40,step:11,press:true},
  ].filter(t=>!flags.includes('--quick')||['hover-only','leave-early','press-0','press-40'].includes(t.tag))) {
    await exercise(t);
  }
  const edited=await keyEditing();
  await keyTyping();
  assert.equal(sha(await readFile(file)),original);
  assert.equal((await stat(file)).mtimeMs,mtime);
  await json(out,'complete.json',{rows,view,reduced,attrib,fingerprint,fixed,edited,original,mtime});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {await Promise.race([browser.close(),sleep(3500)]);}
process.exit(0);
