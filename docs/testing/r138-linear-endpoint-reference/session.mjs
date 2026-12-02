// R135's guest route, shared by the focused R138 probes. No product API or OS clipboard.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';
import { browserRun, center, chooser, svg, initialPenStops } from '../r124-gradient-inspector/browser.mjs';

const origin='https://app.pen.dev';
const guest='location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)';
const publicStatic=(url,method,type)=>publicPenBoot(url,method,type) ||
  (url.origin===origin && method==='GET' && /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));
export const authored=[22,98,68,22];

function installReadback() {
  const copies=[];
  window.r138Copies=copies;
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    async write(items) {
      for(const item of items) if(item.types.includes('text/html'))
        copies.push(await (await item.getType('text/html')).text());
    },
    async writeText() {},
  }});
  window.r138Trace=[];
  for(const type of ['pointerdown','pointermove','pointerup','keydown','keyup','contextmenu']) addEventListener(type,e=>{
    if(!e.isTrusted || (type==='pointermove' && !(e.buttons&1))) return;
    const modifiers=Number(e.altKey)+2*Number(e.ctrlKey)+4*Number(e.metaKey)+8*Number(e.shiftKey);
    window.r138Trace.push([type,e.clientX??null,e.clientY??null,e.buttons??null,e.key??null,modifiers]);
  },true);
}

function ui() {
  const box=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));
  };
  const visible=e=>{
    const [x,y,w,h]=box(e);
    return w>1&&h>1&&x<innerWidth&&y<innerHeight&&x+w>0&&y+h>0&&getComputedStyle(e).visibility!=='hidden';
  };
  const all=(q,root=document)=>root?[...root.querySelectorAll(q)].filter(visible):[];
  const label=e=>(e.innerText||e.getAttribute('aria-label')||'').trim();
  const tile=all('span,div').find(e=>!e.childElementCount&&e.innerText?.trim()==='Linear'&&!e.closest('[role=dialog]'));
  const entry=tile?.parentElement;
  const swatch=entry&&all('div,span,button',entry.parentElement.parentElement).find(e=>
    box(e)[2]===16&&box(e)[3]===16&&getComputedStyle(e).backgroundImage.includes('linear-gradient'));
  const name=all('input').find(e=>e.value==='Path'&&box(e)[1]<102&&!e.closest('[role=dialog]'));
  const toggle=all('button').find(e=>box(e)[1]>=52&&box(e)[1]<92&&
    e.querySelector('svg')?.getAttribute('class')?.includes('panel-right-open'));
  const dialog=all('[role=dialog][data-state=open]').find(e=>all('input',e).some(i=>/\d%$/.test(i.value)));
  return {zoom:document.querySelector('button[aria-label="Zoom level"]')?.innerText.trim(),
    path:name&&box(name),toggle:toggle&&box(toggle),rows:all('[role=treeitem]').length,
    entry:entry&&(swatch?box(swatch):[box(entry)[0]+4,box(entry)[1]+4,16,16]),
    gradient:dialog&&{box:box(dialog),fields:all('input',dialog).map(e=>e.value)},
    inputValues:all('input').filter(e=>name&&!e.closest('[role=dialog]')&&box(e)[0]>=box(name)[0]-15).map(e=>e.value),
    items:all('[role^=menuitem]').map(e=>({name:label(e),box:box(e),checked:e.getAttribute('aria-checked')})),
  };
}

function readPath(html) {
  const encoded=html.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
  assert(encoded,'rich Copy used the real Pen node carrier');
  const {remoteData}=JSON.parse(Buffer.from(encoded[1],'base64').toString('utf8'));
  const flatten=nodes=>nodes.flatMap(n=>[n,...flatten(n.children??[])]);
  const paths=flatten(remoteData.nodes).filter(n=>n.type==='path'&&n.fill?.type==='gradient');
  assert.equal(paths.length,1,'decoded one selected gradient Path');
  return paths[0];
}

export const round=v=>Number(v.toFixed(9))+0; // Canonicalize signed zero only.
export const segment=node=>{
  const {rotation=0,center:{x=.5,y=.5}={},size:{height=1}={}}=node.fill;
  const r=rotation*Math.PI/180;
  return [-1,1].map(sign=>[
    round((x-sign*Math.sin(r)*height/2)*node.width),
    round((y-sign*Math.cos(r)*height/2)*node.height),
  ]);
};
export const same=(a,b)=>a.length===b.length&&a.every((v,i)=>Math.abs(v-b[i])<1e-7);
export const shape=n=>[n.id,n.type,n.x,n.y,n.width,n.height,n.rotation??0,n.opacity??1,n.geometry];

export async function runGuest(out,view,exercise) {
  await withChrome(async b=>{
    await b.size(...view);
    const gate=await guardNetwork(b,publicStatic);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${installReadback})()`});
    const {step,receipt,mod,pickPath,undo,done}=await browserRun(b,out,'pen',view,gate,origin+'/');
    const read=()=>b.js(`(${ui})()`);
    const wait=(fn,label,ms=7000)=>until(async()=>fn(await read()),label,ms);
    const shot=name=>step(name,read);
    const click=box=>b.click(center(box));
    const control=name=>until(()=>b.js(`(()=>{
      const n=[...document.querySelectorAll('button,[role^=menuitem]')].find(n=>{
        const r=n.getBoundingClientRect();return r.width&&r.height&&
          (n.getAttribute('aria-label')===${JSON.stringify(name)}||n.innerText.trim()===${JSON.stringify(name)});
      });
      if(n){const r=n.getBoundingClientRect();return [r.x,r.y,r.width,r.height];}
    })()`),name,6500);

    await until(()=>b.js(`(${guest}) && !!document.querySelector("canvas")`).catch(()=>false),'signed-out guest',25000);
    assert.equal((await read()).rows,0,'profile has no pre-existing design');
    await control('Primitives');
    await gate.freeze();
    assert(!(await b.js('navigator.onLine')));
    receipt.offlineBeforeImport=true;
    receipt.fileChooser=await chooser(b,async()=>{
      await click(await control('Primitives'));
      await click(await control('Import Image or SVG…'));
    },svg);
    await until(()=>b.js('document.body.innerText.includes("r122-editable-import.svg")'),'real R122 SVG import',10000);
    await b.click([Math.round(view[0]*.61),195]);
    await delay(3400);
    await until(()=>b.js('!/Failed to load font/.test(document.body.innerText)'),'offline-font toast settled',9000);
    await step('artwork',read,{locate:true});
    const offset=receipt.artworkOrigin.map((v,i)=>v+authored[i]);
    const at=p=>p.map((v,i)=>v+offset[i]);
    const local=p=>p.map((v,i)=>round(v-offset[i]));
    const empty=[Math.round(view[0]*.66),246];
    const select=async()=>{
      await pickPath();
      const s=await wait(s=>s.path&&s,'selected real Path');
      if(!s.entry && s.toggle) await click(s.toggle);
      return wait(s=>s.entry&&s,'full Path Inspector');
    };
    await select();
    const editor=async()=>{
      const s=await read();
      if(s.gradient)return s;
      const chosen=s.entry?s:await select();
      await click(chosen.entry);
      const open=await wait(u=>u.gradient&&u,'actual Linear editor');
      assert.equal(open.zoom,'100%');
      return open;
    };
    const close=async()=>{if((await read()).gradient) {
      await b.key('Escape');
      await wait(s=>!s.gradient,'Linear editor closed');
    }};
    const copy=async()=>{
      const count=await b.js('r138Copies.length');
      await b.click(at([34,11]),{button:'right',modifiers:mod});
      const entry=await wait(s=>s.items.find(i=>/^Copy(?:\s+[⌘⌃].+)?$/.test(i.name)),'real Copy menu item');
      await click(entry.box);
      const html=await until(()=>b.js(`r138Copies.length>${count}&&r138Copies.at(-1)`),'in-page rich Copy');
      return readPath(html);
    };
    const baseline=await copy();
    assert.deepEqual([baseline.x,baseline.y,baseline.width,baseline.height],authored);
    assert.deepEqual(segment(baseline),[[0,0],[68,0]]);
    receipt.originalWire=baseline;
    receipt.pathOrigin=offset;
    const open=await editor();
    assert.deepEqual(open.gradient.fields,initialPenStops.flat());
    await shot('editor');
    const cursor=async p=>{
      await b.move(at(p)); await b.stable();
      return b.js(`getComputedStyle(document.elementFromPoint(${at(p).join(',')})).cursor`);
    };
    const traces=()=>b.js('r138Trace.length');
    const route=(from,to)=>b.js(`r138Trace.slice(${from},${to})`);
    const settings=async(desired,tag)=>{
      await close();
      await b.click(empty,{button:'right'});
      const opener=await wait(s=>s.items.find(i=>i.name==='Settings'),'visible context Settings');
      await b.move(center(opener.box));
      const names=['Show pixel grid','Snap to pixel grid','Snap to objects'];
      const checks=()=>wait(s=>names.every(name=>s.items.some(i=>i.name.toLowerCase()===name.toLowerCase()))
        && s.items.filter(i=>names.some(name=>name.toLowerCase()===i.name.toLowerCase())),'three actual context settings');
      const initial=await checks();
      const object=initial.find(i=>i.name.toLowerCase()==='snap to objects');
      assert(['true','false'].includes(object.checked));
      if(desired!==undefined && String(desired)!==object.checked) {
        await b.move([center(object.box)[0],center(opener.box)[1]+10]);
        await delay(100);
        await click(object.box);
        await wait(s=>s.items.some(i=>i.name===object.name&&i.checked===String(desired)),'object snapping checkbox changed');
      }
      const actual=await checks();
      await shot(tag);
      for(let i=0;i<2&&(await read()).items.length;i++) await b.key('Escape');
      await wait(s=>!s.items.length,'context menus dismissed');
      return {initial,actual};
    };
    try {
      await exercise({b,read,wait,shot,editor,close,select,copy,baseline,undo,cursor,traces,route,settings,at,local,receipt});
      assert(await b.js(guest));
      assert(!(await b.js('navigator.onLine')));
    } finally { await done(); }
  });
}
