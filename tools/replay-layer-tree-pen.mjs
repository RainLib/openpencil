#!/usr/bin/env node
// Public Pen reference only. Never pass a document URL. All edits are made on
// a new empty anonymous scratch in a disposable Chrome profile, while offline.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until, withChrome} from './replay-layer-tree-browser.mjs';

const [, , out] = process.argv;
assert.ok(out, 'Usage: node tools/replay-layer-tree-pen.mjs OUTPUT');
await mkdir(out, {recursive:true});
await withChrome(async browser => {
  const {cdp,js,size,click,drag,shot,stable} = browser;
  const save = async label => writeFile(join(out,label+'.png'), Buffer.from(await shot(),'base64'));
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try { return await js('document.readyState==="complete" && !!document.querySelector("canvas") && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")'); }
    catch { return false; }
  },'blank anonymous Pen editor',25000);
  const location = await js('location.href');
  assert.ok(/^https:\/\/app\.pen\.dev\/\?d=/.test(location), 'Anonymous scratch route');
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  await until(()=>js('!navigator.onLine'),'scratch stays offline');
  const guard = async () => assert.equal(await js('!navigator.onLine && location.href==='+JSON.stringify(location)),true);
  const button = label => js('(()=>{const e=Array.from(document.querySelectorAll("button")).find(e=>(e.getAttribute("aria-label")==='+JSON.stringify(label)+' ||e.textContent.trim()==='+JSON.stringify(label)+') && e.getBoundingClientRect().x>=0);if(!e)return null;const {x,y,width,height}=e.getBoundingClientRect();return [x+width/2,y+height/2];})()');
  const pressButton = async label => {
    await guard();
    await click(await until(()=>button(label),label));
    await stable();
  };
  const rows = () => js(`Array.from(document.querySelectorAll('[role=treeitem]'), e=>{
    const r=e.getBoundingClientRect(); return {id:e.dataset.layerNodeId,name:e.getAttribute('aria-label'),
      level:+e.getAttribute('aria-level'),selected:e.getAttribute('aria-selected')==='true',
      expanded:e.getAttribute('aria-expanded'),box:[r.x,r.y,r.width,r.height]};
  })`);
  if (!await button('Layers')) await pressButton('Sidebar');
  await until(async()=>{
    const frame=await button('Frame');
    return frame && frame[0]>402;
  },'rail finishes opening before input');
  await pressButton('Layers');
  await until(()=>js("!!document.querySelector('[role=tree]')"),'anonymous Layers tab ready');
  assert.deepEqual(await rows(), [], 'Do not edit an existing document');
  for (const [from,to] of [[[464,145],[825,471]],[[816,500],[1013,697]]]) {
    await pressButton('Frame');
    await guard();
    await drag(from,to);
  }
  for (const [from,to] of [[[509,201],[569,252]],[[601,233],[683,289]],[[690,320],[763,379]]]) {
    await pressButton('Rectangle');
    await guard();
    await drag(from,to);
  }
  if (!(await rows()).length) await pressButton('Layers');
  await until(()=>js("!!document.querySelector('[role=tree]')"),'Layers tab opens');
  const expansion = await js("Array.from(document.querySelectorAll('[role=treeitem][aria-expanded=false]')).find(e=>e.getAttribute('aria-label')==='Frame 1')?.querySelector('button')?.getBoundingClientRect().toJSON() ?? null");
  if (expansion) {
    await click([expansion.x+expansion.width/2,expansion.y+expansion.height/2]);
    await stable();
  }
  const environment = await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme: dark)").matches,offline:!navigator.onLine,title:document.title})');
  assert.deepEqual([environment.width,environment.height,environment.dpr,environment.dark],[1298,1029,2,true]);
  const full = await until(async()=>{
    const list=await rows(); return list.length===5 && list;
  },'two parent frames and three nested rectangles').catch(async error=>{
    await save('pen-unexpected-fixture');
    throw Error(error.message+' '+JSON.stringify(await rows()));
  });
  const [first,middle,last] = full.filter(e=>e.level===2);
  assert.ok(last);
  const parent = full.find(e=>e.expanded==='true');
  const other = full.find(e=>e.level===1 && e!==parent);
  const middleAt = (row, frac=.5) => [row.box[0]+130,row.box[1]+row.box[3]*frac];
  const rclick = async (row,modifiers=0) => {await click(middleAt(row),{modifiers});await stable();};
  const selected = async () => (await rows()).filter(r=>r.selected).map(r=>r.id);
  const observations = {environment, initial:full};
  await js(`(()=>{
    window.r12Events=[];
    for(const t of ['pointerdown','click','dragstart','dragenter','dragover','dragleave','drop','dragend','keydown']){
      document.addEventListener(t,e=>{if(e.isTrusted) window.r12Events.push({
        type:e.type,key:e.key,shift:!!e.shiftKey,meta:!!e.metaKey,
        x:e.clientX,y:e.clientY,row:e.target.closest?.('[role=treeitem]')?.dataset.layerNodeId,
        dropEffect:e.dataTransfer?.dropEffect,ms:+performance.now().toFixed(1),
      });});
    }
  })()`);
  await guard();
  await rclick(first);
  observations.single = await selected();
  await save('pen-single');
  await rclick(last,8);
  observations.shiftLast = await selected();
  await save('pen-shift-last');
  await rclick(middle,8);
  observations.shiftMiddle = await selected();
  await rclick(other,8);
  observations.shiftOther = await selected();
  await rclick(first);
  await rclick(last,4);
  observations.metaLast = await selected();
  await rclick(other,8);
  observations.shiftOtherAfterMeta = await selected();
  await rclick(first);
  await rclick(first,8);
  observations.shiftSame = await selected();
  await rclick(last,8);
  await rclick(middle,4);
  await rclick(first,8);
  observations.shiftFromFirstAfterRemovingMiddle = await selected();
  await rclick(first,4);
  await rclick(other,8);
  observations.shiftAfterRemovingAnchor = await selected();
  observations.events=await js('window.r12Events');
  assert.ok(observations.events.some(e=>e.type==='click' && e.shift),'Observe real Shift modifier on click');
  await writeFile(join(out,'pen-layer-trace.json'),JSON.stringify(observations,null,2)+'\n');
  console.log(JSON.stringify(Object.fromEntries(Object.entries(observations).filter(([k])=>!['initial','events'].includes(k)))));
});
