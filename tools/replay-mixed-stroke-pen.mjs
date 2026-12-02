#!/usr/bin/env node
// R38 public reference. Drive only a new anonymous blank through ordinary UI.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {probeMixedStrokePaint} from './replay-stroke-paint-reference.mjs';
import {probeMixedStrokeEdges} from './replay-stroke-edges-reference.mjs';

const [,,out,mode='width']=process.argv;
assert.ok(out&&['width','paint','edges'].includes(mode),
  'Usage: node tools/replay-mixed-stroke-pen.mjs OUTPUT [width|paint|edges]');
await mkdir(out,{recursive:true});
const sizes=[[1298,1029],[820,700]].filter(([w])=>!process.env.OPENPENCIL_R38_WIDTH||w===+process.env.OPENPENCIL_R38_WIDTH);
assert.ok(sizes.length,'OPENPENCIL_R38_WIDTH must be 1298 or 820');
const T='Studio notes', A='Outline A', B='Outline B', P='Plain', U='Untouched';

for(const [width,height] of sizes)await withChrome(async ({cdp,js,size,move,click,key,drag,shot,stable})=>{
  const records=[];
  const emit=async (stage,info)=>{
    records.push({stage,width,height,...info});
    await writeFile(join(out,width+'-pen.ndjson'),records.map(r=>JSON.stringify(r)).join('\n')+'\n');
  };
  const at=({box:[x,y,w,h]})=>[x+w*.64,y+h/2];
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try{return await js('document.readyState==="complete" && !!document.querySelector("canvas") && [...document.querySelectorAll("button")].some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")');}
    catch{return false;}
  },'fresh guest draft',25000);
  const loc=await js('location.href');
  assert.match(loc,/^https:\/\/app\.pen\.dev\/\?d=/);
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  await until(()=>js('!navigator.onLine'),'offline before first authored change');
  const guard=()=>js('!navigator.onLine && location.href==='+JSON.stringify(loc)).then(v=>assert.equal(v,true));

  await js(`(()=>{
    const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const read=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||e.placeholder||null,
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,64),value:e.matches('input,textarea')?e.value:null,
      disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',readOnly:e.readOnly===true,
      expanded:e.getAttribute('aria-expanded'),pressed:e.getAttribute('aria-pressed'),box:box(e)});
    const drawn=e=>getComputedStyle(e).visibility==='visible' && box(e)[2]>0 && box(e)[3]>0;
    const pane=e=>{const [x]=box(e);return drawn(e)&&x>=innerWidth-231&&x<innerWidth-8;};
    const names=['Alignment','Position','Layout','Dimensions','Appearance','Fill','Stroke','Typography','Line height',
      'Width','Effects','Code','Export'];
    const focus=()=>read(document.activeElement===document.body?null:document.activeElement);
    window.r38Read={
      rows:()=>[...document.querySelectorAll('[role=treeitem]')].filter(drawn).map(e=>({
        name:e.getAttribute('aria-label'),level:Number(e.getAttribute('aria-level')),
        selected:e.getAttribute('aria-selected')==='true',box:box(e),buttons:[...e.querySelectorAll('button')].filter(drawn).map(read)})),
      pane:()=>({controls:[...document.querySelectorAll('input,button,[role=combobox]')].filter(pane).map(read),
        headings:[...document.querySelectorAll('div,span,label,h1,h2,h3')].filter(e=>e.childElementCount===0&&pane(e)&&names.includes(e.textContent.trim())).map(read),
        scroll:[...document.querySelectorAll('aside,section,div')].filter(e=>pane(e)&&/auto|scroll/.test(getComputedStyle(e).overflowY)&&box(e)[2]>=200)
          .map(e=>({box:box(e),top:e.scrollTop,content:e.scrollHeight,client:e.clientHeight})),focus:focus()}),
      buttons:()=>[...document.querySelectorAll('button,[role=menuitem]')].filter(drawn).map(read),focus
    };
    window.r38Events=[];
    for(const t of ['keydown','pointerdown','input','focusin','focusout','scroll'])document.addEventListener(t,e=>{
      if(e.isTrusted)window.r38Events.push({type:t,key:e.key??null,data:e.data??null,shift:e.shiftKey??null,
        focus:focus(),t:+performance.now().toFixed(1)});
    },true);
  })()`);
  const rows=()=>js('window.r38Read.rows()');
  const pane=()=>js('window.r38Read.pane()');
  const buttons=()=>js('window.r38Read.buttons()');
  const findButton=name=>js(`[...document.querySelectorAll('button')].filter(e=>
    [e.textContent.trim(),e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(name)})&&
    e.getBoundingClientRect().left>=0&&e.getBoundingClientRect().width>0).map(e=>{
      const r=e.getBoundingClientRect();return {box:[r.x,r.y,r.width,r.height]};
    })[0]`);
  const press=async name=>{await guard();await click(at(await until(()=>findButton(name),name)));await stable();};
  const focus=()=>js('window.r38Read.focus()');
  const rowPoint=row=>[row.box[0]+135,row.box[1]+row.box[3]/2];
  const rowClick=async(name,options={})=>{
    await guard();const row=await until(async()=>(await rows()).find(e=>e.name===name),name);
    await click(rowPoint(row),options);await stable();
  };
  const input=async value=>{await key('a','KeyA',4);await cdp('Input.insertText',{text:value});};
  const capture=async(stage,png=false)=>{
    await guard();await stable();
    const state={tree:await rows(),panel:await pane()};
    if(png)await writeFile(join(out,width+'-'+stage+'.png'),Buffer.from(await shot(),'base64'));
    await emit(stage,state);
    return state;
  };
  const selected=async names=>{
    const expected=[...names].sort();
    const actual=(await rows()).filter(r=>r.selected).map(r=>r.name).sort();
    assert.deepEqual(actual,expected);
  };
  const range=async names=>{
    await rowClick(names[0]);
    if(names.length>1)await rowClick(names.at(-1),{modifiers:8});
    await selected(names);
  };
  if(!await findButton('Layers'))await press('Sidebar');
  await until(async()=> (await findButton('Frame'))?.box[0]>=390,'docked tools').catch(async error=>{
    await capture('tools-miss',true);
    throw Error(error.message+' '+JSON.stringify({frame:await findButton('Frame'),sidebar:await findButton('Sidebar'),
      layers:await findButton('Layers')}));
  });
  await press('Layers');
  await until(()=>js("!!document.querySelector('[role=tree]')"),'visible Layers tree');
  assert.deepEqual(await rows(),[],'never edit a populated document');
  await press('Frame');await drag([462,211],[1008,557]);
  const rectangle=async(label,from,to)=>{
    const before=new Set((await rows()).map(e=>e.name));
    await press('Rectangle');await drag(from,to);
    const child=async()=> (await rows()).find(e=>!before.has(e.name)&&e.level===2);
    const fresh=await until(child,'fresh rectangle',1800).catch(async error=>{
      const current=await rows();
      if(mode==='edges'&&current.length===before.size&&current.every(row=>before.has(row.name))){
        // The first drag can only clear the frame selection while the tool
        // changes. Repeat the human gesture only if it authored no layer.
        await guard();await drag(from,to);
        const retry=await until(child,'rectangle retry',1800).catch(()=>null);
        if(retry)return retry;
      }
        await capture('scratch-layout-miss',true);
        throw Error(error.message+' '+JSON.stringify({label,from,to,rows:await rows()}));
    });
    await rowClick(fresh.name,{clicks:2});
    const rename=await until(async()=>{const e=await focus();return e?.tag==='INPUT'&&e.box[0]<390&&e;},'ordinary Layers rename');
    assert.equal(rename.value,fresh.name);
    await input(label);await key('Enter');await stable();
    await until(async()=> (await rows()).some(e=>e.name===label),'visible renamed layer '+label);
  };
  await rectangle(U,[889,461],[974,510]);
  await rectangle(P,[823,258],[932,297]);
  await rectangle(B,[630,438],[727,507]);
  await rectangle(A,[749,341],[875,446]);
  await press('Text');await click([530,308]);
  await cdp('Input.insertText',{text:T});await key('Escape');await stable();
  assert.deepEqual((await rows()).filter(r=>r.level===2).map(e=>e.name),[T,A,B,P,U]);
  if(width!==1298)await size(width,height);
  await stable();
  const env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,offline:!navigator.onLine})');
  assert.deepEqual(env,{width,height,dpr:2,dark:true,offline:true});
  await emit('environment',{env});

  const heading=(snapshot,name)=>snapshot.headings.find(e=>e.text===name);
  const strokeFields=snapshot=>{
    const a=heading(snapshot,'Stroke'),b=heading(snapshot,'Typography')??heading(snapshot,'Effects');
    return a?snapshot.controls.filter(e=>e.box[1]>=a.box[1]-6&&(!b||e.box[1]<b.box[1]-6)):[];
  };
  const widthField=snapshot=>{
    const fields=strokeFields(snapshot), label=fields.find(e=>e.tag==='BUTTON'&&e.text==='W');
    return label&&fields.find(e=>e.tag==='INPUT'&&e.box[0]===label.box[0]&&e.box[1]===label.box[1]);
  };
  const addButton=snapshot=>{
    const hdr=heading(snapshot,'Stroke');
    return hdr&&strokeFields(snapshot).find(e=>e.tag==='BUTTON'&&e.box[0]>width-55&&Math.abs(e.box[1]-hdr.box[1])<7);
  };
  const wheel=async deltaY=>{
    await guard();await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-108,y:Math.min(height-66,700),deltaX:0,deltaY});await stable();
  };
  const show=async query=>{
    let e=query(await pane());
    for(let step=0;step<4&&e;step++){
      if(e.box[1]>=105&&e.box[1]+e.box[3]<height-14)return e;
      await wheel(e.box[1]-height*.58);e=query(await pane());
    }
    return e;
  };
  const readStroke=snapshot=>{
    const field=widthField(snapshot), fields=strokeFields(snapshot);
    return {visible:!!heading(snapshot,'Stroke'),width:field?.value??null,
      disabled:field?field.disabled||field.readOnly:null,add:!!addButton(snapshot),
      color:fields.find(e=>e.tag==='INPUT'&&e.box[2]===90)?.value??null};
  };
  const inspectNodes=async(stage,names=[T,A,B,P,U])=>{
    const values={};
    for(const name of names){await rowClick(name);values[name]=readStroke(await pane());}
    await emit(stage,{values});
    return values;
  };
  const editWidth=async(value,exit)=>{
    const e=await show(widthField);
    assert.ok(e&&!e.disabled&&!e.readOnly,'editable, visible width field');
    await click(at(e));await stable();
    assert.deepEqual((await focus())?.box,e.box,'pointer lands on the width input');
    await input(value);const beforeKey=await focus();
    await key(exit);await stable();
    return {start:e.value,beforeKey,afterKey:await focus()};
  };
  const undo=async()=>{await key('z','KeyZ',4);await stable();};
  const add=async name=>{
    await rowClick(name);
    const e=await show(addButton);assert.ok(e,'real Stroke add for '+name);
    await click(at(e));await stable();
    assert.equal(readStroke(await pane()).width,'1');
  };

  if(mode==='paint'){
    await probeMixedStrokePaint({width,height,names:[T,A,B,P,U],pane,heading,strokeFields,widthField,
      range,rowClick,add,editWidth,emit,capture,focus,show,input,click,key,stable,wheel,undo});
    await emit('trusted-events',{events:await js('window.r38Events')});
    return;
  }
  if(mode==='edges'){
    await probeMixedStrokeEdges({height,names:[T,A,B,P,U],pane,strokeFields,widthField,
      range,rowClick,add,editWidth,emit,capture,focus,show,click,key,stable,wheel,undo,js,guard});
    await emit('trusted-events',{events:await js('window.r38Events')});
    return;
  }

  await range([T,A]);
  const empty=await capture('no-stroke',true);
  assert.ok(heading(empty.panel,'Stroke')&&!widthField(empty.panel));
  const mixedAdd=await show(addButton);
  if(mixedAdd&&!mixedAdd.disabled){
    await click(at(mixedAdd));await stable();
    await capture('mixed-plus',true);
    const added=await inspectNodes('mixed-plus-individual');
    assert.equal(added[T].width,null);
    if(added[A].width!==null||added[T].width!==null){
      await undo();
      const restored=await inspectNodes('mixed-plus-undo',[T,A]);
      assert.equal(restored[A].width,null);
    }
  }
  await add(U);await editWidth('4','Enter');
  await add(A);
  const onlyA=await inspectNodes('one-stroked-before');
  await range([T,A]);await wheel(-1500);
  await capture('one-stroked-top',true);
  await wheel(540);await capture('one-stroked-scroll',true);
  await wheel(-1500);
  const escape=await editWidth('9','Escape');
  await emit('width-escape-focus',escape);
  await capture('width-escape',true);
  const escapeRead=await inspectNodes('width-escape-individual',[T,A]);
  if(escapeRead[A].width!==onlyA[A].width){await undo();await inspectNodes('width-escape-reverted',[T,A]);}
  await range([T,A]);
  await emit('width-tab-focus',await editWidth('6','Tab'));
  await capture('one-width-tab',true);
  const editedA=await inspectNodes('one-width-individual');
  assert.equal(editedA[A].width,'6');
  assert.equal(editedA[T].width,null);assert.deepEqual(editedA[U],onlyA[U]);
  await undo();
  assert.deepEqual(await inspectNodes('one-width-undo'),onlyA);

  await add(B);await editWidth('3','Enter');
  const original=await inspectNodes('two-authored-initial');
  await range([T,A,B]);await wheel(-1500);
  await capture('two-stroked-top',true);
  const both=readStroke(await pane());
  if(both.width!==null&&!both.disabled){
    await emit('two-width-enter-focus',await editWidth('7','Enter'));
    await capture('two-width-enter',true);
    const after=await inspectNodes('two-width-individual');
    assert.equal(after[A].width,'7');assert.equal(after[B].width,'7');
    for(const n of [T,P,U])assert.deepEqual(after[n],original[n]);
    if(JSON.stringify(after)!==JSON.stringify(original)){
      await undo();assert.deepEqual(await inspectNodes('two-width-undo'),original);
    }
  }
  await range([T,A,B,P]);await wheel(-1500);
  await capture('partial-top',true);
  const partial=readStroke(await pane());
  if(partial.width!==null&&!partial.disabled){
    await emit('partial-width-enter-focus',await editWidth('8','Enter'));
    await capture('partial-width-enter',true);
    const after=await inspectNodes('partial-width-individual');
    assert.equal(after[A].width,'8');assert.equal(after[B].width,'8');
    for(const n of [T,P,U])assert.deepEqual(after[n],original[n]);
    if(JSON.stringify(after)!==JSON.stringify(original)){
      await undo();assert.deepEqual(await inspectNodes('partial-width-undo'),original);
    }
  }

  await range([T,A]);
  await emit('zero-width-focus',await editWidth('0','Enter'));
  await capture('zero-width-mixed',true);
  const zero=await inspectNodes('zero-width-individual',[T,A]);
  assert.deepEqual(zero[A],{...original[A],width:'0'});
  if(JSON.stringify(zero[A])!==JSON.stringify(original[A])){
    await undo();
    const restored=await inspectNodes('zero-width-undo',[T,A]);
    assert.deepEqual(restored[A],original[A]);
  }

  await rowClick(B);
  const row=(await rows()).find(e=>e.name===B);
  await move(rowPoint(row));await stable();
  await capture('lock-controls');
  const onRow=(await rows()).find(e=>e.name===B).buttons.find(e=>e.label&&/^lock( layer)?$/i.test(e.label));
  let lock=onRow;
  if(!lock){
    await rowClick(B,{button:'right'});
    const options=await buttons();
    await emit('lock-menu',{items:options.filter(e=>e.role==='menuitem')});
    const lockIn=list=>list.find(e=>[e.label,e.text].some(v=>v&&/^(lock(?: layer)?|toggle lock)(?:[⌘⇧⌥].*)?$/i.test(v)));
    lock=lockIn(options);
    const settings=options.find(e=>e.role==='menuitem'&&e.text==='Settings');
    if(!lock&&settings){
      await move(at(settings));
      await until(async()=> (await buttons()).some(e=>e.role==='menuitem'&&e.text==='Settings'&&e.expanded==='true'),
        'actual Layers Settings submenu',1500).catch(()=>false);
      const sub=await buttons();
      await emit('lock-submenu',{items:sub.filter(e=>e.role==='menuitem')});
      lock=lockIn(sub);
    }
  }
  if(lock&&!lock.disabled){
    await click(at(lock));await stable();
    await rowClick(T);await rowClick(B,{modifiers:8});
    const mixedLock=await capture('locked-mixed',true);
    const value=readStroke(mixedLock.panel);
    if(value.width!==null&&!value.disabled){
      await emit('locked-width-focus',await editWidth('5','Enter'));
      const after=await inspectNodes('locked-width-individual');
      await emit('locked-delta',{after,before:original});
      if(JSON.stringify(after)!==JSON.stringify(original)){
        await undo();await inspectNodes('locked-width-undo');
      }
    }
  }else await key('Escape');

  await emit('trusted-events',{events:await js('window.r38Events')});
  console.log(width,'Pen scopes: one width',editedA[A].width,'two',both.width,'partial',partial.width,'lock control',!!lock);
});
