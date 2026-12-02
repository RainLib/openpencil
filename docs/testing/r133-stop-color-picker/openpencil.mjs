// Trusted pointer, hidden browser input and real Path pixels on the integrated build.
import assert from 'node:assert/strict';
import { readFile, realpath } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork } from '../r118-model-picker/network.mjs';
import { browserRun, center, chooser, delta, digest, editWitness, op, verifiedWasm } from '../r124-gradient-inspector/browser.mjs';

const [outArg, bundleArg, binaryArg, only='both'] = process.argv.slice(2);
assert(outArg&&bundleArg&&binaryArg&&['both','wide','narrow'].includes(only),
  'Usage: node openpencil.mjs OUT INTEGRATED_PACKAGE WEB_SERVER [both|wide|narrow]');
const out=resolve(outArg), bundle=await realpath(bundleArg), binary=await realpath(binaryArg);
process.env.OPENPENCIL_REPLAY_DAEMON=binary;
const artifacts={wasm:await digest(join(bundle,'op_host_web_bg.wasm')),server:await digest(binary)};
assert.notEqual(artifacts.wasm,verifiedWasm,'R133b requires the integrated app');
const reference=JSON.parse(await readFile(new URL('./reference.json',import.meta.url)));
const unchanged=[[8,187,104],[217,43,252]];

function visible() {
  const nodes=[...document.querySelectorAll('[data-op-a11y-id]')];
  const get=id=>nodes.find(e=>Number(e.dataset.opA11yId)===id);
  const label=e=>e?.getAttribute('aria-label');
  const box=e=>{
    if (!e?.dataset.opBounds) return null;
    const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
    return [x,y,r-x,b-y];
  };
  const describes=e=>({label:label(e),box:box(e),selected:e.getAttribute('aria-selected')});
  const owned=nodes.filter(e=>Number(e.dataset.opA11yId)>=6*2**48 && Number(e.dataset.opA11yId)<7*2**48);
  const role=(v)=>owned.find(e=>e.getAttribute('role')===v);
  const a=document.activeElement;
  return {pane:box(get(2000)),disclosure:box(get(2010)),selection:label(get(2000)),sidebar:box(get(3010)),
    canvas:box(get(4000)),zoom:label(get(43510)),ready:!!get(43540)&&nodes.some(e=>label(e)==='gradient-target'),
    combo:role('combobox')&&describes(role('combobox')),list:box(role('listbox')),
    options:owned.filter(e=>e.getAttribute('role')==='option').map(describes),
    swatches:owned.filter(e=>/^Stop \d+ color$/.test(label(e))).map(describes),
    active:{id:a.id,tag:a.tagName,label:label(a),role:a.getAttribute('role'),box:box(a)}};
}

const relative = (rect,panel) => [rect[0]-panel[0],rect[1]-panel[1],...rect.slice(2)];
const absolute = (rect,panel) => [rect[0]+panel[0],rect[1]+panel[1],...rect.slice(2)];

async function exercise(b, localFile, base, lane, old) {
  const p=reference[lane], view=p.view, [w,h]=view;
  assert(!/^431[0-8]$/.test(new URL(base).port));
  const start=await digest(localFile);
  assert.equal(start,await digest(op));
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const gate=await guardNetwork(b,(url,method,type)=>url.origin===base&&method==='GET'&&(
    (url.pathname==='/'&&type==='Document') || url.pathname==='/favicon.ico' ||
    ['/pkg/','/canvaskit/','/assets/'].some(path=>url.pathname.startsWith(path))));
  const {step,receipt,mod,pickPath,undo,settled,done}=await browserRun(
    b,join(out,lane),'r133b',view,gate,base+'/?locale=en-US&theme=dark');
  receipt.artifacts=artifacts;
  receipt.drafts=[];
  // The hidden IME element is a composition buffer, not the Rust draft.
  // Observe the real Copy command without writing the system clipboard.
  await b.js(`(() => {
    window.r133Copies=[];
    Object.defineProperty(navigator.clipboard,'writeText',{configurable:true,value:async text=>{
      window.r133Copies.push(text);
    }});
  })()`);
  const read=()=>b.js(`(${visible})()`);
  const wait=(fn,name)=>until(async()=>fn(await read()),name,15000);
  const click=box=>b.click(center(box));
  const enter=()=>b.key('Enter');
  const esc=()=>b.key('Escape');
  await wait(s=>s.canvas,'browser Home');
  receipt.fileChooser=await chooser(b,()=>b.click([w-292,28]),localFile);
  await wait(s=>s.ready,'editable specimen opened');
  await click((await read()).sidebar);
  await wait(s=>s.canvas?.[0]===0,'sidebar is closed');
  if((await read()).zoom!=='100%') {
    await b.key('0','Digit0',mod);
    await wait(s=>s.zoom==='100%','100% Zoom');
  }
  const pan=(x,dx)=>b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y:205,deltaX:dx,deltaY:0});
  await pan(260,w<900?390:428);
  await settled();
  await b.click([110,210]);
  await step('artwork',read,{locate:true});
  await pickPath();
  const disclosure=await wait(s=>s.pane||s.disclosure,'selected Path Inspector or its disclosure');
  if(!(await read()).pane) await click(disclosure);
  let pane=await wait(s=>s.selection==='Path'&&s.pane,'visible Path Inspector');
  // Same anchored geometry and pan invariant as R127. Uncover Path samples
  // before editing so no popup pixels can stand in for the actual paint.
  const left=()=>pane[0]-268-28;
  const right=()=>receipt.artworkOrigin[0]+Math.max(...editWitness.map(q=>q[0]));
  if(right()>=left()){
    const at=[Math.min(w-260,400),205];
    const dx=left()-22-right();
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    await space('rawKeyDown');
    try { await b.drag(at,[at[0]+dx,at[1]]); }
    finally { await space('keyUp'); }
    assert.equal((await read()).selection,'Path','panning preserves the selection');
    // The baseline includes edge pixels. Remove the selection handles only
    // for the clean snapshot and reselect the same Path for the actual edits.
    await b.click([110,210]);
    await wait(s=>s.selection!=='Path','no selection handles in the paint baseline');
    await step('uncovered-artwork',read,{locate:true});
    await pickPath();
    pane=await wait(s=>s.selection==='Path'&&s.pane,'Path remains selected after pan');
  }
  assert(right()<left(),'canvas probes are clear of both popovers');
  await b.click([pane[0]+28,old.geometry.typeTrigger[1]+15]);
  const chips=(await wait(s=>s.swatches.length===2&&s.swatches,'two real gradient swatches')).map(s=>center(s.box));
  const snap=(name, opts={})=>step(name,read,{points:chips,...opts});
  const original=await snap('original');
  assert.deepEqual(original.probes,unchanged);
  const same=s=>assert(delta(s.paint,original.paint)<=2,'only original authored Path pixels');
  const firstSwatch=()=>wait(s=>s.swatches[0]?.box,'first gradient stop swatch');
  const open=async()=>{
    if(!(await read()).combo) await click(await firstSwatch());
    return wait(s=>s.combo,'real nested combo');
  };
  const combo=await open();
  const offset=relative(p.formatTrigger,p.panel);
  const panel=[combo.box[0]-offset[0],combo.box[1]-offset[1],...p.panel.slice(2)];
  assert.deepEqual(relative(combo.box,panel),offset);
  receipt.picker={panel,combo:combo.box};
  const fields = format => p.modes[format].map(f=>absolute(relative(f.box,p.panel),panel));
  const input = async(name, expected)=>{
    await wait(s=>s.active.id==='op-ime-input',name+' focus');
    if(expected===undefined)return;
    const at=await b.js('r133Copies.length');
    await b.key('a','KeyA',mod);
    await b.key('c','KeyC',mod);
    const actual=await until(()=>b.js(`r133Copies[${at}]`),name+' actual copied draft');
    assert.equal(actual,expected,name);
    receipt.drafts.push({step:name,value:actual});
  };
  const set=async text=>{
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text});
    await input('actual editable draft equals the typed text',text);
  };
  const show=async()=>{
    await click((await open()).box);
    const menu=await wait(s=>s.options.length===4&&s,'format list');
    assert.deepEqual(menu.options.map(o=>o.label),Object.keys(p.options));
    assert.deepEqual(relative(menu.list,panel),relative(p.optionsBox,p.panel));
    for(const option of menu.options)
      assert.deepEqual(relative(option.box,panel),relative(p.options[option.label],p.panel));
    return menu;
  };
  const choose=async (label, tag)=>{
    const menu=await show();
    await click(menu.options.find(o=>o.label===label).box);
    await wait(s=>s.combo?.label===label&&!s.list,label+' selected without a text commit');
    if(tag) await snap(tag);
  };

  await show();
  same(await snap('format-list'));
  await esc();
  await wait(s=>!s.combo&&s.active.label==='Stop 1 color','one Escape returns actual focus to the swatch');
  same(await snap('list-escape-swatch'));
  await enter();
  await wait(s=>s.combo?.label==='RGBA','Enter reopens the focused swatch');
  for(const [format,expected] of [
    ['RGBA','8'],['HEX','08BB68'],['CSS','rgba(8, 187, 104, 1)'],['HSL','152'],
  ]) {
    await choose(format,'format-'+format.toLowerCase());
    await b.key('Tab');
    await input('first editable '+format+' field',expected);
    await esc();
    await wait(s=>s.active.label==='Stop 1 color','editing Escape returns to swatch');
    const closed=await snap(format.toLowerCase()+'-unchanged');
    assert.deepEqual(closed.probes,unchanged);
    same(closed);
    await enter();
    await wait(s=>s.combo?.label===format,'same stop keeps last format');
  }
  await show();
  await b.key('ArrowUp','ArrowUp');
  await wait(s=>s.active.role==='option'&&s.active.label==='CSS','keyboard moved to CSS without selecting it');
  await enter();
  await wait(s=>!s.list&&s.combo?.label==='CSS','Enter selected the highlighted format');
  same(await snap('format-arrows'));

  await choose('RGBA');
  await click(fields('RGBA')[0]);
  await input('red field','8');
  await set('64');
  same(await snap('red-draft',{paint:true}));
  await b.key('Tab');
  await input('Tab committed red and focused green','187');
  const red=await snap('red-applied');
  assert.deepEqual(red.probes[0],[64,187,104]);
  assert(delta(red.paint,original.paint)>10);
  await esc();
  await undo();
  same(await snap('red-one-undo'));
  await open();

  await choose('HEX');
  await click(fields('HEX')[0]);
  await input('nested hex','08BB68');
  await set('11223340');
  await enter();
  await choose('CSS');
  await click(fields('CSS')[0]);
  await input('read CSS after the eight-digit HEX edit','rgba(17, 34, 51, 0.25098039215686274)');
  await set('rgb(200, 60, 50)');
  await enter();
  await click(fields('CSS')[0]);
  await input('CSS without alpha preserves HEX alpha','rgba(200, 60, 50, 0.25098039215686274)');
  await set('notacolor');
  await enter();
  await click(fields('CSS')[0]);
  await input('invalid CSS did not change anything','rgba(200, 60, 50, 0.25098039215686274)');
  await set('rgba(32, 96, 224, 0.5)');
  await enter();
  await click(fields('CSS')[0]);
  await input('explicit CSS color and alpha','rgba(32, 96, 224, 0.5019607843137255)');
  await esc();
  const css=await snap('css-applied');
  assert(delta(css.paint,original.paint)>25);
  await undo();
  await open();
  await click(fields('CSS')[0]);
  await input('one Undo skipped the invalid draft','rgba(200, 60, 50, 0.25098039215686274)');
  await esc();
  await undo();
  await undo();
  same(await snap('hex-and-css-return-to-original'));

  await choose('HSL');
  await click(fields('HSL')[0]);
  await input('HSL uses original RGB','152');
  await set('180');
  await b.key('Tab');
  await input('HSL Tab focused saturation','92');
  await click(fields('HSL')[3]);
  await input('HSL alpha','1');
  await set('0.625');
  await enter();
  await choose('CSS');
  await click(fields('CSS')[0]);
  await input('HSL replaced hue and alpha without altering the other components','rgba(8, 187, 187, 0.6235294117647059)');
  await esc();
  assert(delta((await snap('hsl-applied')).paint,original.paint)>15);
  await undo();
  await open();
  await click(fields('CSS')[0]);
  await input('one Undo only restored alpha','rgba(8, 187, 187, 1)');
  await esc();
  await undo();
  const final=await snap('restored-authored-color');
  assert.deepEqual(final.probes,unchanged);
  same(final);
  assert.equal(await digest(localFile),start,'author fixture was never written');
  await done();
}

for(const lane of ['wide','narrow']) {
  if(only!=='both' && only!==lane) continue;
  const old=JSON.parse(await readFile(new URL(`../r124-gradient-inspector/evidence/openpencil-${lane}/receipt.json`,import.meta.url)));
  await withDaemon(bundle,false,(base,file)=>withChrome(b=>exercise(b,file,base,lane,old)),op);
  console.log(`PASS R133b ${lane}: formats, focus, canonical alpha, Path pixels and isolated Undo`);
}
