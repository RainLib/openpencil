#!/usr/bin/env node
// Trusted gestures on fresh offline guest canvases and their own page clipboard.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {bounds, center, itemName, menuItems, openGuest} from './session.mjs';

const [out, only]=process.argv.slice(2);
assert(out&&(!only||['1298','760'].includes(only)),'Usage: node pen.mjs OUT [1298|760]');
await mkdir(out,{recursive:true});
const designs=[
  {view:[1298,1029,2],empty:[831,556],source:[504,228,74,46],second:[642,196,45,30],
    container:[471,598,150,132],a:[724,408],b:[930,778],multi:[791,529],
    multiReverse:[812,647],keyboard:[798,860]},
  {view:[760,760,2],empty:[486,410],source:[467,206,74,46],second:[592,290,45,30],
    container:[469,552,112,86],a:[501,422],b:[662,585]},
].filter(d=>!only||String(d.view[0])===only);
const save=(name,data)=>writeFile(join(out,name+'.png'),Buffer.from(data,'base64'));
const focus=ui=>{const {tag,role,label}=ui.active;return {tag,role,label};};
const outline=ui=>ui.rows.map(({label,level,selected},row)=>({row,label,level,selected}));
const selection=ui=>outline(ui).filter(row=>row.selected).map(row=>row.row);
const shapeOnly=rows=>rows.map(({label,level})=>[label,level]);
const min=points=>[Math.min(...points.map(p=>p[0])),Math.min(...points.map(p=>p[1]))];
const difference=(a,b)=>a.map((v,i)=>v-b[i]);

function colourBox(png,[x,y,w,h],dpr,hex) {
  const rgb=[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16));
  const shot=screenPng(png), box=[Infinity,Infinity,-1,-1];
  for(let v=(y-4)*dpr;v<(y+h+4)*dpr;v++)for(let u=(x-4)*dpr;u<(x+w+4)*dpr;u++) {
    if(!shot.pixel(u,v).every((n,i)=>n===rgb[i]))continue;
    box[0]=Math.min(box[0],u); box[1]=Math.min(box[1],v);
    box[2]=Math.max(box[2],u+1); box[3]=Math.max(box[3],v+1);
  }
  assert(box.every(Number.isFinite)&&box[2]>box[0]&&box[3]>box[1],'find the unselected ink of the synthetic rectangle');
  return [box[0],box[1],box[2]-box[0],box[3]-box[1]].map(n=>n/dpr);
}

async function probe(b,design,receipt) {
  const [w,h,dpr]=design.view, prefix='pen-'+w+'-';
  const s=await openGuest(b,design.view);
  const io=()=>b.js('r147.io');
  const ink=async source=>colourBox(await b.shot(),design.source,dpr,source.fill);
  const push=async label=>b.click(center((await s.button(label)).box));
  const crop=async(name,[x,y,width,height])=>{
    const l=Math.max(0,Math.floor(x)), t=Math.max(0,Math.floor(y));
    const shot=await b.cdp('Page.captureScreenshot',{format:'png',
      clip:{x:l,y:t,width:Math.min(w,Math.ceil(x+width))-l,height:Math.min(h,Math.ceil(y+height))-t,scale:1}});
    await save(prefix+name,shot.data);
  };
  const close=()=>until(async()=>!(await s.read()).menus.length,'context menu closed');
  const rowState=async ui=>{
    const menu=ui.menus.find(m=>m.items.some(e=>itemName(e)==='Paste here'));
    const row=menu?.items.find(e=>itemName(e)==='Paste here');
    if(!row)return null;
    const [x,y,width,height]=row.box;
    const swatch=[...screenPng(await b.shot()).pixel(
      Math.floor((x+width-13)*dpr),Math.floor((y+height/2)*dpr))];
    return {box:row.box,state:row.state,focus:focus(ui),swatch,ax:await s.accessible(row.id)};
  };
  const openBlank=async p=>{
    const hit=await s.target(p);
    assert(hit.insideCanvas,'right click belongs to the canvas');
    await b.click(p,{button:'right'});
    await s.item('Paste here');
    await s.settled();
    const ui=await s.read();
    const menu=ui.menus.find(m=>m.items.some(e=>itemName(e)==='Paste here'));
    assert.deepEqual(menu.items.map(itemName),['Paste here','Settings'],'the two-row blank menu, not a node menu');
    return {point:p,box:menu.box,items:menu.items.map(e=>({name:itemName(e),box:e.box})),hit,
      selection:selection(ui)};
  };
  const empty=async ()=>{
    const a={before:focus(await s.read())};
    assert.deepEqual(await io(),[],'no clipboard calls before the empty trial');
    a.menu=await openBlank(design.empty);
    a.idle=await rowState(await s.read());
    await crop('empty-idle',a.menu.box);
    await b.move(center(a.idle.box));
    await s.settled();
    a.hover=await rowState(await s.read());
    await crop('empty-hover',a.menu.box);
    await b.click(center(a.hover.box));
    await s.settled(400);
    const ui=await s.read();
    a.after={menus:ui.menus.length,focus:focus(ui),outline:outline(ui),toasts:ui.toasts,clipboard:await io()};
    if(ui.menus.length){await b.key('Escape');await close();}
    return a;
  };
  const draw=async(tool,[x,y,width,height])=>{
    const before=await s.read(), idx=await b.js('r147.input.length');
    const getDrawn=async()=>{
      const ui=await s.read();
      return ui.rows.length===before.rows.length+1&&ui.rows.find(r=>r.selected);
    };
    let row, attempts=0;
    for(;attempts<2&&!row;attempts++){
      await b.click([x+width+15,y+height+12]);
      await s.settled();
      if(attempts===1&&tool==='Rectangle')await b.key('r','KeyR');
      else await push(tool);
      await s.settled();
      await b.drag([x,y],[x+width,y+height]);
      row=await until(getDrawn,'new real '+tool,2000).catch(()=>null);
      if(!row)assert.equal((await s.read()).rows.length,before.rows.length,'never repeat an observed drawing');
    }
    if(!row){
      const ui=await s.read();
      receipt.drawFailure={tool,point:[x,y],before:outline(before),after:outline(ui),fields:ui.fields};
      await save(prefix+'draw-unexpected',await b.shot());
      throw Error('The real '+tool+' draw did not create a selected row');
    }
    await push('Move');
    const events=await b.js(`r147.input.slice(${idx}).filter(e=>e.at &&
      ((e.type==='pointerdown'&&e.at[0]===${x}&&e.at[1]===${y})||
      (e.type==='pointerup'&&e.at[0]===${x+width}&&e.at[1]===${y+height})))`);
    return {tool,drag:[[x,y],[x+width,y+height]],label:row.label,attempts,events};
  };
  const copy=async point=>{
    const before=selection(await s.read()), pos=(await io()).length;
    await b.click(point,{button:'right'});
    await s.item('Copy');
    await s.settled();
    const item=await s.item('Copy');
    const during=selection(await s.read());
    await b.click(center(item.box));
    const nodes=await until(async()=>{
      if(!(await io()).slice(pos).some(e=>e.method==='write'&&e.types.some(t=>t.includes('text/html'))))return false;
      return s.copyWire();
    },'real Copy wrote the Pen node carrier');
    await close();
    return {point,before,during,nodes,clipboard:(await io()).slice(pos)};
  };
  const pick=async name=>{
    const row=await until(async()=>(await s.read()).rows.find(e=>e.label===name),name);
    await b.click(center(row.box));
    await until(async()=>(await s.read()).rows.some(e=>e.label===name&&e.selected),name+' selected');
  };
  const canvasCopy=async box=>{
    const p=center(box);
    await b.click(p);
    await s.settled(120);
    return copy(p);
  };
  const multiCopy=async reversed=>{
    await push('Move');
    await s.settled();
    const [first,last]=reversed?[design.second,design.source]:[design.source,design.second];
    await b.click(center(first));
    await b.click(center(last),{modifiers:8});
    await s.settled();
    const selected=selection(await s.read());
    if(selected.length!==2)return {unsupported:'trusted Shift-click did not select both shapes',selected};
    return copy(center(first));
  };
  const clear=async p=>{
    await b.click(p);
    await until(async()=>!selection(await s.read()).length,'deselected before blank menu');
  };

  const paste=async(tag,point,seed,source,container=null,keyboard=false)=>{
    if(container)await pick(design.containerLabel);
    else await clear(point);
    await s.settled();
    const before=await s.read(), sourceInk=await ink(source);
    assert.equal(before.zoom,'100%');
    assert.deepEqual(sourceInk.slice(2),bounds(source).slice(2),'1:1 camera confirmed by unselected ink');
    const origin=difference(sourceInk.slice(0,2),bounds(source).slice(0,2));
    const r={seed,before:{outline:outline(before),focus:focus(before),sourceInk,origin,zoom:before.zoom,
      selectedContainer:container?.id??null}};
    const pos=(await io()).length;
    r.menu=await openBlank(point);
    r.idle=await rowState(await s.read());
    if(keyboard){
      await b.key('ArrowDown');
      await s.settled(140);
      r.activation={path:'ArrowDown then Enter',focused:focus(await s.read())};
      assert.equal(r.activation.focused.label,'Paste here');
      await b.key('Enter');
    }else{
      await b.move(center(r.idle.box));
      await s.settled();
      r.hover=await rowState(await s.read());
      if(tag==='selected-container')await crop('clamped-or-container-hover',r.menu.box);
      r.activation={path:'pointer',point:center(r.hover.box)};
      await b.click(r.activation.point);
    }
    const first=await until(async()=>{
      const ui=await s.read();
      return ui.rows.length===before.rows.length+seed.nodes.length&&ui;
    },'Paste here adds the expected number of visible rows').catch(()=>s.read());
    r.firstVisible={menus:first.menus.length,focus:focus(first),selection:selection(first)};
    await s.settled(420);
    const after=await s.read();
    r.after={outline:outline(after),focus:focus(after),menus:after.menus.length,zoom:after.zoom,
      sourceInk:await ink(source),clipboard:(await io()).slice(pos),toasts:after.toasts};
    if(after.rows.length!==before.rows.length+seed.nodes.length||!selection(after).length){
      r.unsupported='expected new selected rows not observed';
      await save(prefix+tag+'-outcome',await b.shot());
      if(after.menus.length){await b.key('Escape');await close();}
      return r;
    }
    await save(prefix+tag+'-outcome',await b.shot());
    if(tag==='multi')await crop('multi-artwork',[482,178,519,434]);
    if(tag==='selected-container'&&w===760)await crop('offset-artwork',[449,187,297,463]);
    const selectedRows=after.rows.filter(row=>row.selected);
    r.selectedCopy=await copy(center(selectedRows[0].box));
    const pasted=r.selectedCopy.nodes;
    assert(pasted.every(n=>!seed.nodes.some(source=>n.id===source.id)),'clipboard supplies fresh selected IDs');
    const actualBefore=seed.nodes.map(n=>bounds(n).slice(0,2));
    const actualAfter=pasted.map(n=>bounds(n).slice(0,2));
    const firstSelected=selectedRows[0];
    const parent=firstSelected.level===1?null:container;
    const parentOrigin=parent ? bounds(parent).slice(0,2) : [0,0];
    const topLeft=min(actualAfter).map((v,i)=>v+parentOrigin[i]);
    r.placement={selectedIds:pasted.map(n=>n.id),parent:parent?.id??null,levels:selectedRows.map(x=>x.level),
      cursorDoc:difference(point,origin),unionTopLeft:topLeft,
      docsBefore:actualBefore,docsAfter:actualAfter,worldOffset:difference(topLeft,min(actualBefore))};
    if(selectedRows.length>1) {
      r.stacking=[];
      for(const row of selectedRows) {
        await b.click(center(row.box));
        await s.settled(120);
        const single=await copy(center(row.box));
        assert.equal(single.nodes.length,1,'identify one pasted row at a time');
        r.stacking.push(single.nodes[0].id);
      }
    }
    // Re-read the originals from their canvas positions while the pasted
    // nodes still exist. This changes only selection and the scratch clipboard.
    r.originalsWhilePasted=[];
    for(const n of seed.nodes) {
      const originalBox=bounds(n);
      const old=[originalBox[0]+origin[0],originalBox[1]+origin[1],...originalBox.slice(2)];
      const readback=await canvasCopy(old);
      r.originalsWhilePasted.push(readback.nodes[0]);
    }
    for(const [i,row] of selectedRows.entries())
      await b.click(center(row.box),{modifiers:i===0?0:8});
    await s.settled();
    const selectionBeforeUndo=selection(await s.read());
    await b.key('z','KeyZ',s.modifier);
    const undone=await until(async()=>{
      const ui=await s.read();
      return ui.rows.length===before.rows.length&&ui;
    },'one normal Undo restores the original row count');
    r.undo={selectionBeforeUndo,outline:outline(undone),focus:focus(undone),zoom:undone.zoom};
    assert.deepEqual(shapeOnly(r.undo.outline),shapeOnly(r.before.outline));
    return r;
  };

  receipt.browser=s.browser;
  receipt.offlineBeforeActions=true;
  try {
    await push('Sidebar');
    await s.settled();
    await push('Layers');
    await s.settled();
    receipt.empty=await empty();
    receipt.drawn=[];
    for(const [tool,box] of [['Rectangle',design.source],['Rectangle',design.second],['Frame',design.container]])
      receipt.drawn.push(await draw(tool,box));
    design.containerLabel=receipt.drawn[2].label;
    const frameCopy=await copy(center(design.container));
    assert.equal(frameCopy.nodes[0]?.type,'frame');
    receipt.frame=frameCopy.nodes[0];

    const aSeed=await canvasCopy(design.source);
    assert.equal(aSeed.nodes.length,1);
    const source=aSeed.nodes[0];
    receipt.cases={};
    receipt.cases.single=await paste('single',design.a,aSeed,source);
    const bSeed=await canvasCopy(design.source);
    receipt.cases.selectedContainer=await paste('selected-container',design.b,bSeed,source,receipt.frame);
    for(const tag of ['multi','multiReverse']){
      if(!design[tag])continue;
      const seed=await multiCopy(tag==='multiReverse');
      receipt.cases[tag]=!seed.nodes||seed.nodes.length!==2 ?
        {unsupported:'actual Copy did not produce a two-node carrier',seed} :
        await paste(tag,design[tag],seed,source);
    }
    if(design.keyboard){
      const seed=await canvasCopy(design.source);
      receipt.cases.keyboard=await paste('keyboard',design.keyboard,seed,source,null,true);
    }
    receipt.notSynced=(await s.read()).notSynced;
  } finally {
    receipt.network=s.network();
    receipt.trusted=await b.js(`r147.input.filter(e=>e.type==='contextmenu'||e.type==='keydown'
      ||e.type==='click'&&(e.label||e.modifiers))`);
  }
}

function compact(value,indent='') {
  const encoded=JSON.stringify(value);
  if(value===null||typeof value!=='object'||encoded.length<=205)return encoded;
  const array=Array.isArray(value), next=indent+'  ';
  return (array?'[':'{')+'\n'+Object.entries(value).map(([k,v])=>
    next+(array?'':JSON.stringify(k)+': ')+compact(v,next)).join(',\n')+'\n'+indent+(array?']':'}');
}

for(const design of designs){
  const receipt={view:design.view};
  try {
    await withChrome(b=>probe(b,design,receipt));
  } catch(error) {
    receipt.failure=error.message;
    console.error(design.view[0],error);
    process.exitCode=1;
  } finally {
    await writeFile(join(out,'pen-'+design.view[0]+'.json'),compact(receipt)+'\n');
  }
}
