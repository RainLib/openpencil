#!/usr/bin/env node
// Trusted input, production CanvasKit screenshots, managed document, and actual Save.
import assert from 'node:assert/strict';
import { mkdir, readFile, realpath, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork, localBoot } from '../r118-model-picker/network.mjs';
import { center, delta, digest, editWitness, op, sha, validateFixtures } from '../r124-gradient-inspector/browser.mjs';

const [outArg, bundleArg, daemonArg, choice = 'both', projection = 'legacy'] = process.argv.slice(2);
assert(outArg && bundleArg && daemonArg && ['both', 'wide', 'narrow'].includes(choice) && ['legacy', 'placed'].includes(projection),
  'Usage: node replay.mjs NEW_OUT_DIR INTEGRATED_PACKAGE WEB_SERVER [both|wide|narrow] [legacy|placed]');
const out = resolve(outArg), bundle = await realpath(bundleArg), daemon = await realpath(daemonArg);
const exactInitialPress = process.env.OPENPENCIL_REQUIRE_FRACTIONAL_GRADIENT_PRESS === '1';
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out);
const fixture = await validateFixtures();
const authored = JSON.parse(await readFile(op));
const frame = doc => doc.pages[0].children.find(node => node.id === 'n9');
const path = doc => frame(doc).children.find(node => node.id === 'n7');
const ramp = doc => path(doc).fill[0];
// Use the exact imported frame, without unrelated large deck boards. A
// modal can re-fit the document and otherwise shrink a 68 px witness away.
authored.pages[0].children = [frame(authored)];
if (projection === 'placed') ramp(authored).boxGeometry = { center: [0.5, 0], length: 1 };
const secondary = { type: 'solid', color: '#000001', opacity: 0.125 };
path(authored).fill.push(secondary);
const witness = join(out, 'witness.op');
await writeFile(witness, JSON.stringify(authored));
const artifact = { wasm: await digest(join(bundle,'op_host_web_bg.wasm')), server: await digest(daemon) };
const originalColors = ['#08bb68', '#d92bfc'];
const guideY = projection === 'placed' ? 98 : 109;
const gripY = guideY + 18;
const gripStart = [22, gripY], gripEnd = [90, gripY], guide = [56, guideY], midpoint = [56, 109];

function semantics() {
  const nodes = [...document.querySelectorAll('[data-op-a11y-id]')].map(e => {
    const [x,y,r,b] = (e.dataset.opBounds ?? '').split(',').map(Number);
    return { id:Number(e.dataset.opA11yId), name:e.getAttribute('aria-label'),
      role:e.getAttribute('role'), box:[x,y,r-x,b-y] };
  });
  return { nodes, focus:{ id:document.activeElement.id, name:document.activeElement.getAttribute('aria-label') } };
}

// Same 1:1 teal and blue registration marks as R124. Do not require the old
// gradient pixels for registration, because the cold-reopen lane has edited ones.
function locate(img, dpr) {
  const rgb = (x,y,c) => img.pixel(x,y).every((value,i) => value === c[i]);
  const green = [21,159,136], blue = [32,96,224];
  for(let y=104*dpr; y<img.height-130*dpr; y++) for(let x=52*dpr; x<img.width-90*dpr; x++) {
    if(rgb(x,y,green) && rgb(x+20*dpr,y+20*dpr,blue) && rgb(x+7*dpr,y+7*dpr,green) && !rgb(x+8*dpr,y+7*dpr,green)) {
      return [x/dpr,y/dpr];
    }
  }
  return null;
}

async function session(b, base, folder, view, lane) {
  assert(!/^431[0-7]$/.test(new URL(base).port));
  await mkdir(folder);
  const [w,,dpr] = view;
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{ enabled:true });
  const local = localBoot(base);
  const gate = await guardNetwork(b, (url,method) => local(url,method) ||
    url.origin === base && method === 'POST' && ['/api/mcp/document','/api/file/save'].includes(url.pathname));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{ source:`
    window.r136Input=[];
    for(const type of ['pointerdown','pointermove','pointerup','keydown']) addEventListener(type,e=>{
      if(e.isTrusted && (type!=='pointermove'||e.buttons===1))
        r136Input.push({type,key:e.key,at:'clientX' in e?[e.clientX,e.clientY]:undefined,buttons:e.buttons});
    },true);` });
  assert(!(await b.cdp('Page.navigate',{ url:base+'/?locale=en-US&theme=dark' })).errorText);
  const ui = () => b.js(`(${semantics})()`);
  const lookup = async (id,role) => (await ui()).nodes.find(n =>
    (n.id===id || n.name===id) && (!role || role===n.role) && n.box.every(Number.isFinite));
  const find = (id,role) => until(() => lookup(id,role),String(id),12000);
  const absent = (id,role) => until(async () => !(await lookup(id,role)),String(id)+' absent');
  const click = async (id,role) => b.click(center((await find(id,role)).box));
  const doc = async () => (await get(base,'/api/mcp/document')).document;
  const selectsPath = () => until(async () =>
    JSON.stringify((await get(base,'/api/mcp/selection')).selectedIds) === '["n7"]','actual Path selection',12000);
  const settle = async () => { await delay(230); await b.stable(); };
  const image = async () => { await settle(); return b.shot(); };
  const mod = await until(() => b.js('document.readyState!=="loading" && (navigator.platform.includes("Mac")?4:2)'), 'primary modifier');
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const receipt = { view, fixture, artifact, projection, exactInitialPress, steps:{} };
  const old = JSON.parse(await readFile(new URL(`../r124-gradient-inspector/evidence/openpencil-${lane}/receipt.json`,import.meta.url)));
  await find(4000);
  // The bound scratch file is adopted automatically by the managed browser.
  if(!(await lookup(1000))) {
    if(!(await lookup(1011))) await click(3010);
    await click(1011);
  }
  await find('r122-editable-import.svg','treeitem');
  await click(3010);
  await until(async () => (await lookup(4000))?.box[0] === 0,'sidebar closed');
  if((await find(43510)).name!=='100%') {
    await b.key('0','Digit0',mod);
    await until(async () => (await lookup(43510))?.name==='100%','100% zoom');
  }
  const blank = [110,210];
  await b.click(blank);
  let origin, traveled = 0;
  for(const amount of [0, w<900?390:428, 250, 125, -125]) {
    await b.cdp('Input.dispatchMouseEvent',{ type:'mouseWheel',x:260,y:205,deltaX:amount-traveled,deltaY:0 });
    traveled = amount;
    origin = locate(screenPng(await image()),dpr);
    if(origin) break;
  }
  assert(origin,'an unobscured 100% R122 marker in the first viewport');
  const at = ([x,y]) => [origin[0]+x,origin[1]+y];
  const pick = async () => {
    await b.click(at([55,106]),{modifiers:mod});
    await selectsPath();
    if(!(await lookup(2000))) await click(2010);
    return find(2000);
  };
  let pane = await pick();
  // Keep even the right grip separate from the Inspector and nested picker.
  if(at(gripEnd)[0] >= pane.box[0]-296-18) {
    const start = [Math.min(pane.box[0]-20,Math.max(400,at(gripEnd)[0]+60)),205];
    const dx = pane.box[0]-296-37-at(gripEnd)[0];
    const space = type => b.cdp('Input.dispatchKeyEvent',{ type,key:' ',code:'Space',windowsVirtualKeyCode:32 });
    await space('rawKeyDown');
    try { await b.drag(start,[start[0]+dx,start[1]]); }
    finally { await space('keyUp'); }
    await b.click(blank);
    origin = locate(screenPng(await image()),dpr);
    assert(origin,'the actual pan kept the R122 marker visible');
    pane = await pick();
  }
  assert(at(gripEnd)[0]<pane.box[0]-296-18,'artwork stays clear of popup hit zones');
  receipt.origin = origin;
  const snap = async (label, extra=[]) => {
    let bytes, pixels;
    const registration = await until(async () => {
      const png = await image();
      pixels = screenPng(png);
      bytes = Buffer.from(png,'base64');
      assert.deepEqual([pixels.width,pixels.height],view.slice(0,2).map(v=>v*dpr));
      const observed = locate(pixels,dpr);
      if (!observed) await writeFile(join(folder,label+'-unregistered.png'),bytes);
      return observed;
    },`${label}: visible authored markers`,4000);
    const sample = points => points.map(pt => [...pixels.pixel(...pt.map((v,i)=>Math.round((registration[i]+v)*dpr)))]);
    await writeFile(join(folder,label+'.png'),bytes);
    return receipt.steps[label] = { origin:registration, paint:sample(editWitness), grips:sample([gripStart,gripEnd]),
      probes:sample(extra), pngSha256:sha(bytes) };
  };
  // The browser accessibility mirror labels the combo by its current value.
  const swatch = 'Stop 1 color', combo = 6*2**48, formats = combo+1;
  const open = async () => {
    if(!(await lookup(swatch,'button'))) await b.click([(await find(2000)).box[0]+28,old.geometry.typeTrigger[1]+15]);
    await find(swatch,'button');
  };
  const done = async () => {
    receipt.input = await b.js('r136Input');
    const {delivered,blocked} = gate.result();
    assert(delivered.every(([,origin])=>origin===base),'only scratch application requests delivered');
    receipt.network = { admitted:[...new Set(delivered.map(row=>row.slice(0,3).join(' ')))], blocked:blocked.length };
    await writeFile(join(folder,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
  };
  return {receipt,doc,at,snap,find,absent,click,open,ui,settle,selectsPath,done,mod,swatch,combo,formats};
}

async function exercise(b, base, file, folder, view, lane) {
  const s = await session(b,base,folder,view,lane);
  const {doc,at,snap,find,absent,click,open,ui,settle,selectsPath,receipt,mod,swatch,combo,formats} = s;
  const initial = await doc();
  assert.deepEqual(path(initial),path(authored));
  assert.deepEqual(path(initial).fill[1],secondary);
  const buttons = {buttons:1};
  const esc = () => b.key('Escape');
  const same = (a,b) => assert(delta(a.paint,b.paint)<=2,'same actual interior Path paint');
  const undo = () => b.key('z','KeyZ',mod);
  const expectedDoc = (target, label) => until(async () => {
    try { assert.deepEqual(await doc(),target); return true; } catch { return false; }
  },label,12000);
  const changed = async (offsets,colors,tolerances,tag) => {
    const actual = await until(async () => {
      const candidate = await doc();
      const stops = ramp(candidate).stops;
      return stops.length===offsets.length && stops.every((stop,i)=>Math.abs(stop.offset-offsets[i])<=tolerances[i]) && candidate;
    },tag+' published stops',12000);
    if(colors) assert.deepEqual(ramp(actual).stops.map(stop=>stop.color),colors);
    const without = structuredClone(actual);
    ramp(without).stops = ramp(initial).stops;
    assert.deepEqual(without,initial,'only first-fill stops changed in the authored project');
    await selectsPath();
    (receipt.edits??={})[tag] = ramp(actual).stops;
    return actual;
  };

  const closed = await snap('00-closed',[guide]);
  await open();
  const original = await snap('01-rendered-guide-and-colored-stops',[guide]);
  assert.deepEqual(original.grips,[[8,187,104],[217,43,252]]);
  assert(delta(original.probes,closed.probes)>20,'real guide affects guide pixels');
  same(original,closed);
  await b.move(at(midpoint));
  const hover = await snap('02-interior-hover',[[56,gripY]]);
  assert(delta(hover.probes,[[113,115,178]])<=3,`actual projected sample swatch ${JSON.stringify(hover.probes)} at ${at(midpoint)}`);
  same(hover,original);
  await b.move(at([36,143]));
  const left = await snap('03-hover-ended',[[56,gripY]]);
  assert(delta(left.probes,hover.probes)>20);
  await expectedDoc(initial,'hover never publishes or alters the document');

  // The 68px ramp sees 13.25 CSS px, not the 19% rail result.
  const target = [gripStart[0]+13.25,gripStart[1]+3.5];
  await b.move(at(gripStart)); await b.down(at(gripStart)); await b.move(at(target),buttons);
  assert(delta((await snap('04-held-grip-move')).paint,original.paint)>20,'held grip changes real paint');
  await expectedDoc(initial,'held grip has not published a document edit');
  await esc(); await b.up(at(target));
  same(await snap('05-canceled-grip-move'),original);
  await find(swatch,'button');
  await expectedDoc(initial,'Escape restores grip move before release');
  await b.drag(at(gripStart),at(target));
  await changed([13.25/68,1],originalColors,[0.00002,0],'grip-move');
  assert(delta((await snap('06-committed-grip')).paint,original.paint)>20);
  await undo(); await expectedDoc(initial,'one Undo restored the grip');
  same(await snap('07-grip-undo'),original);
  await undo(); await settle(); assert.deepEqual(await doc(),initial,'no second grip history entry');

  const end = [midpoint[0]+13,midpoint[1]+2];
  await b.move(at(midpoint)); await b.down(at(midpoint)); await b.move(at(end),buttons);
  assert(delta((await snap('08-held-insert')).paint,original.paint)>10,'insert plus drag changes real paint');
  await expectedDoc(initial,'held insertion is not published');
  await esc(); await b.up(at(end));
  same(await snap('09-canceled-insert'),original);
  await expectedDoc(initial,'Escape removed the provisional inserted stop');
  await b.drag(at(midpoint),at(end));
  // Keep the historical compatibility-press allowance when replaying R136.
  // The fractional route must match Pen to float32 stop precision.
  const inserted = await changed([0,47/68,1],null,[0,exactInitialPress ? 0.00002 : 0.0075,0],'insert-and-drag');
  const [a, seed, z] = ramp(inserted).stops;
  assert.deepEqual([a.color,z.color],originalColors);
  // The inserted stop retains the color sampled at press, not the color
  // at release. Allow one byte of rounding for the observed f32 offset.
  const rgb = hex => hex.slice(1).match(/../g).map(part=>parseInt(part,16));
  const pressFraction = seed.offset-13/68;
  const expectedColor = rgb(a.color).map((from,i)=>Math.round(from+(rgb(z.color)[i]-from)*pressFraction));
  assert(delta(rgb(seed.color),expectedColor)<=1,'interpolation sampled at press');
  const insertedPaint = await snap('10-committed-insert');
  assert(delta(insertedPaint.paint,original.paint)>10);
  await undo(); await expectedDoc(initial,'one Undo removed inserted stop and movement');
  same(await snap('11-insert-undo'),original);
  await b.key('Z','KeyZ',mod|8);
  await expectedDoc(inserted,'one Redo restored the insertion');
  same(await snap('11b-insert-redo'),insertedPaint);

  const beforeSave = b.events.length;
  await click('File menu','button'); await click('Save','menuitem');
  const response = await until(() => b.events.slice(beforeSave).find(e=>e.method==='Network.responseReceived' &&
    new URL(e.params.response.url).pathname==='/api/file/save'),'File > Save response',12000);
  assert.equal(response.params.response.status,200);
  const saved = await readFile(file);
  assert.deepEqual(path(JSON.parse(saved)),path(inserted));
  receipt.saved = { status:200, sha256:sha(saved), stopOffsets:ramp(inserted).stops.map(stop=>stop.offset) };
  receipt.savedPaint = insertedPaint.paint;
  await writeFile(join(folder,'saved.op'),saved);
  await undo(); await expectedDoc(initial,'return to the unchanged file for focus checks');
  await undo(); await settle(); assert.deepEqual(await doc(),initial,'no second insertion history entry');
  await open();

  // R133's real nested controls and higher-surface ordering still win.
  await click(swatch,'button'); await click(combo,'combobox'); await find(formats,'listbox');
  await esc(); await absent(combo,'combobox');
  await until(async () => (await ui()).focus.name===swatch,'format Escape restores the swatch');
  await b.key('Enter'); await click(combo,'combobox'); await click('RGBA','option');
  await b.key('Tab'); await until(async () => (await ui()).focus.id==='op-ime-input','Tab reaches the R133 draft');
  await esc(); await absent(combo,'combobox');
  await b.key('Enter'); await find(combo,'combobox');
  await b.click(at(gripStart)); await absent(combo,'combobox');
  await expectedDoc(initial,'outside picker press did not become canvas edit'); await selectsPath();
  await click(42100);
  await until(async () => (await ui()).nodes.some(n=>n.role==='dialog'),'Goodies overlay');
  // The modal can put a real template card over this point. Exercise its
  // hover ownership here and the nested picker's press ownership above.
  await b.move(at(midpoint));
  await expectedDoc(initial,'higher overlay hover stays read-only');
  await esc();
  await until(async () => !(await ui()).nodes.some(n=>n.role==='dialog'),'Goodies overlay dismissed');
  await open();
  await click(2010); await absent(2000);
  if ((await find(43510)).name !== '100%') {
    await b.key('0','Digit0',mod);
    await until(async () => (await find(43510)).name === '100%','folded inspector at the same sample zoom');
  }
  const folded = await snap('12-explicit-fold',[guide]);
  assert(delta(folded.probes,original.probes)>20);
  same(folded,original); await selectsPath();
  await click(2010); await find(2000); await absent(swatch,'button');
  await expectedDoc(initial,'focus and fold did not author a change');

  await s.done();
  return { inserted, paint:insertedPaint.paint };
}

for(const [lane,view] of [['wide',[1100,760,2]],['narrow',[760,760,2]]]) {
  if(choice!=='both' && lane!==choice) continue;
  const folder = join(out,lane);
  let expected;
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=> {
    expected = await exercise(b,base,file,folder,view,lane);
  }),witness);
  assert(expected, 'recorded the actual edited document before reopening');
  const saved = join(folder,'saved.op');
  await withDaemon(bundle,false,base=>withChrome(async b=>{
    const s = await session(b,base,join(folder,'reopen'),view,lane);
    const actual = await s.doc();
    assert.deepEqual(path(actual),path(expected.inserted));
    const reopened = await s.snap('13-cold-reopened');
    assert(delta(reopened.paint,expected.paint)<=2,'cold-reopened actual Path paints the saved ramp');
    s.receipt.reopened = { path:path(actual), sha256:await digest(saved) };
    await s.done();
  }),saved);
  console.log(`PASS R136 ${lane} ${projection}: real stops, paint, cancel, single Undo, focus, Save and cold reopen`);
}
assert.equal(await digest(op),fixture.opSha256,'checked-in source fixture was untouched');
