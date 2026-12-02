#!/usr/bin/env node
// Observe public Pen with a fresh profile. No edits happen before offline.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';

const [output,lane='narrow',scheme='dark'] = process.argv.slice(2);
const size = { narrow:[820,900,2],wide:[1298,1029,2] }[lane];
assert(output && size && ['dark','light'].includes(scheme),'Usage: pen-reference.mjs OUT narrow|wide dark|light');
const out = resolve(output), tag = `${lane}-${scheme}`;
await mkdir(out,{recursive:true});
const names = ['Add image or file','Add from workspace','Choose a style','Pick a skill'];
const center = ([x,y,w,h]) => [x+w/2,y+h/2];

function inspect() {
  const box = e => { const r=e.getBoundingClientRect(); return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(2)); };
  const menu = document.querySelector('[role="menu"][data-state="open"]');
  const add = document.querySelector('button[aria-label="Add to context"]');
  const edit = [...document.querySelectorAll('[contenteditable="true"]')].find(e=>box(e)[1]>innerHeight/2);
  const dialogs = [...document.querySelectorAll('[role="dialog"]')].filter(e=>box(e)[2]>0 && box(e)[3]>0);
  const send = document.querySelector('button[aria-label="Send message"]');
  let dock = add;
  while (dock && (!dock.contains(edit) || !dock.contains(send))) dock = dock.parentElement;
  const css = (e,extra=false) => {
    if (!e) return null;
    const s=getComputedStyle(e);
    const vals=Object.fromEntries(['backgroundColor','color','fontFamily','fontSize','fontWeight','lineHeight',
      'letterSpacing','padding','borderRadius','borderColor','borderWidth','boxShadow','columnGap','textTransform',
      'opacity','outline'].map(k=>[k,s[k]]));
    return { box:box(e),role:e.getAttribute('role'),tag:e.tagName,label:e.getAttribute('aria-label'),
      expanded:e.getAttribute('aria-expanded'),popup:e.getAttribute('aria-haspopup'),id:e.id,
      disabled:e.disabled||e.getAttribute('aria-disabled')==='true',active:e===document.activeElement,
      highlight:e.hasAttribute('data-highlighted'),text:(e.innerText??'').trim().slice(0,250),
      icon:e.querySelector('svg')?.getAttribute('class')??null,
      ...(extra?{css:vals,iconBox:e.querySelector('svg')&&box(e.querySelector('svg'))}:{}) };
  };
  const selection = getSelection();
  return {add:css(add,true),dock:css(dock,true),edit:css(edit),menu:css(menu,true),focus:css(document.activeElement),
    caret:edit?.contains(selection?.anchorNode)?{offset:selection.anchorOffset,collapsed:selection.isCollapsed}:null,
    items:[...(menu?.querySelectorAll('[role^="menuitem"]')??[])].map(e=>css(e,true)),
    heading:css(menu?.firstElementChild,true),dialogs:dialogs.map(e=>css(e,true)),
    otherOverlays:[...document.querySelectorAll('[role="listbox"],[role="search"],[role="menu"]')].filter(e=>box(e)[2]>0).map(e=>css(e)),
    activeTheme:document.documentElement.className,
    inspector:[...document.querySelectorAll('input')].filter(e=>box(e)[0]>innerWidth-229 && box(e)[2]>0)
      .filter(e=>['X','Y','W','H'].includes(e.parentElement.innerText.trim()))
      .map(e=>[e.parentElement.innerText.trim(),e.value]),
  };
}

await withChrome(async b=>{
  await b.size(...size);
  await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:scheme}]});
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await until(()=>b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText)
    && /untitled\\.pen/i.test(document.body.innerText) && document.querySelector('[aria-label="Move"]')
    && document.querySelector('[aria-label="Add to context"]') && !document.querySelector('[role="treeitem"]')`)
    .catch(()=>false),'fresh anonymous editor',25000);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  if (scheme==='light') {
    const button = async expr => until(()=>b.js(`(()=>{const e=${expr};if(!e)return;const r=e.getBoundingClientRect();return r.width&&[r.x+r.width/2,r.y+r.height/2]})()`),'Pen Appearance button');
    await b.click(await button(`document.querySelector('button[aria-label="Settings"]')`));
    await b.click(await button(`[...document.querySelectorAll('[role="dialog"] button')].find(e=>e.innerText.trim()==='Light')`));
    await until(()=>b.js(`document.documentElement.classList.contains('light') || !document.documentElement.classList.contains('dark')`),'light theme');
    await b.key('Escape','Escape');
    await until(()=>b.js(`![...document.querySelectorAll('[role="dialog"]')].some(e=>e.innerText.startsWith('Settings'))`),'settings closed');
  }
  await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  await b.js(`window.r103=[];for(const type of ['pointerdown','pointerup','keydown','keyup','click','beforeinput'])
    addEventListener(type,e=>r103.push({type, key:e.key, label:e.target.getAttribute('aria-label'),
      role:e.target.getAttribute('role'), trusted:e.isTrusted}),true)`);
  const read = ()=>b.js(`(${inspect})()`);
  const states = {};
  const take = async name=>{
    await delay(160); await b.stable();
    const state = await read(); states[name]=state;
    await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(await b.shot(),'base64'));
    await writeFile(join(out,`${tag}-partial.json`),JSON.stringify(states,null,2)+'\n');
    return state;
  };
  const openPointer = async name=>{
    await b.click(center((await read()).add.box));
    const s=await take(name);
    assert.equal(s.add.expanded,'true'); assert.equal(s.focus.role,'menu');
    assert.deepEqual(s.items.map(e=>e.label??e.text),names);
    return s;
  };
  const escape = async name=>{
    await b.key('Escape','Escape');
    await until(async()=>!(await read()).menu,'Escape closes menu');
    return take(name);
  };
  const press = async key=>{
    const space = key===' ';
    const event = {key,code:space?'Space':'Enter',windowsVirtualKeyCode:space?32:13};
    await b.cdp('Input.dispatchKeyEvent',{type:'keyDown',...event,text:space?' ':'\r'});
    await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',...event});
  };
  const clickItem = async index=>{
    const row=(await read()).items[index]; assert.equal(row.label??row.text,names[index]);
    await b.click(center(row.box));
  };
  const [w,h]=size;
  const a=[Math.round(w*.43),Math.round(h*.36)], z=[a[0]+100,a[1]+60];
  const empty=[w*.23,h*.66];
  const fileRequests=()=>b.events.filter(e=>e.method==='Page.fileChooserOpened');
  await take('blank');
  await openPointer('blank-menu');
  const {result} = await b.cdp('Runtime.evaluate',{expression:'document.querySelector(\'[role="menu"][data-state="open"]\')'});
  const ax = (await b.cdp('Accessibility.getPartialAXTree',{objectId:result.objectId,fetchRelatives:true})).nodes
    .map(n=>({role:n.role?.value,name:n.name?.value,ignored:n.ignored,
      properties:Object.fromEntries((n.properties??[]).map(p=>[p.name,p.value?.value]))}));
  await b.cdp('Runtime.releaseObject',{objectId:result.objectId});
  await b.key('ArrowDown','ArrowDown');
  const first = await take('blank-highlight');
  assert(first.items[0].active||first.items[0].highlight);
  await press('Enter');
  await until(()=>fileRequests().length===1,'one intercepted file chooser');
  await take('blank-file');
  // Only probe Pen's Enter on an empty composer. Space is measured on a draft.
  await b.key('Tab','Tab',8);
  assert((await read()).add.active);
  await press('Enter'); await take('blank-keyboard-enter');
  if ((await read()).menu) await b.key('Escape','Escape');
  await b.click(empty);
  await b.key('r','KeyR'); await b.drag(a,z);
  const selected = await take('selected');
  assert(selected.edit.text.includes('Rectangle'));
  await openPointer('selected-menu');
  await clickItem(1);
  const workspace=await take('workspace');
  assert(workspace.dialogs.some(d=>d.text.includes('No session credentials available')));
  await b.key('Escape','Escape');
  await until(async()=>!(await read()).dialogs.some(d=>d.text.includes('Attach from workspace')),'workspace closes');
  await b.click([(a[0]+z[0])/2,(a[1]+z[1])/2]);
  const s=await read();
  await b.click(center(s.edit.box));
  await until(async()=>(await read()).edit.active,'draft focused');
  await b.cdp('Input.insertText',{text:'R103 local scratch draft\nSecond offline draft line'});
  const draft=await take('draft');
  assert(draft.edit.text.includes('Second offline draft line'));
  await openPointer('draft-menu');
  await escape('draft-escape');
  const back = await read();
  assert.equal(back.edit.text,draft.edit.text);
  assert.deepEqual(back.inspector,draft.inspector);
  if (!back.add.active) {
    await b.click(center(back.edit.box));
    await b.key('Tab','Tab',8);
  }
  assert((await read()).add.active,'keyboard is on Add to context, not the draft');
  await press(' ');
  const space = await take('keyboard-space');
  assert(space.menu && space.items[0].active);
  await b.key('Tab','Tab');
  assert((await take('keyboard-tab')).items[0].active);
  await b.key('ArrowDown','ArrowDown');
  await take('keyboard-second');
  const restored=await escape('keyboard-escape');
  assert(restored.edit.active && restored.edit.text===draft.edit.text);
  await openPointer('before-outside');
  await b.click(empty);
  const outside=await take('outside');
  assert(!outside.menu && outside.edit.active && outside.edit.text===draft.edit.text);
  assert.deepEqual(outside.caret,draft.caret);
  assert.deepEqual(outside.inspector,draft.inspector);
  await b.click([(a[0]+z[0])/2,(a[1]+z[1])/2]);
  // Inspect the actual offline destinations, not any signed-in service.
  await openPointer('before-style'); await clickItem(2); await take('style');
  await b.key('Escape','Escape');
  const maybe = await read();
  if (maybe.dialogs.length || maybe.menu) await b.click(empty);
  await openPointer('before-skill'); await clickItem(3); await take('skill');
  assert.equal(await b.js('navigator.onLine'),false);
  const input=await b.js('r103');
  const physical=input.filter(e=>/^(pointer|key)/.test(e.type));
  assert(physical.length && physical.every(e=>e.trusted));
  const asset=await b.js(`performance.getEntriesByType('resource').map(e=>new URL(e.name).pathname)
    .find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1)??null`);
  await writeFile(join(out,tag+'.json'),JSON.stringify({size,scheme,asset,states,ax,input,chooser:fileRequests().map(e=>e.params.mode)},null,2)+'\n');
  console.log(tag,asset,states['blank-menu'].menu?.box,states['draft-menu'].menu?.box,`trusted inputs ${physical.length}`);
});
