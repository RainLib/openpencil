#!/usr/bin/env node
// Real editor camera, SkSL grid pixels and persisted setting in a disposable
// browser profile. No preview daemon is reused and no product hook is added.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,directory]=process.argv.slice(2);
assert(bundle && directory,'Usage: node replay.mjs PACKAGE OUT');
const out=resolve(directory), fixture=join(out,'pixel-grid.op');
const w=1024,h=768,crop=[96,112,352,240];
const digest=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'page',name:'Pixel grid witness',children:[]}]}));

function grid(img,box,background,pitch=0) {
  const [l,t,r,b]=box, color=Buffer.from(background,'hex');
  const ink=(x,y)=>!img.pixel(x,y).equals(color);
  let changed=0;
  for(let y=t;y<b;y++) for(let x=l;x<r;x++) {
    if(ink(x,y)) changed++;
    if(pitch && x+pitch<r) assert.equal(ink(x,y),ink(x+pitch,y),'horizontal grid pitch');
    if(pitch && y+pitch<b) assert.equal(ink(x,y),ink(x,y+pitch),'vertical grid pitch');
  }
  if(pitch) assert(changed>0 && changed<(r-l)*(b-t),'non-flat one-pixel line overlay');
  else assert.equal(changed,0,'flat crop');
  return changed;
}

await withDaemon(bundle,false,base=>withChrome(async b=>{
  let dpr=1;
  const pngs={},observations={};
  const box=id=>until(()=>b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.dataset.opBounds`),String(id)).then(rect=>rect.split(',').map(Number));
  const tap=async id=>{const [x,y,r,t]=await box(id);await b.click([(x+r)/2,(y+t)/2]);};
  const zoom=()=>b.js(`Number(document.querySelector('[data-op-a11y-id="43510"]')?.getAttribute('aria-label')?.replace('%',''))`);
  const doc=async()=> (await get(base,'/api/mcp/document')).document;
  const preference=()=>b.js(`JSON.parse(localStorage.getItem('openpencil-rust-web-settings::anon')??'{}').show_pixel_grid??null`);
  const navigation=async theme=>{
    await b.cdp('Page.navigate',{url:`${base}/?locale=en-US&theme=${theme}`});
    await box(3010);
    if((await box(3010))[0]>40) await tap(3010);
    await until(async()=> (await box(3010))[0]<20,'sidebar collapsed');
    await delay(450);await b.stable();
  };
  const high=async()=>{
    for(let i=0;i<20 && await zoom()<800;i++) {
      await b.click([w-24,h-24]);
      await delay(95);await b.stable();
    }
    await until(async()=>await zoom()===800,'actual 800% camera');
    await delay(300);await b.stable();
  };
  const take=async (tag,hex,pitch,area=crop)=>{
    await b.move([75,75]);await delay(220);await b.stable();
    const data=await b.shot(),img=screenPng(data);
    assert.deepEqual([img.width,img.height],[w*dpr,h*dpr]);
    pngs[tag]=img;
    observations[tag]={dpr,zoom:await zoom(),background:'#'+hex,pitch,
      changed:grid(img,area.map(x=>x*dpr),hex,pitch)};
    await writeFile(join(out,tag+'.png'),Buffer.from(data,'base64'));
  };
  const setGrid=async (value,key)=>{
    // System is the visible fixed row of the existing Agents & MCP modal.
    await b.click([574,26]);await delay(240);
    await b.click([483,88]);await delay(210);
    await b.key('Tab');
    const frame=await b.shot();
    await writeFile(join(out,`focused-${key===' '?'space':'enter'}.png`),Buffer.from(frame,'base64'));
    await b.key(key,key===' '?'Space':'Enter');
    await until(async()=>await preference()===value,`persist pixel grid ${value}`);
    await b.key('Escape');
    await delay(240);
  };
  const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});

  await b.size(w,h,dpr);
  await navigation('dark');
  const original=await doc();
  await take('dark-at-100','18181b',0);
  assert.equal(await zoom(),100);
  await high();
  await take('dark-grid','18181b',8);
  await space('rawKeyDown');
  await b.drag([530,400],[549,411]);
  await space('keyUp');
  await take('dark-panned','18181b',8);
  let changedPhase=0;
  for(let y=130;y<230;y++) for(let x=117;x<317;x++) {
    const now=pngs['dark-panned'].pixel(x,y);
    assert(now.equals(pngs['dark-grid'].pixel(x-19,y-11)),'grid translates with the document');
    if(!now.equals(pngs['dark-grid'].pixel(x,y))) changedPhase++;
  }
  assert(changedPhase>0,'pan changed the line phase');
  await setGrid(false,' ');
  await take('dark-off','18181b',0);
  await navigation('dark');assert.equal(await preference(),false);
  await high();await take('dark-reloaded-off','18181b',0);
  await setGrid(true,'Enter');
  await take('dark-enabled-again','18181b',8);
  assert.deepEqual(await doc(),original,'toggle/zoom/pan never rewrites the document');

  await navigation('light');assert.equal(await preference(),true);
  await high();await take('light-grid','f6f6f6',8);
  dpr=2;await b.size(w,h,dpr);
  await take('light-grid-dpr2','f6f6f6',16);

  await writeFile(join(out,'receipt.json'),JSON.stringify({digest,observations,changedPhase,
    controls:['Tab/Space off','reload stays off','Tab/Enter on'],probeZoom:800,unchangedDocument:true},null,2)+'\n');
}),fixture);
