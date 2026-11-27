#!/usr/bin/env node
// Run the actual file-bound release editor and preserve every submit receipt.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, realpath, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { click, clickControl, evaluate, key, observe, openScreencast, shot, snapshot } from '../r27-presentation/capture.mjs';
import { chrome, json, media, narrow, viewport, wide } from '../r32-presentation-camera/capture.mjs';

const [url, scratch, dest, size, variant, ...options] = process.argv.slice(2);
assert(url && scratch && dest && ['wide','narrow'].includes(size) && ['before','after'].includes(variant),
  'Usage: node replay.mjs http://127.0.0.1:PORT /scratch/deck.op /new-output wide|narrow before|after [--reduce] [--stacks]');
const base = new URL(url);
assert(base.protocol==='http:' && base.hostname==='127.0.0.1' && base.pathname==='/');
const out = resolve(dest);
const view = size==='wide' ? wide : narrow;
const other = size==='wide' ? narrow : wide;
const reduced = options.includes('--reduce');
const stacks = options.includes('--stacks');
const repo = await realpath(fileURLToPath(new URL('../../../',import.meta.url)));
const fixture = join(repo,'docs/testing/r27-presentation/two-slides.op');
const deck = await realpath(scratch);
assert(!deck.startsWith(repo+'/'));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const initialHash = hash(await readFile(deck));
const initialMtime = (await stat(deck)).mtimeMs;
assert.equal(initialHash,hash(await readFile(fixture)));
const get = async path => {
  const resp = await fetch(new URL(path,base));
  assert(resp.ok,path);
  return resp.json();
};
const doc = () => get('/api/mcp/document');
const pages = view => view.document.pages;
const x = view => pages(view)[0].children[0].children[0].x;
assert((await get('/api/mcp/server')).fileBound);
assert.equal((await doc()).scenario,'slides');
await mkdir(out);
const browser = await openChrome(chrome,out);
const state = () => snapshot(browser);
const control = name => clickControl(browser,name);
const point = (x,y) => click(browser,x,y);
const press = (name,mods) => key(browser,name,mods);
const primary = process.platform==='darwin' ? 4 : 2;
const launch = () => press('Enter',primary);
const playing = s => s.controls.some(c=>c.label==='Exit presentation');
const bridge = (method,...args) => evaluate(browser,`r15.${method}(${args.map(x=>JSON.stringify(x)).join(',')})`);
let cast;

async function segment(name,action,ms=680) {
  await bridge('start',name,stacks);
  const events = await cast.watch(browser,join(out,name),action,ms);
  const frames = await bridge('stop');
  assert(events.events.some(e=>e.trusted),name);
  await json(out,`${name}.bridge.json`,frames);
  const inRaf = frames.submits.filter(s=>s.raf);
  if (!stacks && variant==='after') {
    assert.equal(inRaf.length,frames.submits.length, `${name}: outside rAF`);
    assert.equal(new Set(inRaf.map(s=>s.raf.time)).size,inRaf.length,`${name}: duplicate in one rAF`);
  }
  await shot(browser,join(out,`${name}.png`));
  const s = await state();
  console.log(name, frames.submits.length, 'submits', frames.submits.length-inRaf.length, 'outside rAF');
  return s;
}

async function idle(name) {
  await bridge('start',name,false);
  await sleep(400);
  const frames = await bridge('stop');
  await json(out,`${name}.bridge.json`,frames);
  assert.equal(frames.submits.length,0,name);
}

async function prepare(browser) {
  await browser.call('Page.enable');
  await viewport(browser,view);
  await media(browser,reduced);
  const nav = await browser.call('Page.navigate',{url:base.origin+'/pkg/r27.html?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,'window.r11?.ready||window.r11?.error'),'CanvasKit did not mount',28000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await waitFor(async()=> (await state()).controls.some(c=>c.label==='Rectangle A'),'deck did not bind');
  assert.equal((await state()).reduced,reduced);
  const context = await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,view);
  assert(context.canvasKitGpu && context.glVersion);
  await json(out,'environment.json',{variant,reduced,context,browser:browser.meta,build:await get('/pkg/r27-build.json'),
    probe:await get('/pkg/r32-probe-manifest.json')});
  await control('Rectangle A');
  await control('Slides');
  // Match the initial reduced-motion setup from R32. No network request
  // or event is delayed in order to obtain a favorable submission count.
  const before = await doc();
  await sleep(420);
  assert.deepEqual(await doc(),before,'file bind still changing');
  await shot(browser,join(out,'editor-original.png'));
  cast = await openScreencast(out,base.origin);
  return before;
}

try {
  const before = await prepare(browser);
  if (stacks) {
    await segment('entry-1',launch);
  } else {
    for (let n=1;n<=(reduced ? 2 : 3);n++) {
      assert(playing(await segment(`entry-${n}`,launch)));
      if (n===1) await idle('play-idle');
      assert(!playing(await segment(`escape-${n}`,()=>press('Escape'))));
      if (n===1) await idle('editor-idle');
    }
    const afterPlay = await doc();
    assert.deepEqual(afterPlay,before,'Play and Escape changed the file-bound document');
    const returned = {};
    if (!reduced) {
      for (const delay of [65,155]) {
        const result = await segment(`interrupt-${delay}`,async()=>{
          await launch();
          await sleep(delay);
          await press('Escape');
        });
        assert(!playing(result));
      }
      await segment('resize-entry',async()=>{
        await launch();
        await sleep(105);
        await viewport(browser,other);
      });
      assert.deepEqual((await state()).viewport,other);
      await segment('resize-exit',async()=>{
        await press('Escape');
        await sleep(104);
        await viewport(browser,view);
      });
      assert.deepEqual((await state()).viewport,view);
      await segment('nav-entry',launch);
      await segment('actual',()=>press('1'));
      await segment('fit-reversal',async()=>{await press('0');await sleep(118);await press('1');});
      await segment('wrap-left',()=>press('ArrowLeft'),300);
      await segment('wrap-right',()=>press('ArrowRight'),300);
      await segment('end',()=>press('End'),300);
      await segment('home',()=>press('Home'),300);
      await press('Tab'); // first Play accessibility focus is Exit
      await sleep(70);
      assert.equal((await state()).focus?.label,'Exit presentation');
      returned.actualSize = (await segment('escape-actual',()=>press('Escape'))).focus;
      assert.equal(returned.actualSize?.label,'Canvas');
      await idle('editor-idle-2');
      // A quick key edit after the Escape must reach the destination editor.
      await segment('edit-entry',launch);
      await segment('early-edit',async()=>{await press('Escape');await sleep(103);await press('ArrowRight');});
    } else {
      await segment('early-edit',()=>press('ArrowRight'),390);
    }
    const nudged = await waitFor(async()=>{const d=await doc();return x(d)===59&&d;},'editor nudge missing');
    await segment('undo',()=>press('z',primary),470);
    const undone = await waitFor(async()=>{const d=await doc();return x(d)===58&&d;},'one Undo did not restore selection');
    assert.deepEqual(pages(undone),pages(before));
    assert.equal((await stat(deck)).mtimeMs,initialMtime);
    assert.equal(hash(await readFile(deck)),initialHash);
    if (!reduced) {
      // The empty white top strip belongs to Frame 1, above its child.
      // Select on the real editor rather than guessing a virtual tree row.
      await point(475,100);
      await press('ArrowRight');
      await waitFor(async()=>pages(await doc())[0].children[0].x===1, 'Frame 1 was not selected on the canvas');
      await press('z',primary);
      await waitFor(async()=>pages(await doc())[0].children[0].x===0, 'setup Undo did not restore Frame 1');
      await sleep(270);
      await shot(browser,join(out,'rail-origin.png'));
      let opened;
      if ((await state()).controls.some(c=>c.label==='Present' || c.text==='Present')) {
        opened = await segment('rail-entry',()=>control('Present'));
      } else {
        opened = await segment('rail-entry',()=>point(100,view[1]-128));
      }
      assert(playing(opened),'Slides → Present did not launch');
      await segment('rail-next',()=>press('ArrowRight'),360);
      const s = await segment('rail-return',()=>press('Escape'));
      assert(!playing(s),'Slides → Present did not return');
      if (variant==='after') {
        const current = await doc();
        await segment('rail-edit',()=>press('ArrowRight'),390);
        const altered = await waitFor(async()=>{
          const d=await doc();
          const touched = pages(d)[0].children.filter((item,i)=>item.x!==pages(current)[0].children[i].x);
          return touched.length===1 && touched[0].id;
        },'could not nudge returned board');
        assert.equal(altered,size==='wide' ? 'r27-board-a' : 'r27-board-b');
        await segment('rail-undo',()=>press('z',primary),450);
        await waitFor(async()=>JSON.stringify(pages(await doc()))===JSON.stringify(pages(current)),
          'Undo did not restore the returned board');
        returned.railEditableBoard = altered;
      }
    }
    assert.equal(hash(await readFile(fixture)),initialHash);
    assert.equal(hash(await readFile(deck)),initialHash);
    await json(out,'receipt.json',{view,reduced,variant,initialHash,initialMtime,returned,
      beforeVersion:before.version,afterPlayVersion:afterPlay.version,nudgeVersion:nudged.version,undoVersion:undone.version,finalVersion:(await doc()).version});
  }
} catch (error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
