#!/usr/bin/env node
// Drive the actual loopback CanvasKit editor on a scratch fixture.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,realpath,stat} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {click,clickControl,evaluate,key,observe,openScreencast,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,media,narrow,viewport,wide} from '../r32-presentation-camera/capture.mjs';
import {cases,controls,draft} from './matrix.mjs';
import {photograph,rank,rimDestination,translation} from './optics.mjs';
import {launchPredictions,returnPrediction,returnResiduals} from './models.mjs';

const [url,scratch,folder,name,width,...flags]=process.argv.slice(2);
assert(folder&&['west','east'].includes(name)&&['wide','narrow'].includes(width),
  'Usage: replay.mjs http://127.0.0.1:PORT /scratch/deck.op /new-output west|east wide|narrow [--fixed] [--reduce] [--case=KEY|--compat] [--save|--reopened] [--r54=fit|composition]');
const view=width==='wide'?wide:narrow, spec=draft(name),out=resolve(folder);
const origin=new URL(url);
assert(origin.protocol==='http:'&&origin.hostname==='127.0.0.1'&&origin.pathname==='/');
const source=fileURLToPath(new URL(`./${name}.op`,import.meta.url));
const file=await realpath(scratch);
assert(!file.startsWith(await realpath(fileURLToPath(new URL('../../../',import.meta.url)))+'/'));
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const authored=await readFile(source), original=await readFile(file), digest=hash(authored);
const fixed=flags.includes('--fixed'), save=flags.includes('--save'), reopened=flags.includes('--reopened');
const recoveryMode=flags.find(f=>f.startsWith('--r54='))?.slice(6);
assert(!recoveryMode||(['fit','composition'].includes(recoveryMode)&&fixed));
const reveal=recoveryMode?await import('../r54-blank-return/wheel-reveal.mjs'):null;
assert(!(save&&reopened));
if(reopened)assert.deepEqual(JSON.parse(original).pages,JSON.parse(authored).pages);
else assert.equal(hash(original),digest);
const mtime=(await stat(file)).mtimeMs;
const reduced=flags.includes('--reduce');
const compat=flags.includes('--compat');
if(compat)assert(name==='east'&&!reduced&&!save);
const chosen=flags.find(f=>f.startsWith('--case='))?.slice(7);
const maskCases=['inside-large-edge','gap-last-b','gap-last-c','gap-clear-chrome','gap-half','edge-only-open',
  'edge-only-clear','blank-split-certified','blank-other-side','edge-pair'];
const pick=reveal?(await import('../r54-blank-return/matrix.mjs')).returnCases(name)
  .filter(t=>chosen?t.key===chosen:!reduced||t.key==='blank-split-certified'):
  cases(name).concat(controls(name)).filter(t=>chosen?t.key===chosen:
    reduced||reopened||compat?t.key==='gap-last-c':maskCases.includes(t.key));
assert(pick.length);
const get=async p=>{const resp=await fetch(new URL(p,origin));assert(resp.ok,p);return resp.json();};
const doc=()=>get('/api/mcp/document');
const pages=d=>d.document.pages;
assert((await get('/api/mcp/server')).fileBound);
assert((await doc()).scenario==='slides');

await mkdir(out);
const browser=await openChrome(chrome,out);
const control=name=>clickControl(browser,name);
const point=(x,y)=>click(browser,x,y);
const press=(name,m)=>key(browser,name,m);
const state=()=>snapshot(browser);
const has=(s,name)=>s.controls.some(c=>c.label===name||c.text===name);
const play=s=>has(s,'Exit presentation');
const sidebarOn=s=>has(s,'Layers');
const selectRows=s=>s.controls.filter(c=>c.role==='treeitem'&&c.selected==='true').map(c=>c.label);
const zoomLabel=s=>s.controls.find(c=>/^\d+(\.\d+)?%$/.test(c.label??''))?.label;
const probe=(fn,...args)=>evaluate(browser,`r15.${fn}(${args.map(x=>JSON.stringify(x)).join(',')})`);
const primary=process.platform==='darwin'?4:2;
let cast;

async function shot(tag,s,selected=false) {
  const side=sidebarOn(s), toggle=s.controls.find(c=>c.label==='Sidebar');
  const mask={left:side?toggle.rect[0]-12:0,right:selected?view[0]-229:view[0],top:52};
  return {plates:await photograph(browser,tag?join(out,`${tag}.png`):null,mask),mask,
    zoom:Number(zoomLabel(s)?.slice(0,-1))/100||null,focus:s.focus,selected:selectRows(s),sidebar:side};
}

async function sidebar(open) {
  if(sidebarOn(await state())!==open) {await control('Sidebar');await sleep(405);assert.equal(sidebarOn(await state()),open);}
}

async function layers() {if(!(await state()).controls.some(c=>c.label==='Layers'&&c.pressed==='true')) {await control('Layers');await sleep(265);}}

async function select(id) {
  await control(`R48 ${id}`);
  await waitFor(async()=>selectRows(await state()).join(',')===`R48 ${id}`,`select layer ${id}`);
}

async function clear() {
  if(!selectRows(await state()).length)return;
  await press('Escape');await sleep(240);
  if(selectRows(await state()).length) {
    const {plates}=await shot(null,await state(),true);
    const x=526;
    const y=[101,view[1]-88,235,350,681,550].find(y=>Object.values(plates).every(({bounds:[l,t,r,b]})=>x<l-3||x>r+3||y<t-3||y>b+3));
    assert(y!==undefined,'editor blank click');
    await point(x,y);await sleep(330);
  }
  assert.deepEqual(selectRows(await state()),[],'the editor is not unselected');
}

async function zoom(item) {
  const label=zoomLabel(await state());assert(label,'zoom trigger');
  if(item==='Zoom to '+label)return;
  await control(label);await sleep(190);
  const target=(await state()).controls.find(c=>c.label?.startsWith(item)||c.text.startsWith(item));
  assert(target,`zoom option ${item}`);
  await point(target.rect[0]+target.rect[2]/2,target.rect[1]+target.rect[3]/2);
  await sleep(405);
}

async function wheel(dx,dy) {
  const count=Math.max(4,Math.ceil(Math.max(Math.abs(dx),Math.abs(dy))/(reveal?90:150)));
  for(let i=0;i<count;i++) {
    // Chromium classifies the two-axis trackpad lane separately from the
    // vertical mouse-wheel zoom command. Alternate the tiny unused axis.
    await browser.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:518,y:453,deltaX:dx?dx/count:i%2?-2:2,deltaY:dy/count,modifiers:0});
    if(reveal) {
      await evaluate(browser,'new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    } else await sleep(15);
  }
  await sleep(290);
}

const gains=new Map();
async function aim(t) {
  await sidebar(true);await layers();await select('A');
  await zoom('Zoom to selection');await clear();await sidebar(false);
  await zoom(`Zoom to ${100*t.zoom}%`);
  let here=translation(await photograph(browser),spec.boards,t.zoom,view);
  assert(here,`${t.key}: initial open canvas pose`);
  if(!gains.has(t.zoom)) {
    const from=here;await wheel(144,120);
    here=translation(await photograph(browser),spec.boards,t.zoom,view);
    assert(here,'measured trackpad step');
    const gain=here.map((p,i)=>(from[i]-p)/[144,120][i]);
    assert(gain.every(x=>x>.2&&x<2));gains.set(t.zoom,gain);
    await json(out,`calibration-${t.zoom}.json`,{from,here,gain,input:[144,120]});
  }
  const gain=gains.get(t.zoom), target=t.center.map((p,i)=>view[i]/2-p*t.zoom);
  const expected=rank(spec.boards,target,t.zoom,view,{},spec.order);
  const blank=t.certify&&!expected.raw.length;
  const rim=rimDestination(expected.projected,view);
  const destination=blank?target.map((p,i)=>p+rim[i]):target;
  await wheel(...here.map((p,i)=>(p-destination[i])/gain[i]));
  let plates=await photograph(browser,join(out,`${t.key}-open.png`));
  let measured=translation(plates,spec.boards,t.zoom,view);
  if(measured&&Math.max(...measured.map((p,i)=>Math.abs(p-destination[i])))>3) {
    await wheel(...measured.map((p,i)=>(p-destination[i])/gain[i]));
    plates=await photograph(browser,join(out,`${t.key}-open.png`));
    measured=translation(plates,spec.boards,t.zoom,view);
  }
  if(blank) {
    assert(measured,`${t.key}: independent visible rim`);
    const witness=measured;
    await photograph(browser,join(out,`${t.key}-witness.png`));
    const leg=witness.map((p,i)=>(p-target[i])/gain[i]);
    await wheel(...leg);assert.equal(Object.keys(await photograph(browser)).length,0);
    await wheel(...leg.map(d=>-d));
    const reversed=translation(await photograph(browser,join(out,`${t.key}-reverse.png`)),spec.boards,t.zoom,view);
    assert(reversed&&Math.max(...reversed.map((p,i)=>Math.abs(p-witness[i])))<=4,'rim reverse drift');
    await wheel(...leg);
    plates=await photograph(browser,join(out,`${t.key}-open.png`));
    return {target,measured:null,gain,open:plates,chosen:target,source:'reversible rim',witness,reversed,leg};
  }
  return {target,measured,gain,open:plates,chosen:measured??target,source:measured?'pixel-axes':'wheel projection'};
}

async function segment(name,action,boundary,settle=630) {
  await probe('start',name,false);
  const trace=await cast.watch(browser,join(out,name),action,settle);
  const bridge=await probe('stop');await json(out,`${name}.bridge.json`,bridge);
  const event=bridge.events.find(e=>e.trusted&&e.type===boundary);
  assert(event&&trace.events.some(e=>e.trusted),name);
  const submits=bridge.submits.filter(f=>f.begin>=event.entry);
  if(boundary!=='mousedown' || name.endsWith('-launch')) {
    assert(submits.length && submits.every(x=>x.raf),name);
    assert.equal(submits.length,new Set(submits.map(x=>x.raf.time)).size,`${name} repeated rAF`);
  }
  return {submits:submits.length,beforeDelivery:bridge.submits.length-submits.length,observerRaf:bridge.raf.length};
}

async function idle(name) {
  await probe('start',name,false);await sleep(330);const trace=await probe('stop');
  await json(out,`${name}.bridge.json`,trace);assert.equal(trace.submits.length,0,name);
}

async function run(t) {
  await evaluate(browser,'r48Wheels.length=0');
  const pose=await aim(t);
  await sidebar(true);await layers();await select(t.last);
  await clear();
  if(t.route==='rail') {await control('Slides');await sleep(255);}
  else if(t.route==='top-closed')await sidebar(false);
  const before=await shot(`${t.key}-before`,await state());
  assert.equal(before.zoom,t.zoom);assert.deepEqual(before.selected,[]);
  const probeArgs={browser,out,boards:spec.boards,view,pose,before,wheel};
  const entryRecovery=reveal?await reveal.revealCamera({
    ...probeArgs,key:`${t.key}-entry`,after:before,entry:true
  }):null;
  if(reveal) {
    await json(out,`${t.key}.entry-recovery.json`,entryRecovery);
    assert(reveal.qualified(entryRecovery),`${t.key}: qualified pre-launch camera`);
  }
  const ranks=rank(spec.boards,pose.chosen,t.zoom,view,before.plates,spec.order);
  const initial=await doc();
  const route=t.route==='rail'?()=>point(100,view[1]-128):()=>point(view[0]-34,26);
  const entry=await segment(`${t.key}-launch`,route,t.route==='rail'?'mouseup':'mousedown');
  const started=await state();assert(play(started));
  const stage=await shot(`${t.key}-stage`,started);
  const shown=Object.keys(stage.plates)[0];assert.equal(Object.keys(stage.plates).length,1);
  const models=launchPredictions(ranks,before.mask.left,view,spec.order,t.last);
  if(pose.source!=='wheel projection') {
    assert.equal(shown,models.winner[fixed?'strip':'fullCenter'],`${t.key}: verified launch model`);
  }
  await idle(`${t.key}-stage-idle`);
  const focusCheck=t.key==='gap-last-c'||!!reveal;
  if(focusCheck) {await press('Tab');assert.equal((await state()).focus?.label,'Exit presentation');}
  const exit=await segment(`${t.key}-escape`,()=>press('Escape'),'keydown',650);
  const ended=await state();assert(!play(ended));
  const after=await shot(`${t.key}-return`,ended,true);
  if(focusCheck)assert.equal(after.focus?.label,'Canvas');
  const recovery=reveal?await reveal.revealCamera({
    ...probeArgs,key:t.key,after,entryFit:entryRecovery.fit
  }):null;
  if(reveal) {
    await json(out,`${t.key}.recovery.json`,recovery);
    assert(reveal.qualified(recovery),`${t.key}: qualified return camera`);
    if(recoveryMode==='composition') {
      const error=recovery.model.inspector.residual;
      assert(Math.abs(error.zoom)<.012 && Math.max(...error.pan.map(Math.abs))<=6,`${t.key}: recovered return pose`);
    }
  }
  const remit=returnPrediction(ranks,before.mask.left,view,t.zoom);
  const residuals=returnResiduals(after,remit,view);
  const returnsComposition=remit.editable(shown);
  if(fixed&&pose.source==='pixel-axes'&&returnsComposition) {
    assert(Math.abs(after.zoom-remit.zoom)<.011,`${t.key}: return zoom`);
    assert(after.plates[shown],`${t.key}: returned board has actual screen pixels`);
    // Surviving fill edges differ by stroke coverage, labels or clipping.
    const matches=residuals.filter(r=>r.id===shown&&Math.abs(r.residual)<=3);
    assert(matches.length>=2,`${t.key}: return camera composition`);
  } else if(fixed&&!returnsComposition&&recoveryMode!=='composition') {
    assert(after.plates[shown],`${t.key}: blank exit must expose an editing target`);
  }
  await idle(`${t.key}-editor-idle`);
  assert.deepEqual(await doc(),initial,`${t.key}: Play must not mutate document`);
  await press('ArrowRight');
  const nudged=await waitFor(async()=>{const d=await doc();return d.version>initial.version&&d;},'visible editor nudge');
  const a=pages(initial)[0].children,b=pages(nudged)[0].children;
  const changes=b.filter((x,i)=>x.x!==a[i].x);
  assert.equal(changes.length,1);assert.equal(changes[0].x,a.find(x=>x.id===changes[0].id).x+1);
  assert.equal(changes[0].id,`r48-${shown.toLowerCase()}`);
  await press('z',primary);
  await waitFor(async()=>JSON.stringify(pages(await doc()))===JSON.stringify(pages(initial)),'one real Undo');
  assert.equal(hash(await readFile(file)),hash(original));assert.equal((await stat(file)).mtimeMs,mtime);
  const row={case:t,pose,before,ranks,models,shown,stage,after,entry,exit,edited:changes[0].id,
    returnPrediction:{zoom:remit.zoom,projected:remit.projected,editable:returnsComposition,residuals},
    wheels:await evaluate(browser,'r48Wheels')};
  await json(out,`${t.key}.json`,row);
  console.log(t.key,JSON.stringify({shown,returned:after.plates,zoom:after.zoom,entry,exit}));
}

async function compatibility() {
  // On the mirrored gap, working-band fallback would launch A, but a
  // genuine B selection must win and same-board Escape must keep its pose.
  await aim({...cases(name).find(t=>t.key==='gap-last-c'),key:'compat'});
  await sidebar(true);await layers();await select('B');await sleep(320);
  const initial=await doc();
  const editor=await shot('compat-editor',await state(),true);
  const sample=async (tag,id)=>{
    const s=await state();assert(play(s),tag);
    const row=await shot(tag,s);
    assert.deepEqual(Object.keys(row.plates),[id],tag);
    return row.plates[id].bounds;
  };
  const cmd=(tag,key,modifier)=>segment(`compat-${tag}`,()=>press(key,modifier),'keydown',700);
  await cmd('selected-launch','Enter',primary);
  const fit=await sample('compat-selected-b-fit','B');
  await cmd('actual','1');
  const actual=await sample('compat-selected-b-100','B');
  assert(Math.abs(actual[2]-actual[0]-260)<=2 && Math.abs(actual[3]-actual[1]-300)<=2);
  await cmd('wrap-right','ArrowRight');
  const wrap=await sample('compat-wrapped-a-100','A');
  assert(Math.abs(wrap[2]-wrap[0]-630)<=2 && Math.abs(wrap[3]-wrap[1]-420)<=2);
  await cmd('wrap-left','ArrowLeft');
  assert.deepEqual(await sample('compat-wrapped-b-100','B'),actual);
  await cmd('reset-fit','0');
  assert.deepEqual(await sample('compat-restored-b-fit','B'),fit);
  await press('Tab');
  assert.equal((await state()).focus?.label,'Exit presentation');
  await cmd('return','Escape');
  const back=await shot('compat-editor-return',await state(),true);
  assert.deepEqual(back.plates,editor.plates);
  assert.deepEqual(back.selected,['R48 B']);assert.equal(back.zoom,editor.zoom);assert.equal(back.focus?.label,'Canvas');
  await idle('compat-editor-idle');
  assert.deepEqual(await doc(),initial);
  await json(out,'compatibility.json',{fit,actual,wrap,editor,back});
}

try {
  await browser.call('Page.enable');await viewport(browser,view);await media(browser,reduced);
  const nav=await browser.call('Page.navigate',{url:origin.origin+'/pkg/r48.html?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,'window.r11?.ready||window.r11?.error'),'CanvasKit mount',30000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await evaluate(browser,`window.r48Wheels=[];addEventListener('wheel',e=>r48Wheels.push({
    dx:e.deltaX,dy:e.deltaY,at:e.timeStamp,trusted:e.isTrusted}),{capture:true,passive:true});`);
  await waitFor(async()=>(await state()).controls.some(c=>c.label==='R48 A'),'scratch binding',18000);
  await sleep(480);
  const context=await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,view);assert(context.canvasKitGpu&&context.glVersion);
  assert.equal((await state()).reduced,reduced);
  await json(out,'environment.json',{context,build:await get('/pkg/r48-build.json'),browser:browser.meta,spec,reduced,fixed});
  cast=await openScreencast(out,origin.origin);
  for(const t of pick)await run(t);
  if(compat)await compatibility();
  if(save) {
    await control('File menu');
    await waitFor(async()=>has(await state(),'Save'),'explicit File → Save');
    await cast.watch(browser,join(out,'explicit-save'),()=>control('Save'),600);
    await waitFor(async()=>(await stat(file)).mtimeMs>mtime,'scratch save mtime');
    const stored=JSON.parse(await readFile(file));
    assert.deepEqual(stored.pages,JSON.parse(authored).pages);
    assert.equal(stored.editorMeta.scenario,'slides');
  }
  assert.equal(hash(await readFile(source)),digest);
  await json(out,'complete.json',{view,name,reduced,fixed,save,reopened,compat,recoveryMode,cases:pick.map(t=>t.key),digest,
    original:hash(original),final:hash(await readFile(file)),mtime:await stat(file).then(s=>s.mtimeMs)});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await photograph(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {cast?.close();await Promise.race([browser.close(),sleep(3500)]);}
process.exit(0);
