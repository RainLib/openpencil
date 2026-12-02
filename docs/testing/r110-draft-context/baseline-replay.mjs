#!/usr/bin/env node
// Mount the supplied package in a scratch daemon. No sends or real document writes.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,outArg,lane='narrow',theme='dark']=process.argv.slice(2);
const view={narrow:[820,900,2],wide:[1298,1029,2]}[lane];
assert(bundle&&outArg&&view&&['dark','light'].includes(theme),'Usage: node baseline-replay.mjs PACKAGE OUT narrow|wide dark|light');
const out=resolve(outArg),tag=`${lane}-${theme}`;
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const binary=join(bundle,'op_host_web_bg.wasm'), digest=hash(await readFile(binary));
const fixture=fileURLToPath(new URL('../r82-scale-tool/fixture.op',import.meta.url));
const mid=([x,y,w,h])=>[x+w/2,y+h/2];
await mkdir(out,{recursive:true});

await withDaemon(bundle,false,async base=>{
  assert.notEqual(new URL(base).port,'4310');
  assert.equal(hash(Buffer.from(await (await fetch(base+'/pkg/op_host_web_bg.wasm')).arrayBuffer())),digest);
  await withChrome(async b=>{
    const [w,h,dpr]=view;
    await b.size(...view);
    await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','*/api/ai/*']});
    assert(!(await b.cdp('Page.navigate',{url:`${base}/?locale=en-US&theme=${theme}`})).errorText);
    const nodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),box:[x,y,r-x,b-y]};
    })`);
    const find=async key=>(await nodes()).find(x=>x.id===key||x.label===key);
    const by=key=>until(()=>find(key),String(key),12000);
    const click=async key=>b.click(mid((await by(key)).box));
    const selection=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
    const sel=want=>until(async()=>JSON.stringify(await selection())===JSON.stringify(want),'selection '+want);
    const document=async()=>(await get(base,'/api/mcp/document')).document;
    await by('R82 Rectangle');
    const original=await document();
    await b.js(`window.r110=[];for(const t of ['pointerdown','pointerup','keydown','keyup','beforeinput','input'])
      addEventListener(t,e=>r110.push({t,key:e.key??null,trusted:e.isTrusted}),true)`);
    const settle=async()=>{await delay(110);await b.stable();};
    const state=async()=>({dock:(await by(7000)).box,selected:await selection(),focus:await b.js(`(()=>{
      const e=document.getElementById('op-ime-input');
      return {id:document.activeElement.id,left:e.style.left,top:e.style.top,transform:e.style.transform};
    })()`) });
    const trace={};
    const take=async key=>{
      await b.move([w*.53,h*.63]);await settle();
      trace[key]=await state();
      const png=await b.shot();
      await writeFile(join(out,`${tag}-${key}.png`),Buffer.from(png,'base64'));
      return screenPng(png);
    };
    await click('R82 Rectangle');await sel(['r82-box']);
    if((await by(3010)).box[0]>200){await click('Sidebar');await until(async()=>(await by(3010)).box[0]===12,'closed sidebar');}
    await settle();
    const [x,y,width]=(await state()).dock;
    await b.click([x+width*.52,y+12]);
    await until(()=>b.js(`document.activeElement.id==='op-ime-input'`),'draft IME');
    const before=await take('before');
    for(const type of ['rawKeyDown','keyUp']) await b.cdp('Input.dispatchKeyEvent',
      {type,key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8});
    const after=await take('after-backspace');
    let chipChanged=0;
    for(let py=Math.ceil((y+12)*dpr);py<(y+30)*dpr;py++)for(let px=Math.ceil((x+42)*dpr);px<(x+121)*dpr;px++){
      if(!before.pixel(px,py).equals(after.pixel(px,py)))chipChanged++;
    }
    assert.equal(chipChanged,0,'baseline label survives Backspace');
    assert.deepEqual(trace.before,trace['after-backspace'],'baseline focus and selection remain');
    await b.cdp('Input.insertText',{text:' tail'});await take('typing-with-label');
    await b.click([w*.24,h*.55]);await settle();
    if((await selection()).length)await b.key('Escape','Escape');
    await sel([]);await take('clear-after-typing');
    assert.deepEqual(await document(),original,'unchanged design, not just a stable screenshot');
    assert.equal(hash(await readFile(binary)),digest);
    const events=await b.js('window.r110');
    assert(events.length>10&&events.every(e=>e.trusted));
    const ai=b.events.filter(e=>e.method==='Network.requestWillBeSent'&&/\/api\/ai\//.test(e.params.request.url))
      .map(e=>[e.params.request.method,new URL(e.params.request.url).pathname]);
    assert(!ai.some(([method,path])=>method!=='GET' || /\/(standard|stream)$/.test(path)), 'no AI turn was requested');
    await writeFile(join(out,`${tag}.json`),JSON.stringify({digest,view,theme,chipChanged,trace,events,blockedAiReads:ai},null,2)+'\n');
    console.log(tag,{digest,chipChanged,trustedEvents:events.length,blockedAiReads:ai});
  });
},fixture);
