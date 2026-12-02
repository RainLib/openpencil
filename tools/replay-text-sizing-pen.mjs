#!/usr/bin/env node
// Reference measurement through normal UI in a new, offline anonymous scratch.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from './replay-layer-tree-browser.mjs';

const [,,out]=process.argv;
assert.ok(out,'Usage: node tools/replay-text-sizing-pen.mjs OUTPUT');
await mkdir(out,{recursive:true});
await withChrome(async ({cdp,js,size,click,key,drag,shot,stable})=>{
  const modes=['Auto width','Auto height','Fixed size'];
  const trace=[];
  const write=()=>writeFile(join(out,'pen-sizing.ndjson'),trace.map(v=>JSON.stringify(v)).join('\n')+'\n');
  const save=async name=>writeFile(join(out,name+'.png'),Buffer.from(await shot(),'base64'));
  const at=({box:[x,y,w,h]})=>[x+w*.62,y+h/2];
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try{return await js('document.readyState==="complete" && !!document.querySelector("canvas") && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")');}
    catch{return false;}
  },'fresh anonymous editor',25000);
  const scratch=await js('location.href');
  assert.match(scratch,/^https:\/\/app\.pen\.dev\/\?d=/);
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  await until(()=>js('!navigator.onLine'),'offline scratch');
  const guard=async()=>assert.equal(await js('!navigator.onLine && location.href==='+JSON.stringify(scratch)),true);
  const buttons=label=>js(`Array.from(document.querySelectorAll('button')).filter(e=>
    [e.textContent.trim(),e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)}) &&
    e.getBoundingClientRect().left>=0 && e.getBoundingClientRect().width>0).map(e=>{
      const r=e.getBoundingClientRect();return {box:[r.x,r.y,r.width,r.height]};
    })`);
  const press=async label=>{
    await guard();await click(at(await until(async()=> (await buttons(label))[0],label)));await stable();
  };
  const layers=()=>js(`Array.from(document.querySelectorAll('[role=treeitem]'),e=>{
    const r=e.getBoundingClientRect();return {label:e.getAttribute('aria-label'),
      selected:e.getAttribute('aria-selected')==='true',box:[r.x,r.y,r.width,r.height]};
  })`);
  if(!(await buttons('Layers')).length)await press('Sidebar');
  await until(async()=> (await buttons('Frame'))[0]?.box[0]>=390,'tool rail is docked');
  await press('Layers');
  await until(()=>js('!!document.querySelector("[role=tree]")'),'Layers');
  assert.deepEqual(await layers(),[],'Only an empty anonymous editor may be used');
  await press('Frame');
  await drag([462,211],[1008,557]);
  await press('Text');
  await click([530,308]);
  await cdp('Input.insertText',{text:'Studio notes'});
  await key('Escape');
  if(!(await layers()).length)await press('Layers');
  const row=await until(async()=> (await layers()).find(e=>e.label==='Studio notes'),'new Text layer',8000);
  await click(at(row));

  await js(`(()=>{
    const rect=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const read=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||null,
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,72),value:e.matches('input')?e.value:null,
      disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',checked:e.getAttribute('aria-checked'),
      pressed:e.getAttribute('aria-pressed'),background:getComputedStyle(e).backgroundColor,box:rect(e)});
    const pane=e=>{const [x,y,w,h]=rect(e);return x>=1067&&x<1290&&y>=52&&w>0&&h>0&&getComputedStyle(e).visibility==='visible';};
    window.r21Read=()=>({
      controls:[...document.querySelectorAll('input,button,[role=combobox],[role=option],[role=menuitem]')].filter(pane).map(read),
      headings:[...document.querySelectorAll('h1,h2,h3,h4,div,span,label')].filter(e=>e.childElementCount===0&&pane(e)&&
        ['Context','Alignment','Position','Layout','Dimensions','Resizing','Appearance','Fill','Typography','Line height','Letter spacing','Effects','Code','Export'].includes(e.textContent.trim())).map(read),
      overlay:[...document.querySelectorAll('[role=menu],[role=listbox],[role=tooltip]')].filter(e=>rect(e)[2]>0).map(read),
      focus:read(document.activeElement===document.body?null:document.activeElement),
    });
    window.r21Events=[];
    for(const type of ['pointerdown','keydown','input','focusin','focusout'])document.addEventListener(type,e=>{
      if(e.isTrusted)window.r21Events.push({type,key:e.key??null,data:e.data??null,meta:e.metaKey??null,focus:read(document.activeElement===document.body?null:document.activeElement),t:+performance.now().toFixed(2)});
    },true);
  })()`);
  const inspect=()=>js('window.r21Read()');
  const section=(p,label)=>p.headings.find(e=>e.text===label)?.box[1];
  const getFields=p=>{
    const range=(label,low,high)=>p.controls.filter(e=>e.tag==='INPUT'&&e.box[1]>=section(p,label)+low&&e.box[1]<section(p,label)+high);
    const [w,h]=range('Dimensions',12,42).sort((a,b)=>a.box[0]-b.box[0]);
    const [line,spacing]=range('Line height',10,32).sort((a,b)=>a.box[0]-b.box[0]);
    const font=range('Typography',40,74).find(e=>e.box[0]>1150);
    assert.ok(w&&h&&line&&spacing&&font,'rendered W/H and typography fields');
    return {w,h,font,line,spacing};
  };
  const capture=async (stage,screenshot=false)=>{
    await guard();await stable();
    const panel=await inspect();
    const fields=getFields(panel);
    trace.push({stage,fields,modes:panel.controls.filter(e=>modes.includes(e.label)),headings:panel.headings,
      overlays:panel.overlay,focus:panel.focus,selected:(await layers()).filter(e=>e.selected).map(e=>e.label)});
    if(screenshot)await save(stage);
    await write();
    console.log(stage,...Object.entries(fields).map(([name,e])=>name+'='+e.value+(e.disabled?' disabled':'')));
    return fields;
  };
  const select=label=>press(label);
  const moveField=async (field)=>{
    const e=getFields(await inspect())[field];
    assert.equal(e.disabled,false,field+' must have a live input');
    await click(at(e));
    await stable();
    const f=(await inspect()).focus;
    assert.equal(f?.tag,'INPUT'); assert.deepEqual(f.box,e.box);
  };
  const replace=async value=>{
    await key('a','KeyA',4);
    if(value) await cdp('Input.insertText',{text:value});
    else for(const type of ['rawKeyDown','keyUp'])await cdp('Input.dispatchKeyEvent',{type,key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8});
  };
  const set=async (field,value,exit='Enter')=>{
    await guard();await moveField(field);await replace(value);await key(exit);await stable();
  };
  const undo=async()=>{await key('z','KeyZ',4);await stable();};
  await until(async()=> (await inspect()).controls.some(e=>e.label==='Auto width'),'Text Layout');
  trace.push({stage:'environment',observed:await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,offline:!navigator.onLine})')});
  await capture('auto-width-default',true);
  await select('Auto height');
  await capture('auto-height',true);
  await set('w','72');
  await capture('width-72-wrap',true);
  await select('Fixed size');
  await capture('fixed-size',true);
  await set('h','64');
  await capture('fixed-height-64',true);
  await undo();
  await capture('undo-fixed-height');
  await undo();
  await capture('undo-fixed-mode');

  // Probe the visible prefix and text forms. The resulting displays and
  // auto-height readouts are observable; no service/storage is inspected.
  const snapshot=await inspect(), line=getFields(snapshot).line;
  const prefix=snapshot.controls.find(e=>e.tag==='BUTTON'&&e.box[0]===line.box[0]&&e.box[1]===line.box[1]);
  assert.ok(prefix);
  await click(at(prefix));
  await capture('line-prefix-click');
  await set('line','24');
  await capture('line-bare-24',true);
  await set('line','175');
  await capture('line-bare-175');
  await set('font','24','Tab');
  await capture('font-24-tab-line',true);
  await replace('45');
  await key('Escape');
  await capture('line-draft-escape');
  await undo();
  await capture('undo-font-size');
  await set('line','150%');
  await capture('line-percent-150',true);
  await set('font','24','Tab');
  await capture('line-percent-font-24');
  await key('Escape');
  await undo();
  await capture('undo-percent-font-size');
  await set('line','24px');
  await capture('line-px-24');
  await set('line','32px');
  await capture('line-px-32');
  await set('line','28');
  await capture('line-bare-28');
  await set('line','Auto');
  await capture('line-typed-auto');
  await set('line','150%');
  await set('line','');
  await capture('line-cleared',true);
  await undo();
  await capture('undo-line-clear');
  await select('Auto width');
  await capture('restored-auto-width',true);
  await moveField('line');
  await key('ArrowUp');
  await capture('line-percent-arrow-up');
  await key('Enter');
  await capture('line-percent-arrow-enter');
  await set('line','150%');
  await moveField('line');
  await key('ArrowUp');
  await key('Escape');
  await capture('line-percent-arrow-escape');
  await set('line','Auto');
  await moveField('line');
  await key('ArrowUp');
  await capture('line-auto-arrow-up');
  await key('Enter');
  await capture('line-auto-arrow-enter');
  await set('font','24');
  await set('font','');
  await capture('font-cleared',true);
  trace.push({stage:'trusted-events',events:await js('window.r21Events')});
  await write();
});
