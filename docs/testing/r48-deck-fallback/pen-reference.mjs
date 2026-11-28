#!/usr/bin/env node
// Public evidence uses only a newly created blank, then disables network.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join,resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome,waitFor } from '../r11-render-performance/cdp.mjs';
import { button,click,clickControl,evaluate,key,move,observe,openScreencast,shot,snapshot } from '../r27-presentation/capture.mjs';
import { chrome,json,media,narrow,viewport,wide } from '../r32-presentation-camera/capture.mjs';
import { cases,controls,draft,palette,sweep } from './matrix.mjs';
import { photograph,rank,rimDestination,translation } from './optics.mjs';

const [folder,name,width,caseFilter,revealFilter]=process.argv.slice(2);
assert(folder && ['west','east'].includes(name) && ['wide','narrow'].includes(width),
  'Usage: pen-reference.mjs /new-output west|east wide|narrow [case-key|--r54 [reveal-case]]');
const out=resolve(folder), view=width==='wide'?wide:narrow;
const spec=draft(name), origin='https://app.pen.dev';
const reveal=caseFilter==='--r54'?await import('../r54-blank-return/wheel-reveal.mjs'):null;
const pick=reveal?(await import('../r54-blank-return/matrix.mjs')).returnCases(name)
  .filter(c=>!revealFilter||revealFilter===c.key):
  caseFilter==='--controls'?controls(name):caseFilter==='--sweep'?sweep(name):cases(name).filter(c=>!caseFilter||caseFilter===c.key);
assert(pick.length);
const primary=process.platform==='darwin'?4:2;
await mkdir(out);
const browser=await openChrome(chrome,out);
const state=()=>snapshot(browser);
const ctrl=name=>clickControl(browser,name);
const press=(k,m)=>key(browser,k,m);
const point=(x,y)=>click(browser,x,y);
const has=(s,name)=>s.controls.some(c=>c.label===name||c.text===name);
const row=id=>`R48 ${id}`;
const named=v=>Object.keys(spec.boards).find(k=>row(k)===v);
const selected=s=>s.controls.filter(c=>c.role==='treeitem' && c.selected==='true').map(c=>c.label);
const zoomOf=s=>Number(s.controls.find(c=>c.label==='Zoom level')?.text.replace('%',''))/100;
const fields=()=>evaluate(browser,`Array.from(document.querySelectorAll('input'))
  .filter(e=>e.getBoundingClientRect().width>12).map(e=>({value:e.value,label:e.getAttribute('aria-label'),
  rect:(r=>[r.x,r.y,r.width,r.height])(e.getBoundingClientRect())})).slice(-32)`);
let cast;

async function field(i,v) {
  const [x,y,w,h]=(await fields())[i].rect;
  await point(x+w/2,y+h/2);
  await press('a',primary);
  await browser.call('Input.insertText',{text:String(v)});
  await press('Enter');
  await sleep(125);
  assert.equal((await fields())[i]?.value,String(v));
}

async function author() {
  await ctrl('Move');await sleep(80);await ctrl('Frame');await sleep(84);
  await move(browser,395,175);await button(browser,395,175,true);await sleep(30);
  for(let i=1;i<=12;i++) {await move(browser,395+520*i/12,175+300*i/12,true);await sleep(17);}
  await sleep(42);await button(browser,915,475,false);
  await waitFor(async()=>(await fields())[0]?.value==='Frame 1','new blank Frame was not authored',3500);
  for(const [i,id] of spec.order.entries()) {
    if(i) {await press('d',primary);await sleep(325);}
    const [x,y,w,h]=spec.boards[id];
    await field(0,row(id));await field(1,x);await field(2,y);await field(4,w);await field(5,h);
    const fill=(await fields()).findIndex(f=>/^#?(FFFFFF|F27264|45BB89|70A9F8)$/i.test(f.value));
    assert(fill>5,'actual solid hex input');
    await field(fill,palette[id].slice(1));
    await json(out,`authored-${id}.json`,await fields());
  }
}

async function sidebar(open) {
  if(has(await state(),'Layers')!==open) {
    await ctrl('Sidebar');await sleep(410);
    assert.equal(has(await state(),'Layers'),open,'sidebar visibility');
  }
}

async function tab(name) {await ctrl(name);await sleep(255);}

async function clear() {
  await press('Escape');await sleep(260);
  if(named((await fields())[0]?.value)) {
    // Prefer the editor's selected-object Escape. A focusable rail widget
    // can own that key, so fall back to a real blank-canvas press.
    const plates=Object.values(await photograph(browser)).map(p=>p.bounds);
    const x=535;
    const y=[95,view[1]-86,245,355,665,135].find(y=>plates.every(([l,t,r,b])=>x<l-2||x>r+2||y<t-2||y>b+2));
    assert(y!==undefined,'no blank editor point');
    await point(x,y);await sleep(300);
  }
  assert(!named((await fields())[0]?.value) && !selected(await state()).length,'the editor is not unselected');
}

async function zoomTo(z) {
  const expected=`Zoom to ${100*z}%`;
  if(zoomOf(await state())===z)return;
  await ctrl('Zoom level');await sleep(150);
  const c=(await state()).controls.find(c=>c.role==='menuitem'&&c.text.startsWith(expected));
  assert(c,expected);
  await point(c.rect[0]+c.rect[2]/2,c.rect[1]+c.rect[3]/2);
  await sleep(490);
  assert.equal(zoomOf(await state()),z);
}

async function pan(dx,dy,serial=!!reveal) {
  const n=Math.max(4,Math.ceil(Math.max(Math.abs(dx),Math.abs(dy))/(serial?90:170)));
  for(let i=0;i<n;i++) {
    await browser.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:510,y:455,deltaX:dx/n,deltaY:dy/n,modifiers:0});
    if(serial) {
      await evaluate(browser,'new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    } else await sleep(18);
  }
  await sleep(320);
}

async function anchor(z) {
  await sidebar(true);await tab('Slides');await ctrl(row('A'));await sleep(590);
  await clear();await sidebar(false);await zoomTo(z);
  return translation(await photograph(browser),spec.boards,z,view);
}

const gains=new Map();
async function aim(t) {
  let here=await anchor(t.zoom);
  assert(here,`${t.key}: visible clean camera anchor`);
  if(!gains.has(t.zoom)) {
    const from=here;
    await pan(165,117);
    here=translation(await photograph(browser,join(out,`calibrate-${t.zoom}.png`)),spec.boards,t.zoom,view);
    assert(here,'wheel unit calibration');
    const gain=here.map((n,i)=>(from[i]-n)/[165,117][i]);
    assert(gain.every(g=>g>.2&&g<2),gain);
    gains.set(t.zoom,gain);
    await json(out,`calibrate-${t.zoom}.json`,{from,here,gain,input:[165,117]});
  }
  const gain=gains.get(t.zoom);
  const target=t.center.map((p,i)=>view[i]/2-p*t.zoom);
  // Establish a real pixel anchor on the last visible rim of a board
  // before a blank trial. The final leg is a calibrated gesture, checked
  // by its reverse from the blank screen, rather than a long extrapolation.
  const od=rank(spec.boards,target,t.zoom,view,{},spec.order);
  const blank=t.certify && !od.raw.length;
  const rim=rimDestination(od.projected,view);
  const destination=blank?target.map((p,i)=>p+rim[i]):target;
  const dx=here.map((p,i)=>(p-destination[i])/gain[i]);
  await pan(...dx);
  let open=await photograph(browser,join(out,`${t.key}-aim.png`));
  let measured=translation(open,spec.boards,t.zoom,view);
  if(measured && Math.max(...measured.map((p,i)=>Math.abs(p-destination[i])))>2.5) {
    await pan(...measured.map((p,i)=>(p-destination[i])/gain[i]));
    open=await photograph(browser,join(out,`${t.key}-aim.png`));
    measured=translation(open,spec.boards,t.zoom,view);
  }
  if(blank) {
    assert(measured,`${t.key}: certify a visible rim before the blank pose`);
    const witness=measured;
    await photograph(browser,join(out,`${t.key}-witness.png`));
    const leg=measured.map((p,i)=>(p-target[i])/gain[i]);
    await pan(...leg);
    const dark=await photograph(browser);
    assert(!Object.keys(dark).length,'blank optical sample');
    await pan(...leg.map(n=>-n));
    const reversed=translation(await photograph(browser,join(out,`${t.key}-reverse.png`)),spec.boards,t.zoom,view);
    assert(reversed && Math.max(...reversed.map((p,i)=>Math.abs(p-witness[i])))<=4,`${t.key}: reverse witness drift`);
    await pan(...leg);
    open=await photograph(browser,join(out,`${t.key}-aim.png`));
    return {target,measured:null,gain,open,chosen:target,source:'reversible rim',witness,reversed,leg};
  }
  return {target,measured,gain,open,chosen:measured??target,source:measured?'pixel-axes':'wheel projection'};
}

async function snap(tag,file=true) {
  const s=await state();
  const f=await fields();
  const side=has(s,'Layers'), active=named(f[0]?.value);
  const toggle=s.controls.find(c=>c.label==='Sidebar');
  // Exclude the physical rail column including its real colored slide
  // thumbnails, and the inspector's colored fill chip. The screenshot
  // remains untouched. Measure canvas pixels in the unobscured strip.
  const mask={left:side?toggle.rect[0]-12:0,right:active?Math.min(...f.map(x=>x.rect[0]))-16:view[0],top:52};
  const plates=await photograph(browser,file?join(out,`${tag}.png`):null,mask);
  return {plates,zoom:zoomOf(s)||null,focus:s.focus,selected:selected(s),fields:f.slice(0,6).map(f=>f.value),
    sidebar:side,playing:has(s,'Stop Presenting'),mask,
    wheels:await evaluate(browser,'r48Wheels')};
}

async function run(t,orders) {
  await evaluate(browser,'r48Wheels.length=0');
  const pose=await aim(t);
  await sidebar(true);await tab('Layers');await ctrl(row(t.last));await sleep(370);
  const prior=await snap(`${t.key}-prior`);
  assert.equal(prior.fields[0],row(t.last));
  await clear();
  if(t.route==='rail')await tab('Slides');
  if(t.route==='top-closed')await sidebar(false);
  const before=await snap(`${t.key}-before`);
  assert(!before.selected.length && !named(before.fields[0]) && before.zoom===t.zoom);
  before.ranking=rank(spec.boards,pose.chosen,t.zoom,view,before.plates,orders.slides);
  const probe={browser,out,boards:spec.boards,view,pose,before,wheel:pan};
  const entryRecovery=reveal?await reveal.revealCamera({
    ...probe,key:`${t.key}-entry`,after:before,entry:true
  }):null;
  if(reveal)await json(out,`${t.key}.entry-recovery.json`,entryRecovery);
  const launchInput=await cast.watch(browser,join(out,`${t.key}-launch`),()=>ctrl(t.route==='rail'?'Present':'Start presentation'),620);
  const stage=await snap(`${t.key}-stage`);
  assert(stage.playing&&launchInput.events.some(e=>e.trusted));
  const shown=Object.entries(stage.plates).sort((a,b)=>b[1].area-a[1].area)[0]?.[0];
  assert(shown,`${t.key}: colored board on settled stage`);
  const exitInput=await cast.watch(browser,join(out,`${t.key}-escape`),()=>press('Escape'),660);
  const after=await snap(`${t.key}-return`);
  assert(!after.playing && exitInput.events.some(e=>e.trusted && e.key==='Escape'));
  const returned=named(after.fields[0]);
  const recovery=reveal?await reveal.revealCamera({
    ...probe,key:t.key,after,entryFit:reveal.qualified(entryRecovery)?entryRecovery.fit:undefined
  }):null;
  if(reveal) {
    assert.equal(returned,shown,'Escape did not select the displayed board');
    assert.deepEqual((await fields()).slice(0,6).map(f=>f.value),after.fields,'reveal changed selection or content');
    await json(out,`${t.key}.recovery.json`,recovery);
  }
  let edit=null;
  if(returned && (reveal || ['gap-last-c','edge-pair','blank-split','gap-half'].includes(t.key))) {
    await press('ArrowRight');await sleep(230);
    const changed=(await fields()).slice(0,6).map(f=>f.value);
    await press('z',primary);await sleep(250);
    const undone=(await fields()).slice(0,6).map(f=>f.value);
    assert.equal(Number(changed[1]),Number(after.fields[1])+1);
    assert.deepEqual(undone,after.fields);
    edit={changed,undone};
  }
  const summary={case:t,pose,prior,before,stage,shown,after,returned:returned??null,edit};
  await json(out,`${t.key}.json`,summary);
  const r=before.ranking;
  console.log(t.key,JSON.stringify({source:pose.source,pan:pose.chosen,seen:Object.keys(before.plates),
    centre:r.center[0],edge:r.edge[0],raw:r.raw[0],ink:r.ink[0],last:t.last,shown,returned,z:after.zoom,
    recovered:reveal?[reveal.qualified(entryRecovery),reveal.qualified(recovery)]:undefined,
    composition:recovery?.model?.inspector?.residual}));
}

try {
  await browser.call('Page.enable');await viewport(browser,wide);await media(browser,false);
  const nav=await browser.call('Page.navigate',{url:`${origin}/`});assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,`location.origin==='${origin}' && document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && !!document.querySelector('[aria-label="Frame"]')`),'anonymous blank editor',24000);
  await observe(browser);
  const initial=await state();
  assert(/untitled\.pen/i.test(initial.text) && !initial.controls.some(c=>c.role==='treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert(!(await state()).online);
  await evaluate(browser,`window.r48Wheels=[];addEventListener('wheel', e=>r48Wheels.push({
    at:e.timeStamp,dx:e.deltaX,dy:e.deltaY,trusted:e.isTrusted}),{capture:true,passive:true});`);
  await sleep(350);await author();
  await viewport(browser,view);await sidebar(true);await tab('Layers');
  const list=async()=>(await state()).controls.filter(c=>c.role==='treeitem').map(c=>named(c.label)).filter(Boolean);
  const layers=await list();await tab('Slides');const slides=await list();
  for(const b of [layers,slides])assert.deepEqual([...b].sort(),['A','B','C']);
  const orders={layers,slides,creation:spec.order};
  await json(out,'environment.json',{view,spec,orders,browser:browser.meta});
  cast=await openScreencast(out,origin);
  for(const t of pick){await run(t,orders);}
  await json(out,'complete.json',{view,spec,orders,cases:pick.map(t=>t.key),offline:!(await state()).online});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null),fields:await fields().catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
