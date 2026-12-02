import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual} from 'node:util';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {sha} from '../r137-linear-box/model.mjs';
import {locate,stage,target} from './model.mjs';

const saveRoute='/api/file/save';
function a11y() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    if(!(r>x&&b>y))return [];
    return [{id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      selected:e.getAttribute('aria-selected'),bounds:[x,y,r,b]}];
  });
}

export async function session(base,b,view,folder,wasmHash) {
  assert.equal(new URL(base).hostname,'127.0.0.1');
  const [w,,dpr]=view;
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  const wasm=base+'/pkg/op_host_web_bg.wasm';
  const response=await fetch(wasm,{cache:'no-store'});
  assert(response.ok&&sha(Buffer.from(await response.arrayBuffer()))===wasmHash);
  let saving=false;
  const gate=await guardNetwork(b,(url,method)=>localBoot(base)(url,method)||
    (url.origin===base&&method==='POST'&&(url.pathname==='/api/mcp/document'||(saving&&url.pathname===saveRoute))));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.r142Input=[];
    addEventListener("pointerdown",e=>{if(e.isTrusted)r142Input.push({at:[e.clientX,e.clientY],tag:e.target.tagName})},true);
  `});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  assert.deepEqual(await until(()=>b.js('document.readyState!=="loading"&&[innerWidth,innerHeight,devicePixelRatio]'),'viewport'),view);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
    &&e.params.response.status===200),'mounted exact release Wasm',15000);
  const mod=await b.js('navigator.platform.includes("Mac")?4:2');
  const rows=()=>b.js(`(${a11y})()`);
  const lookup=async(id,role)=> (await rows()).find(n=>(n.id===id||n.name===id)&&(!role||role===n.role));
  const find=(id,role)=>until(()=>lookup(id,role),`visible ${id}`,10000);
  const click=async(id,role,modifiers=0)=>{
    const [x,y,r,bottom]=(await find(id,role)).bounds;
    const point=[(x+r)/2,(y+bottom)/2];
    await b.click(point,{modifiers});
    return point;
  };
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const noSelection=()=>until(async()=>(await selected()).length===0,'blank canvas deselects');
  const mix=async()=>until(async()=>isDeepStrictEqual((await selected()).slice().sort(),target),'both actual selected layers',8000);
  const shot=async(tag)=>{
    await b.stable();
    const png=await b.shot(), bytes=Buffer.from(png,'base64');
    if(tag)await writeFile(join(folder,tag+'.png'),bytes);
    return {image:screenPng(png),sha256:sha(bytes)};
  };
  const openLayers=async()=>{
    await find('4000');
    if(!(await lookup('1000'))) {
      if(!(await lookup('1011')))await click('3010');
      await click('1011');
    }
    await find('R142 Text Shader','treeitem');
  };
  const closeLayers=async()=>{
    if((await find('4000')).bounds[0]>0)await click('3010');
    await until(async()=>(await lookup('4000'))?.bounds[0]===0,'left sidebar folded');
  };
  const position=async()=>{
    await openLayers();
    await closeLayers();
    await b.key('0','Digit0',mod);
    await until(async()=>(await lookup('43510'))?.name==='100%','actual 100% zoom');
    const shot0=(await shot()).image;
    const start=locate(shot0,dpr,true);
    assert(start,'authored first registration square is visible');
    const delta=stage.map((v,i)=>v-start[i]/dpr);
    const p=[Math.min(w-100,450),200], q=p.map((v,i)=>v+delta[i]);
    const d=p.map((v,i)=>v+Math.max(0,60-q[i])), u=q.map((v,i)=>v+Math.max(0,60-q[i]));
    await b.move(d);
    await b.down(d,{button:'middle',buttons:4});
    await b.move(u,{button:'middle',buttons:4});
    await b.up(u,{button:'middle'});
    await b.click([stage[0]+40,stage[1]-60]);
    await noSelection();
  };
  const registered=async(tag)=>{
    const frame=await shot(tag), origin=locate(frame.image,dpr);
    assert(origin,`${tag}: both registration squares must be visible and 100%`);
    return {...frame,origin};
  };
  const choose=async(textOnly=false)=>{
    await openLayers();
    await delay(200); // Wait for the sidebar's opening motion to leave its rows stationary.
    try {
      if(!(await lookup('Shader glyphs','treeitem'))) {
        await click('R142 Text Shader','treeitem');
        await b.key('ArrowRight');
      }
      await click('Shader glyphs','treeitem');
      await until(async()=>isDeepStrictEqual(await selected(),['r142-ink']),'actual glyph selection',8000);
      if(!textOnly) {
        await click('Shader rectangle','treeitem',mod);
        await mix();
      }
    } catch(error) {
      console.log({selected:await selected(),layerRows:(await rows()).filter(row=>row.role==='treeitem'),
        inputs:await b.js('r142Input')});
      await shot('selection-debug');
      throw error;
    }
    await closeLayers();
  };
  const waitDoc=(value,label)=>until(async()=>isDeepStrictEqual(await doc(),value),label,12000);
  const fileSave=async()=>{
    const first=b.events.length;
    saving=true;
    try {
      await click('File menu','button');
      await click('Save','menuitem');
      const entry=await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+saveRoute),'actual File Save',10000);
      assert.equal(entry.params.response.status,200);
      await until(()=>b.events.some(e=>e.method==='Network.loadingFinished'
        &&e.params.requestId===entry.params.requestId),'save finished');
      return entry.params.response.status;
    } finally {saving=false;}
  };
  return {b,dpr,mod,click,lookup,find,doc,waitDoc,selected,noSelection,mix,position,registered,choose,fileSave,rows,
    network:()=>gate.result().delivered.every(([,origin])=>origin===base)};
}
