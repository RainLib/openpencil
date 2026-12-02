// UI-only guest session. The page clipboard starts empty and never sees the OS.
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const origin='https://app.pen.dev';
const allow=(url,method,type)=>publicPenBoot(url,method,type) ||
  (url.origin===origin&&method==='GET'&&
    /^\/(?:favicon\.svg|images\/pen-wordmark-(?:dark|light)\.png)$/.test(url.pathname));

function witness() {
  if(location.origin!=='https://app.pen.dev')return;
  const input=[], io=[];
  let clipboard=[];
  const summary=items=>items.map(item=>[...item.types]);
  const own={
    async write(items) {
      clipboard=[...items];
      io.push({method:'write',types:summary(clipboard),activation:navigator.userActivation.isActive});
    },
    async read() {
      io.push({method:'read',types:summary(clipboard),activation:navigator.userActivation.isActive});
      return [...clipboard];
    },
    async writeText(text) {
      return own.write([new ClipboardItem({'text/plain':new Blob([text],{type:'text/plain'})})]);
    },
    async readText() {
      io.push({method:'readText',types:summary(clipboard),activation:navigator.userActivation.isActive});
      const item=clipboard.find(e=>e.types.includes('text/plain'));
      return item?(await item.getType('text/plain')).text():'';
    },
  };
  Object.defineProperty(navigator,'clipboard',{value:own});
  const exec=document.execCommand.bind(document);
  document.execCommand=(verb,...args)=>{
    if(/^(copy|cut|paste)$/i.test(verb)) {
      io.push({method:'blocked execCommand '+verb});
      return false;
    }
    return exec(verb,...args);
  };
  for(const name of ['copy','cut','paste'])addEventListener(name,e=>{
    if(e.isTrusted) {
      io.push({method:'blocked native '+name});
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  },true);
  for(const name of ['click','contextmenu','pointerdown','pointerup','keydown'])addEventListener(name,e=>{
    if(!e.isTrusted)return;
    const el=e.target.closest?.('[role^=menuitem],button,[role=treeitem]');
    input.push({type:name,trusted:true,at:e.clientX===undefined?null:[e.clientX,e.clientY],
      key:e.key??null,button:e.button??null,
      modifiers:Number(e.altKey)+2*Number(e.ctrlKey)+4*Number(e.metaKey)+8*Number(e.shiftKey),
      label:el?.ariaLabel||el?.innerText?.trim()||null});
  },true);
  window.r147={input,io,types:()=>summary(clipboard),async ownHtml() {
    const item=clipboard.find(e=>e.types.includes('text/html'));
    return item?(await item.getType('text/html')).text():null;
  }};
}

function frame() {
  const box=e=>e&&[e.getBoundingClientRect().x,e.getBoundingClientRect().y,
    e.getBoundingClientRect().width,e.getBoundingClientRect().height].map(v=>+v.toFixed(4));
  const label=e=>e?.ariaLabel||(e?.tagName==='BODY'?null:e?.innerText?.trim().slice(0,160))||null;
  const visible=e=>{
    const [x,y,w,h]=box(e);
    return w>0&&h>0&&x+w>0&&y+h>0&&x<innerWidth&&y<innerHeight&&getComputedStyle(e).visibility==='visible';
  };
  const all=q=>[...document.querySelectorAll(q)].filter(visible);
  const desc=e=>({tag:e.tagName,role:e.getAttribute('role'),label:label(e),id:e.id||null,
    slot:e.getAttribute('data-slot'),box:box(e)});
  const row=e=>({...desc(e),level:Number(e.getAttribute('aria-level')),selected:e.ariaSelected==='true',
    expanded:e.ariaExpanded,active:e===document.activeElement});
  const item=e=>{
    const css=getComputedStyle(e);
    return {...desc(e),state:{
      ariaDisabled:e.getAttribute('aria-disabled'),dataDisabled:e.hasAttribute('data-disabled'),
      disabled:e.disabled===true,highlighted:e.hasAttribute('data-highlighted'),hover:e.matches(':hover'),
      color:css.color,background:css.backgroundColor,opacity:css.opacity,pointerEvents:css.pointerEvents,
    }};
  };
  const xywh=all('input').map(e=>[e.parentElement?.innerText?.trim(),e.value])
    .filter(([key])=>/^[XYWH]$/.test(key??''));
  return {
    active:desc(document.activeElement),
    menus:all('[role=menu]').map(e=>({...desc(e),items:all('[role^=menuitem]')
      .filter(it=>it.closest('[role=menu]')===e).map(item)})),
    rows:all('[role=treeitem]').map(row),
    buttons:all('button,[role=button]').map(desc).filter(v=>v.label),
    fields:Object.fromEntries(xywh),zoom:document.querySelector('button[aria-label="Zoom level"]')?.innerText.trim(),
    canvas:box(document.querySelector('[role=application]')),
    notSynced:/Not synced/.test(document.body.innerText), clipboard:r147.types(),
    toasts:all('[data-sonner-toast] [data-title]').map(e=>e.innerText),
  };
}

export const center=([x,y,w,h])=>[Math.round(x+w/2),Math.round(y+h/2)];
export const menuItems=ui=>ui.menus.flatMap(menu=>menu.items);
export const itemName=e=>e.label?.split('\n')[0];
export const bounds=n=>[n.x??0,n.y??0,n.width,n.height];

export async function openGuest(b,view,{extraPublicBoot=()=>false,beforeFreeze}={}) {
  await b.size(...view);
  const permitted=(...args)=>allow(...args)||extraPublicBoot(...args);
  const gate=await guardNetwork(b,permitted);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+witness+')()'});
  assert(!(await b.cdp('Page.navigate',{url:origin+'/'})).errorText);
  await until(()=>b.js(`/Sign In/.test(document.body?.innerText)&&/untitled[.]pen/i.test(document.body?.innerText)
    &&!!document.querySelector('canvas')`).catch(()=>false),'fresh signed-out editor',25000);
  const read=()=>b.js('('+frame+')()');
  const settled=async(ms=220)=>{await b.stable();await delay(ms);};
  const button=name=>until(async()=>(await read()).buttons.find(e=>e.label===name),name);
  const item=name=>until(async()=>menuItems(await read()).find(e=>itemName(e)===name),name);
  await button('Primitives');
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const start=await read();
  assert.deepEqual(start.rows,[],'empty guest canvas');
  assert.deepEqual(start.clipboard,[],'empty in-page clipboard');
  await beforeFreeze?.({read,button,settled});
  await gate.freeze();
  assert(!(await b.js('navigator.onLine')));
  const network=()=>{
    const {delivered,blocked}=gate.result();
    assert(delivered.every(([m,o,p,t])=>permitted(new URL(o+p),m,t)));
    return {publicGets:delivered.length,pageScripts:delivered.map(e=>e[2]).filter(p=>/\/page-[a-f0-9]+\.js$/.test(p)),
      blocked:blocked.length,applicationOrProviderRequestsDelivered:0};
  };
  const copyWire=async ()=>{
    const html=await b.js('r147.ownHtml()');
    const carrier=html?.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/)?.[1];
    return carrier?JSON.parse(Buffer.from(carrier,'base64').toString('utf8')).remoteData?.nodes:null;
  };
  const target=p=>b.js(`(()=>{const e=document.elementFromPoint(${p.join(',')});
    return {tag:e?.tagName,insideCanvas:!!e?.closest('[role=application]'),label:e?.ariaLabel??null};
  })()`);
  const accessible=async id=>{
    const {root}=await b.cdp('DOM.getDocument');
    const {nodeId}=await b.cdp('DOM.querySelector',{nodeId:root.nodeId,selector:'[id='+JSON.stringify(id)+']'});
    if(!nodeId)return null;
    const {nodes}=await b.cdp('Accessibility.getPartialAXTree',{nodeId,fetchRelatives:false});
    const [n]=nodes;
    return {role:n?.role?.value??null,name:n?.name?.value??null,
      properties:Object.fromEntries((n?.properties??[]).map(p=>[p.name,p.value?.value]))};
  };
  return {read,settled,button,item,target,accessible,copyWire,network,start,
    modifier:(await b.js('navigator.platform.includes("Mac")'))?4:2,
    browser:(await b.cdp('Browser.getVersion')).product};
}
