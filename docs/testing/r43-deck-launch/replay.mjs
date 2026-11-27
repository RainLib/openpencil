#!/usr/bin/env node
// Exercise the actual file-bound release editor and retain trusted events,
// stage screenshots, editor focus, canonical document and frame receipts.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, realpath, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { click, clickControl, evaluate, key, observe, openScreencast, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';

const [url, path, folder, size, lane, ...options] = process.argv.slice(2);
assert(url && path && folder && ['wide','narrow'].includes(size) && ['before','after','reopened'].includes(lane),
  'Usage: replay.mjs http://127.0.0.1:PORT /scratch/deck.op /new-output wide|narrow before|after|reopened [--reduce] [--save]');
const origin = new URL(url);
assert(origin.protocol==='http:' && origin.hostname==='127.0.0.1' && origin.pathname==='/');
const out=resolve(folder), view=size==='wide' ? wide : narrow;
const reduce=options.includes('--reduce'), save=options.includes('--save');
const source=fileURLToPath(new URL('./two-positions.op',import.meta.url));
const root=await realpath(fileURLToPath(new URL('../../../',import.meta.url)));
const file=await realpath(path);
assert(!file.startsWith(root+'/'));
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const sourceHash=hash(await readFile(source)), originalHash=hash(await readFile(file));
if (lane!=='reopened') assert.equal(originalHash,sourceHash);
const mtime=(await stat(file)).mtimeMs;
const get=async route=>{
  const response=await fetch(new URL(route,origin));
  assert(response.ok,route);
  return response.json();
};
const readDoc=()=>get('/api/mcp/document');
const pages=d=>d.document.pages;
const docBoards=d=>pages(d)[0].children;
assert((await get('/api/mcp/server')).fileBound);
const authored=await readDoc();
assert(isScratchDeck(authored));
function isScratchDeck(d) {
  return d.scenario==='slides' && d.activePageIndex===0 && docBoards(d).map(c=>c.id).join()==='r43-a,r43-b';
}
await mkdir(out);
const browser=await openChrome(chrome,out);
const state=()=>snapshot(browser);
const point=(x,y)=>click(browser,x,y);
const control=name=>clickControl(browser,name);
const press=(name,mod)=>key(browser,name,mod);
const primary=process.platform==='darwin' ? 4 : 2;
const tabs=s=>s.controls.filter(c=>c.label==='Slides' || c.label==='Layers');
const playing=s=>s.controls.some(c=>c.label==='Exit presentation');
const probe=(fn,...args)=>evaluate(browser,`r15.${fn}(${args.map(x=>JSON.stringify(x)).join(',')})`);
const ledger={};
let cast;

async function frame(name) {
  await shot(browser,join(out,`${name}.png`));
  const s=await state();
  await json(out,`${name}.json`,{...s,wheels:await evaluate(browser,'r43Wheel')});
  return s;
}

async function scene(name, action, time=660) {
  await probe('start',name,false);
  const rec=await cast.watch(browser,join(out,name),action,time);
  const trace=await probe('stop');
  assert(rec.events.some(e=>e.trusted),name);
  await json(out,`${name}.bridge.json`,trace);
  if (lane!=='before' && /-(launch|return|flip)$/.test(name)) {
    // The top-bar hover can paint the *editor* while Chrome is still
    // dispatching the click. Keep that receipt, but start the Deck gate at
    // the trusted event's delivery (keydown, top-bar press, rail release).
    const event=name.endsWith('-launch') && !name.startsWith('key-')
      ? name.startsWith('top-') ? 'mousedown' : 'mouseup' : 'keydown';
    const boundary=trace.events.find(e=>e.trusted&&e.type===event)?.entry;
    assert(boundary!==undefined,name);
    const stamps=trace.submits.filter(f=>f.begin>=boundary).map(f=>f.raf?.time);
    assert(stamps.length>0,name);
    assert(stamps.every(t=>t!==undefined),`${name}: outside rAF`);
    assert.equal(stamps.length,new Set(stamps).size,`${name}: duplicate rAF submit`);
  }
  return frame(name);
}

async function idle(name) {
  await probe('start',name,false);
  await sleep(360);
  const trace=await probe('stop');
  assert.equal(trace.submits.length,0,name);
  await json(out,`${name}.bridge.json`,trace);
}

async function wheel(dy, zoom=false) {
  for (let i=0;i<8;i++) {
    await browser.call('Input.dispatchMouseEvent',{type:'mouseWheel',x:520,y:160,
      deltaX:zoom ? 0 : i%2 ? -2 : 2,deltaY:dy/8,modifiers:zoom ? 2 : 0});
    await sleep(18);
  }
  await sleep(345);
}

async function choose(board, route) {
  await control('Layers');
  if (board) await control(`Frame ${board==='A' ? 1 : 2}`);
  else await point(520,114);
  await sleep(235);
  const rows=(await state()).controls.filter(c=>c.role==='treeitem' && c.selected==='true');
  assert.deepEqual(rows.map(c=>c.label),board ? [`Frame ${board==='A' ? 1 : 2}`] : []);
  if (route==='rail') await control('Slides');
  await sleep(240);
}

async function launch(route) {
  if (route==='key') return press('Enter',primary);
  if (route==='rail') {
    const item=(await state()).controls.find(c=>(c.label??c.text)==='Present' && c.rect[1]>100);
    return item ? point(item.rect[0]+item.rect[2]/2,item.rect[1]+item.rect[3]/2) : point(100,view[1]-128);
  }
  const item=(await state()).controls.find(c=>c.rect[1]<52 && /preview|present|play/i.test(c.label ?? c.text));
  return item ? point(item.rect[0]+item.rect[2]/2,item.rect[1]+item.rect[3]/2) : point(view[0]-34,26);
}

async function exercise(name, route, {flip=false, edit=false, focus=false}={}) {
  await frame(`${name}-before`);
  const initial=await readDoc();
  const gp=await scene(`${name}-launch`,()=>launch(route));
  assert(playing(gp) && !tabs(gp).length,name);
  assert(gp.controls.some(c=>c.label==='Next slide' && !c.disabled));
  assert(gp.controls.some(c=>c.label==='Previous slide' && !c.disabled));
  await idle(`${name}-deck-idle`);
  if (flip) await scene(`${name}-flip`,()=>press('ArrowRight'),280);
  if (focus) {
    await press('Tab');
    assert.equal((await state()).focus?.label,'Exit presentation');
  }
  const back=await scene(`${name}-return`,()=>press('Escape'));
  assert(!playing(back) && tabs(back).length===2,name);
  if (focus) assert.equal(back.focus?.label,'Canvas');
  await idle(`${name}-editor-idle`);
  assert.deepEqual(await readDoc(),initial,`${name}: passive Play wrote canonical state`);
  let changed=null;
  if (edit) {
    await scene(`${name}-nudge`,()=>press('ArrowRight'),380);
    // Live Sync can publish the canvas edit after the compositor has shown
    // it. Wait for the canonical receipt before identifying the nudge target.
    const nudged=await waitFor(async()=>{const d=await readDoc(); return d.version>initial.version && d;},
      `${name}: unchanged canonical version`,2100).catch(error=>{
        if (lane!=='before') throw error;
        return readDoc();
      });
    const moved=docBoards(nudged).filter((b,i)=>b.x!==docBoards(initial)[i].x);
    if (moved.length) {
      assert.equal(moved.length,1);
      const before=docBoards(initial).find(b=>b.id===moved[0].id);
      assert.equal(moved[0].x,before.x+1);
      changed=moved[0].id;
      await scene(`${name}-undo`,()=>press('z',primary),380);
      await waitFor(async()=>JSON.stringify(pages(await readDoc()))===JSON.stringify(pages(initial)),
        'one Undo did not restore the document');
    } else {
      assert.deepEqual(pages(nudged),pages(initial));
    }
  }
  assert.equal(hash(await readFile(file)),originalHash);
  assert.equal((await stat(file)).mtimeMs,mtime);
  ledger[name]={route,focus:back.focus,changed,passiveVersion:initial.version};
  console.log(name,changed,back.focus?.tag,back.focus?.label);
}

async function prepare() {
  const nav=await browser.call('Page.navigate',{url:origin.origin+'/pkg/r27.html?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,'window.r11?.ready||window.r11?.error'),'CanvasKit mount',30000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await evaluate(browser,`window.r43Wheel=[];addEventListener('wheel',e=>r43Wheel.push({time:e.timeStamp, trusted:e.isTrusted,
    dx:e.deltaX,dy:e.deltaY,ctrl:e.ctrlKey,x:e.clientX,y:e.clientY}),{capture:true,passive:true});`);
  await waitFor(async()=>(await state()).controls.some(c=>c.label==='Frame 1'),'fixture binding',18000);
  await sleep(420);
  const context=await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,view);
  assert(context.canvasKitGpu && context.glVersion);
  assert.equal((await state()).reduced,reduce);
  await json(out,'environment.json',{context,build:await get('/pkg/r27-build.json'),browser:browser.meta,lane,reduce});
  cast=await openScreencast(out,origin.origin);
}

try {
  await browser.call('Page.enable');
  await viewport(browser,view);
  await media(browser,reduce);
  await prepare();
  await frame('editor-initial');
  if (lane==='reopened') {
    await choose('A','rail');
    await exercise('reopened','rail',{flip:true});
  } else {
    await choose('A','rail');
    await wheel(1_664);
    await exercise('rail-a-sees-b','rail',{edit:true,focus:true});
    // Restore each posed case from a fresh mount of the untouched copy.
    for (const route of reduce || options.includes('--probe') ? [] : ['top','key']) {
      cast.close();
      await prepare();
      await choose('A',route);
      await wheel(1_664);
      await exercise(`${route}-a-sees-b`,route,{edit:true});
    }
    if (!reduce && !options.includes('--probe')) {
      for (const route of ['rail','key']) {
        cast.close();
        await prepare();
        await choose('B',route);
        await wheel(-256);
        await exercise(`${route}-b-sees-a`,route,{edit:true,flip:route==='key'});
      }
      for (const [route,test,steps] of [['rail','none-sees-b',1_664],['top','none-sees-b',1_664],['rail','neither',3_670]]) {
        cast.close();
        await prepare();
        await wheel(steps);
        await choose(null,route);
        await exercise(`${route}-${test}`,route,{edit:true});
      }
      cast.close();
      await prepare();
      await choose('B','rail');
      await wheel(-256);
      await wheel(-55,true);
      await exercise('rail-b-zoom-flip','rail',{edit:true,flip:true});
    }
    if (save) {
      assert.equal(lane,'after');
      await control('File menu');
      await waitFor(async()=>(await state()).controls.some(c=>c.label==='Save'),'File → Save');
      await scene('save',()=>control('Save'),430);
      await waitFor(async()=>(await stat(file)).mtimeMs>mtime,'explicit Save did not write');
      const saved=JSON.parse(await readFile(file,'utf8'));
      assert.deepEqual(saved.pages,pages(authored));
      assert.equal(saved.editorMeta.scenario,'slides');
      assert.equal(saved.editorMeta.activePageIndex,0);
    }
  }
  assert.equal(hash(await readFile(source)),sourceHash);
  await json(out,'complete.json',{view,lane,reduce,sourceHash,originalHash,finalHash:hash(await readFile(file)),ledger});
} catch (error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
