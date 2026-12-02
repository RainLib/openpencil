#!/usr/bin/env node
// Trusted guest UI only. The clipboard adapter never accesses the OS.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';
import { browserRun, center, chooser, svg, initialPenStops } from '../r124-gradient-inspector/browser.mjs';

const cases={
  start:['start',-17,-15],end:['end',18,19],endFree:['end',18,31],
  center:['center',13,21],fillCenter:['fillCenter',13,21],firstStop:['firstStop',17,0],
  heldEscape:['start',-17,-15],openUndo:['start',-17,-15],
};
const [out, lane='both', spec='lifecycle,start,end,endFree,center,fillCenter,firstStop,heldEscape,openUndo'] = process.argv.slice(2);
const exercises=spec.split(',');
assert(out && ['both','wide','narrow'].includes(lane) && exercises.every(s=>s==='lifecycle'||Object.hasOwn(cases,s)),
  'Usage: node probe.mjs OUT [both|wide|narrow] [comma-separated cases]');
const origin = 'https://app.pen.dev';
const guest = 'location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)';
const publicStatic = (url,method,type) => publicPenBoot(url,method,type) ||
  (url.origin===origin && method==='GET' && /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

function clipboard() {
  window.r135Copies = [];
  Object.defineProperty(navigator, 'clipboard', {configurable:true, value:{
    async write(items) {
      for(const item of items) if(item.types.includes('text/html'))
        window.r135Copies.push(await (await item.getType('text/html')).text());
    },
    async writeText() {},
  }});
  window.r135Trace=[];
  for(const type of ['pointerdown','pointermove','pointerup','keydown','contextmenu']) {
    addEventListener(type,e=>{
      if(!e.isTrusted || (type==='pointermove' && !(e.buttons&1))) return;
      window.r135Trace.push([type,e.clientX??null,e.clientY??null,e.buttons??null,e.key??null]);
    },true);
  }
}

function ui() {
  const box = e => {
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(n=>Math.round(n*1000)/1000);
  };
  const visible = e => {
    const [x,y,w,h]=box(e);
    return w>1 && h>1 && x<innerWidth && y<innerHeight && x+w>0 && y+h>0 &&
      getComputedStyle(e).visibility!=='hidden';
  };
  const all=(sel,root=document)=>root?[...root.querySelectorAll(sel)].filter(visible):[];
  const text=e=>e?.innerText?.trim()??'';
  const icon=e=>e?.querySelector('svg')?.getAttribute('class');
  const leaf=all('span,div').find(e=>e.childElementCount===0 && text(e)==='Linear' && !e.closest('[role=dialog]'));
  const trigger=leaf?.parentElement;
  const swatch=trigger && all('div,span,button',trigger.parentElement.parentElement).find(e=>
    box(e)[2]===16 && box(e)[3]===16 && getComputedStyle(e).backgroundImage.includes('linear-gradient'));
  const dialogs=all('[role=dialog][data-state=open]');
  const dialog=dialogs.find(e=>all('input',e).some(n=>/\d%$/.test(n.value)));
  const name=all('input').find(e=>!e.closest('[role=dialog]') && e.value==='Path' && box(e)[1]<102);
  const toggle=all('button').find(e=>box(e)[1]>=52 && box(e)[1]<92 && icon(e)?.includes('panel-right-open'));
  const trailing=name&&all('button').find(e=>{
    const [x,y,w,h]=box(e);
    return x>=innerWidth-47 && y>=59 && y<=61 && w===24 && h===24;
  });
  const sidebar=all('button').find(e=>e.getAttribute('aria-label')==='Sidebar');
  const stop=dialog&&all('button',dialog).find(e=>box(e)[2]===16&&box(e)[3]===16);
  const rail=all('div',dialog).find(e=>box(e)[2]>200 && getComputedStyle(e).backgroundImage.startsWith('linear-gradient(to right'));
  const selected=all('[role=treeitem]').filter(e=>e.getAttribute('aria-selected')==='true');
  const zoom=document.querySelector('button[aria-label="Zoom level"]');
  const items=all('[role=menuitem]').map(e=>({name:text(e),box:box(e)}));
  const active=document.activeElement;
  return {
    zoom:zoom&&text(zoom), name:name&&box(name), inspectorToggle:toggle&&box(toggle),
    inspectorControl:trailing&&{box:box(trailing),icon:icon(trailing),label:trailing.getAttribute('aria-label')},
    sidebar:sidebar&&{box:box(sidebar),title:sidebar.title||null,pressed:sidebar.getAttribute('aria-pressed')},
    rows:all('[role=treeitem]').map(e=>text(e).split('\n')[0]),
    selected:selected.map(e=>({name:text(e).split('\n')[0],box:box(e)})),
    entry:trigger&&{box:box(trigger),swatch:swatch?box(swatch):[box(trigger)[0]+4,box(trigger)[1]+4,16,16]},
    gradient:dialog&&{box:box(dialog),rail:rail&&box(rail),
      types:all('[role=combobox]',dialog).map(text),fields:all('input',dialog).map(e=>e.value),
      stopSwatch:stop&&box(stop)},
    nested:dialog && dialogs.find(d=>d!==dialog)?box(dialogs.find(d=>d!==dialog)):undefined,
    items,
    active:{tag:active.tagName,value:active.value??null,role:active.getAttribute('role')},
    inputs:all('input').filter(e=>!e.closest('[role=dialog]')&&name&&box(e)[0]>=box(name)[0]-15)
      .map(e=>[e.getAttribute('aria-label'),e.value]),
  };
}

function findGradient(html) {
  const encoded=html.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
  assert(encoded,'real rich Copy contains Pen’s node carrier');
  const {remoteData}=JSON.parse(Buffer.from(encoded[1],'base64').toString('utf8'));
  const flatten=nodes=>nodes.flatMap(n=>[n,...flatten(n.children??[])]);
  const nodes=flatten(remoteData.nodes).filter(n=>
    n.type==='path' && [n.fill].flat().some(fill=>fill?.type==='gradient'));
  assert.equal(nodes.length,1,'carrier contains one actual gradient Path');
  return nodes[0];
}

async function observe(path, view, exercise) {
  return withChrome(async b=>{
    await b.size(...view);
    const gate=await guardNetwork(b,publicStatic);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+clipboard+')()'});
    const {step,receipt,mod,pickPath,undo,done}=await browserRun(b,path,'pen',view,gate,origin+'/');
    receipt.exercise=exercise;
    const read=()=>b.js('('+ui+')()');
    const wait=(pred,label,ms=7000)=>until(async()=>pred(await read()),label,ms);
    const click=box=>b.click(center(box));
    const at=(name)=>step(name,read);
    const key=(key,code=key,mods=0)=>b.key(key,code,mods);
    const control=label=>until(()=>b.js('(()=>{const e=[...document.querySelectorAll("button,[role^=menuitem]")].find(e=>{const r=e.getBoundingClientRect();return r.width&&r.height&&(e.getAttribute("aria-label")==='+JSON.stringify(label)+'||e.innerText.trim()==='+JSON.stringify(label)+');});if(e){const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];}})()'),label,6500);

    await until(()=>b.js('('+guest+') && !!document.querySelector("canvas")').catch(()=>false),'signed-out guest editor',25000);
    assert.equal((await read()).rows.length,0,'fresh unsigned guest');
    await control('Primitives');
    await gate.freeze();
    receipt.offlineBeforeImport=!(await b.js('navigator.onLine'));
    assert(receipt.offlineBeforeImport);
    receipt.fileChooser=await chooser(b,async()=>{
      await click(await control('Primitives'));
      await click(await control('Import Image or SVG…'));
    },svg);
    await until(()=>b.js('document.body.innerText.includes("r122-editable-import.svg")'),'imported SVG root',10000);
    // The same offline-font toast used by R124 can temporarily cover a node.
    await b.click([Math.round(view[0]*.61),195]);
    await delay(3400);
    await until(()=>b.js('!/Failed to load font/.test(document.body.innerText)'), 'guest font toast settled',9000);
    await step('artwork',read,{locate:true});
    const selectPath=async()=>{
      await pickPath();
      const chosen=await wait(s=>s.name&&s,'selected editable Path');
      if(chosen.entry)return chosen;
      if(chosen.inspectorToggle)await click(chosen.inspectorToggle);
      return wait(s=>s.entry&&s,'expanded Inspector');
    };
    const selected=await selectPath();
    assert.equal(selected.zoom,'100%');
    const [ax,ay]=receipt.artworkOrigin;
    const points={start:[ax+22,ay+98],end:[ax+90,ay+98],center:[ax+56,ay+98],
      fillCenter:[ax+56,ay+109],firstStop:[ax+22,ay+116],lastStop:[ax+90,ay+116],
      empty:[Math.round(view[0]*.66),246]};
    receipt.points=points;
    const editor=async()=>{
      let s=await read();
      if(!s.entry)s=await selectPath();
      if(!s.gradient)await click(s.entry.swatch);
      return wait(s=>s.gradient?.rail&&s,'real Linear gradient editor');
    };
    const copy=async()=>{
      const s=await read();
      const row=s.selected.find(n=>n.name==='Path');
      const count=await b.js('r135Copies.length');
      if(row)await b.click([Math.min(199,center(row.box)[0]),center(row.box)[1]],{button:'right'});
      else await b.click(points.fillCenter,{button:'right',modifiers:mod});
      const option=await wait(s=>s.items.find(v=>/^Copy(?:\s+[⌘⌃].+)?$/.test(v.name)),'real Layers Copy');
      await click(option.box);
      const html=await until(()=>b.js('r135Copies.length>'+count+' && r135Copies.at(-1)'),'isolated rich Copy');
      return findGradient(html);
    };
    const cursor=async p=>{
      await b.move(p); await b.stable();
      return b.js('(()=>{const e=document.elementFromPoint('+p.join(',')+');return e&&[e.tagName,getComputedStyle(e).cursor];})()');
    };
    await at('selected');
    receipt.originalWire=await copy();
    await editor();
    const open=await at('editor');
    assert.equal(open.zoom,'100%','a fresh fixture stays at 100%');
    assert.deepEqual(open.gradient.fields,initialPenStops.flat());
    receipt.cursors={};
    for(const [name,point] of Object.entries(points))receipt.cursors[name]=await cursor(point);
    if(exercise==='lifecycle'){
      receipt.cursorSweep={};
      for(const name of ['start','end','firstStop','center','fillCenter']) {
        const [x,y]=points[name];
        receipt.cursorSweep[name]=[];
        const offsets=[-12,-10,-9,-8,-7,-6,-5,5,6,7,8,9,10,12];
        for(const [dx,dy] of [[0,0],...offsets.flatMap(d=>[[d,0],[0,d]])])
          receipt.cursorSweep[name].push([dx,dy,(await cursor([x+dx,y+dy]))?.[1]??null]);
      }
      await b.move(points.center);
      await at('hover-guide-midpoint');
      await b.move(points.fillCenter);
      await at('hover-fill-midpoint');
      await b.move(points.empty);
      await at('hover-exit');
      await click(open.gradient.stopSwatch);
      await wait(s=>s.nested,'nested color—not a second gradient');
      await at('nested');
      await key('Escape');
      await wait(s=>s.gradient&&!s.nested,'first Escape closes only the nested color');
      await at('nested-escape');
      await key('Escape');
      await wait(s=>!s.gradient&&s.name,'second Escape closes the gradient but keeps the Path');
      await at('escape');
      receipt.escapedWire=await copy();
      await editor();
      await b.click(points.empty);
      await at('empty-canvas');
      await editor();
      await click((await read()).name);
      await at('inspector-name');
      await editor();
      const disclosure=(await read()).inspectorControl;
      assert(disclosure,'actual trailing Inspector disclosure');
      await click(disclosure.box);
      await at('inspector-folded');
      const expand=(await read()).inspectorToggle;
      if(expand) {
        await click(expand);
        await at('inspector-reopened');
      }
      if((await read()).gradient)await key('Escape');
      await b.click(points.empty);
      await at('deselected');
    } else {
      const [anchor,dx,dy]=cases[exercise];
      const from=points[anchor];
      const to=[from[0]+dx,from[1]+dy];
      receipt.drag={anchor,from,to,traceFrom:await b.js('r135Trace.length')};
      await b.drag(from,to,{mid:async()=>{
        await at('drag-held');
        if(exercise==='heldEscape'){
          await key('Escape');
          await at('held-escape');
        }
      }});
      await at('drag-released');
      receipt.drag.traceTo=await b.js('r135Trace.length');
      if(exercise==='openUndo'){
        await undo();
        const undone=await at('undo-open');
        if((await read()).gradient) await key('Escape');
        if(undone.paint?.some(rgb=>rgb.some((v,i)=>v!==[24,24,27][i]))) receipt.undoWire=await copy();
      }else{
        // Preserve the actual open/closed result before pressing Esc.
        if((await read()).gradient){ await key('Escape'); await wait(s=>!s.gradient,'Esc dismisses the gradient editor'); }
        await at('drag-escape');
        receipt.dragWire=await copy();
        await undo();
        const undone=await at('undo');
        if(undone.paint?.some(rgb=>rgb.some((v,i)=>v!==[24,24,27][i]))) {
          await pickPath();
          receipt.undoWire=await copy();
        }
        await key('Z','KeyZ',mod|8);
        const redone=await at('redo');
        if(redone.paint?.some(rgb=>rgb.some((v,i)=>v!==[24,24,27][i]))) {
          await pickPath();
          receipt.redoWire=await copy();
        }
      }
    }
    assert(await b.js(guest));
    receipt.trace=await b.js('window.r135Trace');
    await done();
    console.log(view[0]+' × '+view[1]+' '+exercise+': signed-out receipt saved in '+path);
  });
}

await mkdir(out,{recursive:true});
for(const [name,w] of [['wide',1100],['narrow',760]])if(lane==='both'||lane===name) {
  for(const exercise of exercises)await observe(join(out,name,exercise),[w,760,2],exercise);
}
