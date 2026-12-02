// Trusted pointer and keyboard acceptance against a coordinator-built package.
import assert from 'node:assert/strict';
import { readFile, realpath } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork } from '../r118-model-picker/network.mjs';
import { browserRun, center, chooser, delta, digest, editWitness, op, verifiedWasm } from '../r124-gradient-inspector/browser.mjs';

const [outArg,bundleArg,binaryArg,only='both'] = process.argv.slice(2);
assert(outArg&&bundleArg&&binaryArg&&['both','wide','narrow'].includes(only),
  'Usage: node replay.mjs OUT INTEGRATION_PACKAGE WEB_SERVER [both|wide|narrow]');
const out=resolve(outArg), bundle=await realpath(bundleArg), binary=await realpath(binaryArg);
const wasm=await digest(join(bundle,'op_host_web_bg.wasm'));
assert.notEqual(wasm,verifiedWasm,'R127 replay needs a candidate package, not the unchanged R122 preview');
process.env.OPENPENCIL_REPLAY_DAEMON=binary;

function visibleUI() {
  const get=n=>document.querySelector(`[data-op-a11y-id="${n}"]`);
  const label=e=>e?.getAttribute('aria-label');
  const bounds=e=>{
    if(!e?.dataset.opBounds)return null;
    const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
    return [x,y,r-x,b-y];
  };
  const a=document.activeElement;
  return {pane:bounds(get(2000)),disclosure:bounds(get(2010)),selection:label(get(2000)),sidebar:bounds(get(3010)),
    canvas:bounds(get(4000)),zoom:label(get(43510)),ready:!!get(43540)&&
      [...document.querySelectorAll('[role=treeitem]')].some(e=>label(e)==='gradient-target'),
    active:{tag:a.tagName,label:label(a),value:a.value}};
}

function plan(pane, old, count=2) {
  const [px,py]=pane;
  // No new sections precede Fill. Align the popup to the R124 OpenPencil
  // fill-row center, using the dimensions and insets measured in Pen.
  const entry=[px+16,old.geometry.typeTrigger[1]+3,90,24];
  const height=233+28*(count-2);
  const x=px-268,y=entry[1]+12-height/2;
  const at=(dx,dy)=>[x+dx,y+dy];
  return {entry,frame:[x,y,264,height], rail:(f)=>at(13+238*f,118),handle:(f)=>at(13+238*f,104),
    hex:i=>at(110,178+28*i),chip:i=>at(85,178+28*i),position:i=>at(38,178+28*i),add:at(239,149),
    nested:[x-28,y-132,226,298],name:[px+52,py+52]};
}

async function exercise(b,view,dir,base,localFile,old) {
  const [width]=view;
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const gate=await guardNetwork(b,(url,method,type)=>url.origin===base&&method==='GET'&&(
    (url.pathname==='/'&&type==='Document') || url.pathname==='/favicon.ico' ||
    ['/pkg/','/canvaskit/','/assets/'].some(p=>url.pathname.startsWith(p))));
  const {step,receipt,mod,replace,pickPath,undo,settled,done}=await browserRun(b,dir,'r127',view,gate,base+'/?locale=en-US&theme=dark');
  receipt.artifacts={wasm,server:await digest(binary)};
  const read=()=>b.js(`(${visibleUI})()`);
  const wait=(fn,label)=>until(async()=>fn(await read()),label,15000);
  const take=(tag,points=[],paint=true)=>step(tag,read,{points,paint});
  const pickPathWithInspector=async()=>{
    await pickPath();
    const chrome=await wait(s=>s.pane||s.disclosure,'Path Inspector or compact disclosure');
    if(!(await read()).pane){
      await b.click(center(chrome));
      receipt.inspectorDisclosure=chrome;
    }
    return wait(s=>s.selection==='Path'&&s.pane,'gradient Path Inspector');
  };
  const enter=()=>b.key('Enter');
  const esc=()=>b.key('Escape');
  const outside=[110,210];

  await wait(s=>s.canvas,'Studio Home painted');
  receipt.fileChooser=await chooser(b,()=>b.click([width-292,28]),localFile);
  await wait(s=>s.ready,'real editable fixture opened');
  await b.click(center((await read()).sidebar));
  await wait(s=>s.canvas?.[0]===0,'sidebar closed');
  if((await read()).zoom!=='100%'){
    await b.key('0','Digit0',mod);
    await wait(s=>s.zoom==='100%','actual 100% zoom');
  }
  // Hand off enough horizontal room for the actual canvas paint as well as
  // the real anchor-centered popover, including at 760 CSS pixels.
  await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:260,y:200,deltaX:width<900?390:428,deltaY:0});
  await settled();
  await b.click(outside);
  await step('artwork',read,{locate:true});
  const pane=await pickPathWithInspector();
  const g=plan(pane,old), grow=plan(pane,old,3);
  // Never compare popup background pixels as if they were the edited Path.
  // Keep the actual artwork and both nested editors in view at 760 CSS px.
  const rightmost=()=>receipt.artworkOrigin[0]+Math.max(...editWitness.map(p=>p[0]));
  const popupLeft=Math.min(g.frame[0],grow.frame[0],g.nested[0]);
  if(rightmost()>=popupLeft){
    const at=[Math.min(width-260,400),205];
    const dx=popupLeft-22-rightmost();
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    const beforeOrigin=receipt.artworkOrigin;
    await space('rawKeyDown');
    try {
      await b.drag(at,[at[0]+dx,at[1]]);
    } finally {
      await space('keyUp');
    }
    assert.equal((await read()).selection,'Path','panning preserves the actual selection');
    // The baseline includes edge pixels and must not sample selection handles.
    await b.click(outside);
    await wait(s=>s.selection!=='Path','temporarily deselect for the clean baseline');
    await step('artwork-clear-of-popover',read,{locate:true});
    receipt.canvasPan={trusted:'Space drag',dx,beforeOrigin,afterOrigin:receipt.artworkOrigin};
    assert.deepEqual(await pickPathWithInspector(),pane);
  }
  assert(rightmost()<popupLeft,'the authored paint probes are outside the popup');
  const [ex,ey]=g.entry;
  const liveThumb=[[ex+7,ey+12],[ex+17,ey+12]];
  const railProbes=[g.rail(.14),g.rail(.86)];
  receipt.expectedGeometry={entry:g.entry,frame:g.frame,threeStops:grow.frame,nested:g.nested};
  const thumb=await take('live-entry',liveThumb);
  const colorful=([r,g,b])=>Math.max(r,g,b)-Math.min(r,g,b)>60;
  assert(thumb.probes.every(colorful)&&delta([thumb.probes[0]],[thumb.probes[1]])>85,'the live thumbnail has both authored hues');
  const open=()=>b.click([ex+12,ey+12]);
  await open();
  const original=await take('editor',railProbes);
  assert(original.probes.every(colorful),'the measured rail is actually painted');
  const originalPaint=s=>assert(delta(s.paint,original.paint)<=2,'authored paint restored');
  const closed=s=>assert(!s.probes.every(colorful)&&s.selection==='Path','popover closed without deselecting');
  const typeActive=type=>wait(s=>s.active.tag==='INPUT',type);
  const type=async(text)=>{
    await typeActive('native input bridge focused');
    await b.stable();
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text});
    await settled();
  };

  await b.click(g.hex(0));
  await typeActive('hex focused');
  await b.key('Tab');
  await type('50');
  originalPaint(await take('opacity-draft'));
  await enter();
  const opacity = await take('tab-opacity-applied',[g.chip(0)]);
  assert(delta(opacity.paint,original.paint)>30,'Tab reached opacity and affected the visible path');
  await undo();
  originalPaint(await take('opacity-undo'));
  await b.click(g.hex(0));
  await typeActive('hex focused again');
  await b.key('Tab');
  await b.key('Tab','Tab',8);
  await type('FFB020');
  originalPaint(await take('color-draft'));
  await enter();
  const colored=await take('color-applied',[g.chip(0),...liveThumb]);
  assert.deepEqual(colored.probes[0],[255,176,32]);
  assert(delta(colored.paint,original.paint)>100);
  assert(delta(colored.probes.slice(1),thumb.probes)>90,'swatch changes with the actual paint');
  await undo();
  originalPaint(await take('color-undo'));

  await replace(g.position(0),'25'); await settled(); await enter();
  assert(delta((await take('position-applied')).paint,original.paint)>25);
  await b.click(outside);
  const outsideCanvas=await take('outside-canvas',railProbes);
  assert.equal(outsideCanvas.selection,'Path');
  assert(outsideCanvas.probes.every(colorful),'empty canvas preserves the open editor');
  await undo(); originalPaint(await take('position-undo'));

  if(process.env.OPENPENCIL_R131_ISOLATED==='1'){
    await b.drag(g.handle(1),g.handle(.72));
    const isolated=await take('isolated-existing-stop-drag',railProbes);
    assert(delta(isolated.paint,original.paint)>15,'independent handle drag changes the authored Path');
    await undo();
    const reversed=await take('isolated-existing-stop-single-undo',railProbes);
    originalPaint(reversed);
    assert.equal(reversed.selection,'Path');
    assert(reversed.probes.every(colorful),'Undo keeps the present Gradient editor');
    receipt.isolatedExistingStop={undo:'only stop drag',keptSelection:true,keptPopover:true};
  }

  await b.click(g.rail(.37));
  const inserted=await take('rail-insert',[grow.chip(1)]);
  assert.deepEqual(inserted.probes[0],[85,134,159]);
  originalPaint(inserted);
  await b.drag(grow.handle(.37),grow.handle(.60),{mid:async()=>{
    const live=await take('rail-held',[grow.chip(1)]);
    assert(delta(live.paint,inserted.paint)>20,'paint changes before releasing the actual handle');
  }});
  const dragged=await take('rail-released');
  assert(delta(dragged.paint,inserted.paint)>20);
  await undo();
  const railUndo=await take('rail-single-undo',[...railProbes,grow.chip(1)]);
  originalPaint(railUndo);
  assert(railUndo.probes.slice(0,2).every(colorful)&&!colorful(railUndo.probes[2]),'one Undo restored the two-row layout');

  await b.click(g.add);
  assert.deepEqual((await take('plus-midpoint',[grow.chip(1)])).probes[0],[113,115,178]);
  await undo();
  originalPaint(await take('plus-undo',railProbes));

  const [nx,ny]=g.nested;
  const nestedProbes=[[nx+32,ny+56]];
  const before=await take('nested-closed',nestedProbes);
  await b.click(g.chip(0));
  const nested=await take('nested-open',nestedProbes,false);
  assert(delta(nested.probes,before.probes)>40,'nested color plane visibly painted');
  await b.click([nx+35,ny+273]);
  await type('128');
  await enter();
  assert.deepEqual((await take('nested-red-applied',[g.chip(0)],false)).probes[0],[128,187,104]);
  await undo();
  assert.deepEqual((await take('nested-red-undo',[g.chip(0)],false)).probes[0],[8,187,104]);
  await b.click([nx+35,ny+273]);
  await type('247');
  await esc();
  const nestedEsc=await take('nested-escape',[...nestedProbes,...railProbes]);
  assert(delta(nestedEsc.probes.slice(0,1),before.probes)<=2);
  assert(nestedEsc.probes.slice(1).every(colorful),'the parent is still open');
  originalPaint(nestedEsc);
  await enter();
  assert(delta((await take('nested-reopened-from-swatch',nestedProbes,false)).probes,before.probes)>40);
  await esc();
  await b.click(g.hex(0));
  await type('123ABC');
  await esc();
  const draftEscape=await take('draft-escape',railProbes);
  closed(draftEscape); originalPaint(draftEscape);

  await open();
  await b.click(g.name);
  const outsideName=await take('outside-inspector-name',railProbes);
  closed(outsideName);
  assert.equal(outsideName.active.tag,'INPUT','outside click reached the editable Inspector name');
  originalPaint(outsideName);
  assert.equal(await digest(localFile),receipt.fixture.opSha256,'the isolated file was never saved');
  await done();
}

for(const [label,width] of [['wide',1100],['narrow',760]]){
  if(only!=='both'&&only!==label)continue;
  const old=JSON.parse(await readFile(new URL(`../r124-gradient-inspector/evidence/openpencil-${label}/receipt.json`,import.meta.url)));
  await withDaemon(bundle,false,(base,file)=>withChrome(b=>exercise(b,[width,760,2],join(out,label),base,file,old)),op);
  console.log(`R127 ${label}: gradient editing, measured focus and Undo verified`);
}
