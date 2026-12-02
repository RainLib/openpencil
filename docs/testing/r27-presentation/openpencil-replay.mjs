#!/usr/bin/env node
// Real CanvasKit/daemon Save replay. The source fixture is never opened for
// writing, and `/api/mcp/document` is used only for read-only receipts.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, realpath, stat, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';
import { click, clickControl, configure, evaluate, key, observe, openScreencast,
  shot, snapshot, viewport } from './capture.mjs';

const [url,path,dir,mode] = process.argv.slice(2);
assert(url && path && dir && ['before','after','reopened'].includes(mode),
  'Usage: node openpencil-replay.mjs http://127.0.0.1:PORT /scratch/deck.op /new-output before|after|reopened');
const origin = new URL(url);
assert(origin.protocol==='http:' && origin.hostname==='127.0.0.1' && origin.pathname==='/');
const out = resolve(dir);
const source = fileURLToPath(new URL('./two-slides.op',import.meta.url));
const repo = await realpath(dirname(fileURLToPath(new URL('../../../AGENTS.md',import.meta.url))));
const deck = await realpath(path);
assert(!deck.startsWith(repo+'/') && deck !== await realpath(source), 'use only a disposable copy');
await mkdir(out);
const request = async path => {
  const res = await fetch(new URL(path,origin));
  assert(res.ok,path);
  return res.json();
};
const readDoc = () => request('/api/mcp/document');
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const design = wire => wire.document.pages;
const editX = doc => design(doc)[0].children[0].children[0].x;
const original = await readFile(deck);
const originalSourceHash = sha(await readFile(source));
assert.equal((await request('/api/mcp/server')).fileBound,true);
const boot = await readDoc();
assert(boot.scenario==='slides' && boot.activePageIndex===0);
assert.equal(design(boot)[0].children[1].id,'r27-board-b');
assert.equal(editX(boot),58);
const chrome = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const browser = await openChrome(chrome,out);
const state = () => snapshot(browser);
const point = (x,y) => click(browser,x,y);
const button = name => clickControl(browser,name);
const press = (name,mod) => key(browser,name,mod);
const save = (name,d) => writeFile(join(out,name),JSON.stringify(d)+'\n');
const primary = process.platform === 'darwin' ? 4 : 2;
let cast;

async function one(name, action, duration=430) {
  const result = await cast.watch(browser,join(out,name),action,duration);
  assert(result.events.some(e=>e.trusted), `${name}: no trusted input`);
  await shot(browser,join(out,`${name}.png`));
  return state();
}
const controls = view => Object.fromEntries(view.controls.filter(c=>c.label).map(c=>[c.label,c]));
function deckChrome(view, previous, next) {
  const c=controls(view);
  assert(c['Exit presentation'] && !c.Layers && !c.Slides,'editor owns the stage');
  assert.equal(c['Previous slide'].disabled,previous,'Previous slide disabled');
  assert.equal(c['Next slide'].disabled,next,'Next slide disabled');
}

try {
  await configure(browser);
  const nav=await browser.call('Page.navigate',{url:origin.origin+'/pkg/r27.html?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await waitFor(()=>evaluate(browser,'r11?.ready||r11?.error'),'CanvasKit mount',28000);
  assert(!await evaluate(browser,'r11.error'),await evaluate(browser,'r11.error'));
  await observe(browser);
  await waitFor(async()=>controls(await state())['Rectangle A'],'real deck did not bind',18000);
  const context=await evaluate(browser,'r11.environment()');
  assert.deepEqual(context.viewport,viewport);
  assert.deepEqual(context.backing,[2596,2058]);
  assert(context.canvasKitGpu && context.glVersion);
  await save('environment.json',{context,browser:browser.meta.version,build:await request('/pkg/r27-build.json'),mode});
  const record = {};
  await button('Rectangle A');
  await button('Slides');
  await sleep(320);
  record.editorBefore = await state();
  await shot(browser,join(out,'editor-before.png'));
  cast = await openScreencast(out,origin.origin);

  // Initial bind can adopt the mounted document once. Take the Play baseline
  // after that normal setup, with two idle receipts before any Play input.
  const setup = await readDoc();
  await sleep(350);
  const before = await readDoc();
  assert.deepEqual(before,setup,'daemon did not settle before Play');
  assert.deepEqual(design(before),design(boot),'passive setup edited the deck');
  assert.equal(sha(await readFile(deck)),sha(original),'passive setup wrote the file');
  await save('prepared.json',{boot,setup,before});

  const prevAtA=mode==='before', nextAtB=mode==='before';
  const a=await one('enter',()=>point(1264,26));
  deckChrome(a,prevAtA,false);
  if (mode==='reopened') {
    deckChrome(await one('mouse-next',()=>button('Next slide')),false,false);
    const returned=await one('escape-return',()=>press('Escape'));
    assert(!controls(returned)['Exit presentation'] && controls(returned).Slides);
    assert.equal((await readDoc()).version,before.version);
    assert.equal(sha(await readFile(deck)),sha(original));
    await save('complete.json',{mode,retainedFileHash:sha(original),originalSourceHash,activePage:(await readDoc()).activePageIndex});
  } else {
    await one('mouse-previous-edge',()=>button('Previous slide'));
    await one('mouse-next',()=>button('Next slide'));
    deckChrome(await one('key-right',()=>press('ArrowRight')),false,nextAtB);
    await one('key-right-edge',()=>press('ArrowRight'));
    await one('key-left',()=>press('ArrowLeft'));
    await one('key-left-edge',()=>press('ArrowLeft'));
    deckChrome(await one('mouse-next-again',()=>button('Next slide')),false,nextAtB);
    await one('mouse-next-edge',()=>button('Next slide'));
    await one('actual-size',()=>button('Actual size'),630);
    await one('right-at-actual-size',()=>press('ArrowRight'));
    await one('fit-again',()=>press('0'),630);
    record.editorReturned=await one('escape-return',()=>press('Escape'));
    assert(!controls(record.editorReturned)['Exit presentation'] && controls(record.editorReturned).Slides);
    assert.equal(record.editorReturned.focus.tag,'BODY');
    record.afterPlay=await readDoc();
    assert.deepEqual(record.afterPlay,before,'Play modified the daemon document');
    assert.equal(sha(await readFile(deck)),sha(original),'Play wrote the bound file');
    record.afterPlayHash=sha(original);

    // In Slides, the selected rectangle is still the original canvas node.
    await one('editor-nudge',()=>press('ArrowRight'));
    record.edited=await waitFor(async()=>{const d=await readDoc();return editX(d)===59&&d;},'editor nudge not routed to the original selection');
    await one('editor-undo',()=>press('z',primary));
    record.undone=await waitFor(async()=>{const d=await readDoc();return editX(d)===58&&d;},'one real undo did not restore the rectangle');
    assert.deepEqual(design(record.undone),design(before));
    await one('reentered',()=>press('Enter',primary));
    await one('exit-with-toolbar-focus',async()=>{await press('Tab');await press('Escape');});
    assert(!controls(await state())['Exit presentation']);
    record.beforeSave=await stat(deck).then(s=>s.mtimeMs);
    await button('File menu');
    record.saveMenu=await waitFor(async()=>{const s=await state();return controls(s).Save&&s;},'File → Save control');
    await one('save',()=>button('Save'));
    const updated=await waitFor(async()=>{const s=await stat(deck);return s.mtimeMs>record.beforeSave&&s;},'no real write after File → Save');
    const disk=await readFile(deck);
    record.saved={mtimeMs:updated.mtimeMs,sha256:sha(disk),document:JSON.parse(disk)};
    assert.deepEqual(record.saved.document.pages,design(before));
    assert.equal(record.saved.document.editorMeta?.scenario,'slides');
    assert.equal(record.saved.document.editorMeta?.activePageIndex,0);
    assert.equal(sha(await readFile(source)),originalSourceHash);
    await save('bound-receipt.json',{originalSourceHash, originalDiskHash:sha(original), boot, before, ...record});
    await save('complete.json',{mode,originalSourceHash, savedHash:record.saved.sha256});
  }
} finally {
  cast?.close();
  await Promise.race([browser.close(),sleep(3500)]);
}
process.exit(0);
