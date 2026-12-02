#!/usr/bin/env node
// Search the actual Pen command palette in a new, offline guest document.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen.mjs OUTPUT');
await mkdir(out,{recursive:true});

await withChrome(async b=>{
  await b.size(1298,1029,2);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
  const scratch=await until(()=>b.js(`location.origin==='https://app.pen.dev'&&/Sign In/.test(document.body.innerText)&&
    /untitled\\.pen/i.test(document.body.innerText)&&!!document.querySelector('[aria-label="Command palette"]')&&
    !document.querySelector('[role=treeitem]')&&location.href`).catch(()=>false),'blank signed-out Pen',27000);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  const guard=()=>b.js(`location.href===${JSON.stringify(scratch)}&&!navigator.onLine&&/Sign In/.test(document.body.innerText)`);
  assert(await guard());
  const locate=label=>b.js(`(()=>{const e=[...document.querySelectorAll('button')].find(e=>
    [e.getAttribute('aria-label'),e.title,e.textContent.trim()].includes(${JSON.stringify(label)}));
    if(!e)return null;const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];})()`);
  await b.js(`(()=>{window.r119Events=[];for(const type of ['pointerdown','keydown','beforeinput'])
    addEventListener(type,e=>{if(e.isTrusted)r119Events.push({type,key:e.key??null,data:e.data??null});},true);})()`);
  await b.click(await locate('Frame'));
  await b.drag([424,249],[774,532]);
  const inspector=await until(()=>b.js(`(()=>{const text=document.body.innerText.split('\\n');
    return text.includes('Frame 1')&&text.includes('Dimensions')&&text.slice(text.indexOf('Context'));
  })()`),'real selected frame inspector');
  await b.click(await locate('Command palette'));
  const state=()=>b.js(`(()=>{const e=document.activeElement;
    const panel=e.closest('[role=dialog]')??e.closest('[data-state]')??e.parentElement.parentElement.parentElement;
    return e.tagName==='INPUT'&&{role:e.getAttribute('role'),value:e.value,placeholder:e.placeholder,
      selected:e.selectionStart===0&&e.selectionEnd===e.value.length,
      panel:panel.innerText.trim().slice(0,1800),
      nodes:[...panel.querySelectorAll('[role=option],button')].map(n=>n.innerText.trim()||n.getAttribute('aria-label')).filter(Boolean).slice(0,45)};})()`);
  const opened=await until(state,'real palette input');
  const arrow=async (key,code,modifiers)=>{
    for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{type,key,code:key,
      modifiers,windowsVirtualKeyCode:code});
  };
  const queries={};
  for(const token of ['prototype','hotspot','interaction','link','slide','page']){
    assert(await guard());
    await b.key('a','KeyA',4);
    const current=await state();
    if(!current.selected){
      for(let i=0;i<=current.value.length;i++)await arrow('ArrowRight',39,0);
      for(let i=0;i<current.value.length;i++)await arrow('ArrowLeft',37,8);
    }
    assert((await state()).selected,'palette value selected');
    await b.cdp('Input.insertText',{text:token});
    await b.stable();
    const result=await state();
    assert.equal(result.value,token);
    queries[token]={shown:result.panel,rows:result.nodes};
  }
  const capture=await b.cdp('Page.captureScreenshot',{format:'png'});
  await writeFile(join(out,'pen-palette.png'),Buffer.from(capture.data,'base64'));
  const scripts=await b.js(`[...document.scripts].map(s=>s.src).filter(u=>u.includes('/_next/static/'))
    .map(u=>new URL(u).pathname).filter(u=>u.includes('/app/')||u.includes('/page-'))`);
  const trusted=await b.js('r119Events');
  assert(Object.keys(queries).every(word=>trusted.some(e=>e.type==='beforeinput'&&e.data===word)));
  const result={origin:'https://app.pen.dev',view:[1298,1029,2],offline:true,anonymous:true,
    browser:(await b.cdp('Browser.getVersion')).product,scripts,inspector,
    placeholder:opened.placeholder,queries,events:trusted.length};
  await writeFile(join(out,'pen-reference.json'),JSON.stringify(result,null,2)+'\n');
  console.log(JSON.stringify({queries:Object.fromEntries(Object.entries(queries).map(([k,v])=>[k,v.shown.slice(0,175)])),
    headings:inspector.slice(0,13),trustedEvents:trusted.length}));
});
