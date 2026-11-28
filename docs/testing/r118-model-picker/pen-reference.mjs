#!/usr/bin/env node
// Public static boot and trusted input on an anonymous offline scratch tab.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from './network.mjs';

const [dir, lane='narrow', theme='dark'] = process.argv.slice(2);
const view = {narrow:[820,900,2],wide:[1298,1029,2]}[lane];
assert(dir&&view&&['dark','light'].includes(theme),'Usage: node pen-reference.mjs OUT narrow|wide dark|light');
const out=resolve(dir), tag=`${lane}-${theme}`, [w,h]=view;
const midpoint=([x,y,width,height])=>[x+width/2,y+height/2];
await mkdir(out,{recursive:true});

function snapshot() {
  const box=e=>[e.getBoundingClientRect().x,e.getBoundingClientRect().y,
    e.getBoundingClientRect().width,e.getBoundingClientRect().height].map(v=>Number(v.toFixed(2)));
  const visible=e=>{const [x,y,w,h]=box(e); return w>0&&h>0&&x+w>0&&y+h>0&&x<innerWidth&&y<innerHeight&&
    getComputedStyle(e).visibility!=='hidden';};
  const name=e=>e.getAttribute('aria-label');
  const detail=e=>{
    if(!e||e===document.body) return null;
    const st=getComputedStyle(e);
    return {box:box(e),id:e.id,role:e.getAttribute('role'),tag:e.tagName,label:name(e),
      text:(e.innerText??'').trim().slice(0,340),tab:e.tabIndex,active:e===document.activeElement,
      value:e.matches('input')?e.value:null,placeholder:e.getAttribute('placeholder'),
      expanded:e.getAttribute('aria-expanded'),checked:e.getAttribute('aria-checked'),popup:e.getAttribute('aria-haspopup'),
      controls:e.getAttribute('aria-controls'),disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true'||e.hasAttribute('data-disabled'),
      highlighted:e.hasAttribute('data-highlighted'),state:e.getAttribute('data-state'),
      icon:e.querySelector('svg')?.getAttribute('class')??null,css:[st.backgroundColor,st.color,st.borderColor,st.borderRadius,st.fontSize]};
  };
  const buttons=[...document.querySelectorAll('button')].filter(visible);
  const edit=[...document.querySelectorAll('[contenteditable=true]')].find(e=>visible(e)&&box(e)[1]>innerHeight/2);
  const add=buttons.find(e=>name(e)==='Add to context'), send=buttons.find(e=>name(e)==='Send message');
  let dock=add;
  while(dock&&(!dock.contains(edit)||!dock.contains(send)))dock=dock.parentElement;
  const trigger=buttons.filter(e=>dock?.contains(e)&&e!==send&&e!==add&&!name(e)&&!e.innerText.trim()&&box(e)[0]<box(send)[0])
    .sort((a,b)=>box(b)[0]-box(a)[0])[0];
  const dialogs=[...document.querySelectorAll('[role=dialog]')].filter(visible);
  const dialog=dialogs.find(e=>/Image model/.test(e.innerText)&&/SVG provider/.test(e.innerText));
  const childMenus=[...document.querySelectorAll('[role=menu],[role=listbox]')].filter(visible);
  const selection=getSelection();
  const text=n=>n.nodeType===Node.TEXT_NODE?n.data:n.nodeType!==Node.ELEMENT_NODE||n.getAttribute('contenteditable')==='false'
    ?'':[...n.childNodes].map(text).join('');
  const range=()=>{
    if(!edit)return null;
    const walker=document.createTreeWalker(edit,NodeFilter.SHOW_TEXT);
    for(let t;(t=walker.nextNode());){
      if(!t.data.trim()||t.parentElement.closest('[contenteditable=false]'))continue;
      const r=document.createRange();r.selectNodeContents(t);
      const b=r.getBoundingClientRect();
      if(b.width) return [b.x,b.y,b.width,b.height];
    }
    return null;
  };
  const textStatus=dialog&&[...dialog.querySelectorAll('div,p,span')].find(e=>e.childElementCount===0&&e.innerText.trim()==='No models found');
  return {theme:document.documentElement.classList.contains('dark')?'dark':'light',dock:detail(dock),trigger:detail(trigger),
    edit:detail(edit),text:edit?text(edit):null,draftRange:range(),active:detail(document.activeElement),send:detail(send),
    caret:edit?.contains(selection?.anchorNode)?{offset:selection.anchorOffset,segment:selection.anchorNode.nodeValue,collapsed:selection.isCollapsed}:null,
    chips:[...(edit?.querySelectorAll('[contenteditable=false]')??[])].filter(visible).map(detail),
    dialogs:dialogs.map(detail),dialog:detail(dialog),status:detail(textStatus),menus:childMenus.map(detail),
    search:detail(dialog?.querySelector('[role=combobox]')),
    groups:buttons.filter(e=>dialog?.contains(e)&&/^(Image model|SVG provider|Add more providers)/.test(e.innerText.trim())).map(detail),
    items:[...document.querySelectorAll('[role^=menuitem],[role=option]')].filter(visible).map(detail),
    notices:[...document.querySelectorAll('[role=alert],[role=status]')].filter(visible).map(detail)};
}

await withChrome(async b=>{
  await b.size(...view);
  await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
  const gate=await guardNetwork(b,publicPenBoot), trace={}, revisions=[];
  let error;
  const get=()=>b.js(`(${snapshot})()`);
  const ready=()=>b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body?.innerText) &&
    /untitled\.pen/i.test(document.body?.innerText) && !!document.querySelector('[aria-label="Add to context"]')`);
  const safe=async()=>{assert(await ready()); assert.equal(await b.js('navigator.onLine'),false);};
  const click=async row=>{await safe();assert(row?.box);await b.click(midpoint(row.box));};
  const press=async (key,code=key,windowsVirtualKeyCode)=>{
    await safe();
    if(windowsVirtualKeyCode)for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode});
    else await b.key(key,code);
    await b.stable();
  };
  const fullKey=async key=>{
    await safe();
    const space=key===' ', payload={key,code:space?'Space':'Enter',windowsVirtualKeyCode:space?32:13};
    await b.cdp('Input.dispatchKeyEvent',{...payload,type:'keyDown',text:space?' ':'\r',unmodifiedText:space?' ':'\r'});
    await b.cdp('Input.dispatchKeyEvent',{...payload,type:'keyUp'});await b.stable();
  };
  const safeKey=async key=>{
    const a=(await get()).active;
    assert(a?.label!=='Send message' && a?.label!=='Sign In','no protected activation');
    return fullKey(key);
  };
  const take=async (name,png=false)=>{
    await delay(260);await b.stable();
    const row=trace[name]=await get();
    if(png){
      const boxes=(name==='footer'&&row.dialogs.length?row.dialogs.map(m=>m.box):
        [row.dialog?.box,row.trigger?.box,...row.menus.map(m=>m.box)]).filter(Boolean);
      const x=Math.max(0,Math.floor(Math.min(...boxes.map(a=>a[0])))-8);
      const y=Math.max(0,Math.floor(Math.min(...boxes.map(a=>a[1])))-8);
      const right=Math.min(w,Math.ceil(Math.max(...boxes.map(a=>a[0]+a[2])))+8);
      const bottom=Math.min(h,Math.ceil(Math.max(...boxes.map(a=>a[1]+a[3])))+8);
      const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x,y,width:right-x,height:bottom-y,scale:1}});
      await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(data,'base64'));
    }
    return row;
  };
  const group=async name=>until(async()=>(await get()).groups.find(v=>v.text.startsWith(name)),name);
  const open=async name=>{
    if((await get()).trigger?.expanded!=='true')await click((await get()).trigger);
    await until(async()=>{const s=await get();return s.trigger?.expanded==='true'&&s.dialog;},'visible floating picker');
    return take(name,true);
  };
  const down=async name=>{
    const control=await group(name);
    if(control.expanded!=='true')await click(control);
    await until(async()=>(await get()).items.length,'visible '+name+' options');
  };
  const close=async()=>{
    for(let i=0;i<3&&((await get()).dialog||(await get()).menus.length);i++) {await press('Escape');await delay(260);}
    assert(!(await get()).dialog && !(await get()).menus.length,'closed chooser');
  };
  const bodyTap=async()=>{await safe();await b.click([w*.23,h*.62]);await b.stable();};
  try {
    assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
    await until(()=>ready().catch(()=>false),'fresh anonymous Pen',25000);
    assert.equal(await b.js('document.querySelectorAll(\'[role="treeitem"]\').length'),0);
    await gate.freeze();
    await b.js(`window.r118=[];for(const type of ['pointermove','pointerdown','pointerup','click','keydown','keyup','focusin','beforeinput'])
      addEventListener(type,e=>{if(!e.isTrusted)return;const entry={type,key:e.key??null,detail:e.detail??null,data:e.data??null,
        label:e.target.getAttribute('aria-label'),role:e.target.getAttribute('role'),target:e.target.tagName};
        r118.push(entry);queueMicrotask(()=>entry.prevented=e.defaultPrevented);},true)`);
    if((await get()).theme!==theme){
      const pos=expression=>until(()=>b.js(`(()=>{const e=${expression};if(!e)return null;
        const r=e.getBoundingClientRect();return r.width&&[r.x+r.width/2,r.y+r.height/2]})()`),'Pen appearance');
      await b.click(await pos(`document.querySelector('button[aria-label="Settings"]')`));
      await b.click(await pos(`[...document.querySelectorAll('[role=dialog] button')].find(e=>e.innerText.trim()===${JSON.stringify(theme==='light'?'Light':'Dark')})`));
      await until(async()=>(await get()).theme===theme,'requested actual theme');
      await press('Escape');
      await until(async()=>!(await get()).dialogs.some(e=>e.text.startsWith('Settings')),'closed appearance settings');
      await delay(260);
    }
    await open('blank');
    for(let i=0;i<4&&(await get()).trigger?.expanded==='true';i++){
      await press('Tab');await take('tab-'+i);
    }
    await open('blank-return');
    await safe();await b.move(midpoint((await group('Image model')).box));await take('image-hover');
    await down('Image model');await take('image-pointer',true);
    const imageButton=midpoint((await group('Image model')).box);
    await safe();await b.down(imageButton);await b.up(imageButton);await take('image-trigger-click');
    await down('Image model');
    await press('ArrowDown');await take('image-arrow');
    await press('Escape');await take('image-escape');
    await close();await open('blank-before-image-choice');
    await down('Image model');
    const nextImage=(await get()).items.find(e=>e.text.startsWith('Nano Banana 2'));
    if(nextImage&&!nextImage.disabled){await click(nextImage);await take('image-choice');}
    await open('blank-after-image-choice');
    await safe();await b.move(midpoint((await group('SVG provider')).box));await take('svg-hover');
    await down('SVG provider');await take('svg-pointer',true);
    await bodyTap();await take('svg-outside');
    await close();await open('blank-before-svg-choice');
    await down('SVG provider');
    const nextSvg=(await get()).items.find(e=>e.text.startsWith('pen.dev pro'));
    if(nextSvg&&!nextSvg.disabled){await click(nextSvg);await take('svg-choice');}
    await open('blank-after-svg-choice');await close();

    const start=[Math.round(w*.43),Math.round(h*.36)], end=[start[0]+100,start[1]+60];
    await bodyTap();await press('r','KeyR',82);await b.drag(start,end);
    await until(async()=>(await get()).chips.some(c=>c.text==='Rectangle'),'trusted drawing selected the new layer');
    await open('selected');await close();await bodyTap();
    await until(async()=>!(await get()).chips.length,'deselected live Rectangle');
    await click((await get()).edit);
    await b.cdp('Input.insertText',{text:'R118 offline draft'});await press('ArrowLeft','ArrowLeft',37);
    await open('draft-no-layer');await close();
    await safe();await b.click([start[0]+50,start[1]+30]);
    await until(async()=>(await get()).chips.some(c=>c.text==='Rectangle'),'selected Rectangle with an existing draft');
    await delay(300);
    const ed=(await get()).draftRange;
    await click({box:ed});await press('ArrowLeft','ArrowLeft',37);
    await until(async()=>(await get()).edit.active,'draft focus and caret');
    await take('draft-before');
    await open('selected-draft');await down('SVG provider');await take('selected-draft-svg',true);
    await press('Escape');await take('selected-draft-child-escape');await close();await take('draft-after');
    await bodyTap();await take('draft-after-canvas');
    assert.equal((await get()).text,'R118 offline draft');

    // Reach the actual chevron sequentially from the draft, then try keyboard
    // opening. Do not activate anything unless the intended control has focus.
    await click((await get()).edit);
    for(let i=0;i<6&&!(await get()).trigger?.active;i++){
      await press('Tab');revisions.push((await get()).active);
    }
    if((await get()).trigger?.active){
      await safeKey(' ');await take('draft-keyboard-open');
      if((await get()).dialog){
        for(let i=0;i<4&&(await get()).dialog;i++){
          await press('Tab');const tab=await take('draft-tab-'+i);
          if(tab.active?.text.startsWith('Image model')){
            await safeKey(' ');await take('draft-image-keyboard',true);break;
          }
        }
      }
      await close();
    }
    await open('before-footer');
    await click(await group('Add more providers'));await take('footer',true);
  } catch(e) { error=e;await take('error').catch(()=>{}); }
  const input=await b.js('window.r118??[]').catch(()=>[]);
  await writeFile(join(out,`${tag}.json`),JSON.stringify({view,theme,trace,revisions,input,network:gate.result(),error:error?.message},null,2)+'\n');
  console.log(tag,{snapshots:Object.keys(trace),input:input.length,error:error?.message});
  if(error)throw error;
});
