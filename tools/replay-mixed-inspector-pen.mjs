#!/usr/bin/env node
// Public Pen reference. Only normal input on newly created anonymous drafts.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from './replay-layer-tree-browser.mjs';

const [,,out]=process.argv;
assert.ok(out,'Usage: node tools/replay-mixed-inspector-pen.mjs OUTPUT');
await mkdir(out,{recursive:true});
const sizes=[[1298,1029],[820,700]].filter(([width])=>!process.env.OPENPENCIL_R34_WIDTH||width===Number(process.env.OPENPENCIL_R34_WIDTH));
for(const [width,height] of sizes) await withChrome(async ({cdp,js,size,click,key,drag,shot,stable})=>{
  const records=[];
  const save=async stage=>writeFile(join(out,width+'-'+stage+'.png'),Buffer.from(await shot(),'base64'));
  const write=()=>writeFile(join(out,width+'-pen.ndjson'),records.map(r=>JSON.stringify(r)).join('\n')+'\n');
  const at=({box:[x,y,w,h]})=>[x+w*.64,y+h/2];
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try{return await js('document.readyState==="complete" && !!document.querySelector("canvas") && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")');}
    catch{return false;}
  },'fresh anonymous scratch',25000);
  const loc=await js('location.href');
  assert.match(loc,/^https:\/\/app\.pen\.dev\/\?d=/);
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  const guard=async()=>assert.equal(await js('!navigator.onLine && location.href==='+JSON.stringify(loc)),true);
  await until(()=>js('!navigator.onLine'),'R17 offline reference state');
  const findButton=label=>js(`[...document.querySelectorAll('button')].filter(e=>
    [e.textContent.trim(),e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)})&&
    e.getBoundingClientRect().left>=0&&e.getBoundingClientRect().width>0).map(e=>{
      const r=e.getBoundingClientRect();return {box:[r.x,r.y,r.width,r.height]};
    })[0]`);
  const press=async label=>{
    await guard();await click(at(await until(()=>findButton(label),label)));await stable();
  };
  const rows=()=>js(`[...document.querySelectorAll('[role=treeitem]')].map(e=>{
    const r=e.getBoundingClientRect();return {label:e.getAttribute('aria-label'),selected:e.getAttribute('aria-selected')==='true',
      level:Number(e.getAttribute('aria-level')),box:[r.x,r.y,r.width,r.height]};
  })`);
  const rowClick=async (name,modifiers=0)=>{
    await guard();const row=await until(async()=>(await rows()).find(r=>r.label===name),name+' layer');
    await click([row.box[0]+135,row.box[1]+row.box[3]/2],{modifiers});await stable();
  };
  if(!await findButton('Layers'))await press('Sidebar');
  await until(async()=> (await findButton('Frame'))?.box[0]>=390,'docked tools');
  await press('Layers');
  await until(()=>js("!!document.querySelector('[role=tree]')"),'empty Layers tree');
  assert.deepEqual(await rows(),[],'Never modify an already populated Pen file');
  await press('Frame');await drag([462,211],[1008,557]);
  await press('Rectangle');await drag([749,341],[875,446]);
  await press('Text');await click([530,308]);
  await cdp('Input.insertText',{text:'Studio notes'});await key('Escape');
  await until(async()=> (await rows()).length===3,'one frame with two authored children');
  if(width!==1298)await size(width,height);
  await stable();

  await js(`(()=>{
    const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const view=e=>getComputedStyle(e).visibility==='visible';
    const read=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||e.placeholder||null,
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,90),value:e.matches('input')?e.value:null,
      disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',readOnly:e.readOnly===true,
      expanded:e.getAttribute('aria-expanded'),pressed:e.getAttribute('aria-pressed'),box:box(e)});
    const local=e=>{const [x,y,w,h]=box(e);return x>=innerWidth-231&&x<innerWidth-8&&w>0&&h>0&&view(e);};
    const headings=[...['Alignment','Position','Context','Layout','Dimensions','Appearance','Fill','Stroke','Typography',
      'Line height','Letter spacing','Effects','Code','Export']];
    const inspect=()=>({
      controls:[...document.querySelectorAll('input,button,[role=combobox]')].filter(local).map(read),
      headings:[...document.querySelectorAll('div,span,label,h1,h2,h3,h4')].filter(e=>
        e.childElementCount===0&&local(e)&&headings.includes(e.textContent.trim())).map(read),
      scroll:[...document.querySelectorAll('aside,section,div')].filter(e=>local(e)&&
        /auto|scroll/.test(getComputedStyle(e).overflowY)&&box(e)[2]>=200).map(e=>({
          box:box(e),top:e.scrollTop,height:e.clientHeight,content:e.scrollHeight
        })),
      focus:read(document.activeElement===document.body?null:document.activeElement),
    });
    window.r34Read=inspect;
    window.r34Input=[];
    for(const t of ['keydown','pointerdown','input','focusin','focusout','scroll'])document.addEventListener(t,e=>{
      if(e.isTrusted)window.r34Input.push({type:t,key:e.key??null,data:e.data??null,shift:e.shiftKey??null,
        focus:read(document.activeElement===document.body?null:document.activeElement),t:+performance.now().toFixed(1)});
    },true);
  })()`);
  const inspect=()=>js('window.r34Read()');
  const emit=async (stage,info={})=>{
    records.push({stage,width,height,...info});
    await write();
  };
  const capture=async(stage,screenshot=false)=>{
    await guard();await stable();
    if(screenshot)await save(stage);
    const state={tree:await rows(),panel:await inspect()};
    await emit(stage,state);
    return state;
  };
  const selected=async names=>until(async()=>JSON.stringify((await rows()).filter(r=>r.selected).map(r=>r.label).sort())===JSON.stringify(names.slice().sort()),'visible selection '+names.join(', '));
  const mix=async()=>{await rowClick('Studio notes');await rowClick('Rectangle',8);await selected(['Studio notes','Rectangle']);};
  const heading=(pane,label)=>pane.headings.find(e=>e.text===label);
  const font=pane=>{
    const title=heading(pane,'Typography');
    return title&&pane.controls.find(e=>e.tag==='INPUT'&&e.box[0]>width-130&&Math.abs(e.box[1]-title.box[1]-55)<4);
  };
  const leading=pane=>{
    const title=heading(pane,'Line height');
    return title&&pane.controls.find(e=>e.tag==='INPUT'&&e.box[0]<width-130&&Math.abs(e.box[1]-title.box[1]-16)<3);
  };
  const strokeFields=pane=>{
    const a=heading(pane,'Stroke'),b=heading(pane,'Typography')??heading(pane,'Effects');
    return a&&pane.controls.filter(e=>e.box[1]>=a.box[1]-5&&(!b||e.box[1]<b.box[1]-6));
  };
  const rectFields=pane=>pane.controls.filter(e=>e.tag==='INPUT').map(e=>({value:e.value,disabled:e.disabled,readOnly:e.readOnly}));
  const wheel=async deltaY=>{
    await guard();await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-108,y:Math.min(height-66,700),deltaX:0,deltaY});await stable();
  };
  const show=async get=>{
    let p=await inspect(), e=get(p);
    if(!e)return null;
    for(let step=0;step<3;step++){
      if(e.box[1]>=105&&e.box[1]+e.box[3]<height-14)return e;
      await wheel(e.box[1]-(height*.53));
      p=await inspect();e=get(p);
      if(!e)break;
    }
    return e;
  };
  const replace=async text=>{
    await key('a','KeyA',4);
    await cdp('Input.insertText',{text});
  };
  const inspectorDisclosure=async()=>{
    const toggle=(await inspect()).controls.find(e=>e.tag==='BUTTON'&&e.box[0]>width-54&&e.box[1]>=55&&e.box[1]<88&&e.box[2]===24);
    assert.ok(toggle,'real Inspector disclosure');await click(at(toggle));await stable();
  };
  await emit('environment',{env:await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,offline:!navigator.onLine})')});
  await rowClick('Rectangle');
  const rectangle=rectFields((await capture('rectangle-initial')).panel);
  await mix();
  const initial=await capture('mixed-top',true);
  assert.ok(heading(initial.panel,'Typography')&&heading(initial.panel,'Stroke'));
  assert.equal(font(initial.panel)?.value,'16');
  assert.equal(leading(initial.panel)?.value,'Auto');
  await wheel(520);
  await capture('mixed-scroll',true);
  await wheel(-900);
  await inspectorDisclosure();
  const collapsed=await capture('mixed-collapsed',true);
  assert.equal(collapsed.tree.filter(r=>r.selected).length,2);
  await inspectorDisclosure();
  await capture('mixed-reopened',true);
  const title=await show(p=>heading(p,'Typography'));
  if(title){
    await click(at(title));await stable();
    const same=await capture('typography-title-click');
    assert.ok(font(same.panel)&&leading(same.panel),'Typography heading is not a disclosure');
  }
  const input=await show(font);
  assert.ok(input&&!input.disabled&&!input.readOnly,'visible editable mixed font input');
  await click(at(input));await stable();
  const startFocus=(await inspect()).focus;
  assert.equal(startFocus?.tag,'INPUT');
  await replace('24');await key('Tab');await stable();
  const tab=await capture('mixed-font-tab',true);
  assert.equal(font(tab.panel)?.value,'24');
  assert.equal(tab.panel.focus?.tag,'INPUT');
  assert.deepEqual(tab.panel.focus?.box,leading(tab.panel)?.box);
  await replace('150%');await key('Escape');await stable();
  const esc=await capture('mixed-line-escape');
  await selected(['Studio notes','Rectangle']);
  assert.equal(leading(esc.panel)?.value,'Auto');
  assert.equal(esc.panel.focus,null);

  await rowClick('Studio notes');
  const text=await capture('text-after-edit',true);
  assert.equal(font(text.panel)?.value,'24','the actual Text layer was edited');
  await rowClick('Rectangle');
  const rect=await capture('rectangle-after-edit',true);
  assert.equal(font(rect.panel),undefined,'Rectangle does not acquire a Typography group');
  assert.deepEqual(rectFields(rect.panel),rectangle,'All visible rectangle input values remain unchanged');
  await mix();
  await emit('observed-edit',{firstFocus:startFocus,tabFocus:tab.panel.focus,escapeFocus:esc.panel.focus,
    lineAfterEscape:leading(esc.panel)?.value??null,textFontAfter:font(text.panel).value,rectangleUnchanged:true});
  const leadInput=await show(leading);
  assert.ok(leadInput&&!leadInput.disabled&&!leadInput.readOnly);
  await click(at(leadInput));await replace('150%');await key('Enter');await stable();
  await selected(['Studio notes','Rectangle']);
  await capture('mixed-line-enter',true);
  await rowClick('Studio notes');
  assert.equal(leading((await capture('text-after-line-edit')).panel)?.value,'150%');
  await rowClick('Rectangle');
  assert.deepEqual(rectFields((await capture('rectangle-after-line-edit')).panel),rectangle);
  await key('z','KeyZ',4);await stable();
  await rowClick('Studio notes');
  assert.equal(leading((await capture('text-after-line-undo')).panel)?.value,'Auto');
  assert.equal(font(await inspect())?.value,'24','undo only rolled back Line height');
  await key('z','KeyZ',4);await stable();
  await rowClick('Studio notes');
  assert.equal(font((await capture('text-after-font-undo')).panel)?.value,'16');
  // Stroke remains independently observable. Introduce one real rectangle stroke
  // after completing the typography edit, then inspect what mixing hides/shows.
  await rowClick('Rectangle');
  const stroke=await show(p=>heading(p,'Stroke'));
  let added=false;
  if(stroke){
    const pane=await inspect();
    const add=strokeFields(pane)?.find(e=>e.tag==='BUTTON'&&e.box[0]>width-55&&Math.abs(e.box[1]-stroke.box[1])<9);
    if(add){
      await click(at(add));await stable();
      await capture('rectangle-stroke-added',true);
      await mix();await show(p=>heading(p,'Stroke'));
      const withStroke=await capture('mixed-with-rectangle-stroke',true);
      assert.ok(strokeFields(withStroke.panel).some(e=>e.tag==='INPUT'&&!e.disabled));
      await click(at(heading(withStroke.panel,'Stroke')));
      const same=await capture('stroke-title-click');
      assert.deepEqual(strokeFields(same.panel).map(e=>e.value),strokeFields(withStroke.panel).map(e=>e.value));
      added=true;
    }
  }
  if(width===1298){
    if(added){
      await key('z','KeyZ',4);await stable();
      const strokeUndo=await capture('stroke-undo');
      assert.ok(!strokeFields(strokeUndo.panel).some(e=>e.tag==='INPUT'));
    }
    // Distinct text sizes in one contiguous sibling range prove this is a
    // text-subset batch, rather than a hidden redirection to the first text.
    await press('Text');await click([650,381]);
    await cdp('Input.insertText',{text:'Review copy'});await key('Escape');await stable();
    const third=await until(async()=> (await rows()).find(r=>r.label==='Review copy'),'second text sibling');
    assert.equal(third.level,2);
    await rowClick('Review copy');
    await click(at(await show(font)));await replace('20');await key('Enter');await stable();
    await click(at(await show(leading)));await replace('125%');await key('Enter');await stable();
    assert.equal(leading(await inspect())?.value,'125%');
    await rowClick('Review copy');await rowClick('Rectangle',8);
    await selected(['Review copy','Studio notes','Rectangle']);
    const group=await capture('three-mixed-font-values',true);
    assert.ok(font(group.panel)&&!font(group.panel).disabled&&!font(group.panel).readOnly);
    assert.equal(font(group.panel).value,'Mixed');
    await click(at(await show(font)));await replace('22');await key('Enter');await stable();
    await selected(['Review copy','Studio notes','Rectangle']);
    await capture('three-font-enter',true);
    for(const name of ['Review copy','Studio notes']){
      await rowClick(name);
      const read=await capture('three-verify-'+name.toLowerCase().replace(' ','-'));
      assert.equal(font(read.panel)?.value,'22');
    }
    await key('z','KeyZ',4);await stable();
    for(const [name,expected] of [['Review copy','20'],['Studio notes','16']]){
      await rowClick(name);
      const read=await capture('three-undo-'+name.toLowerCase().replace(' ','-'));
      assert.equal(font(read.panel)?.value,expected);
    }
  }
  await emit('trusted-events',{events:await js('window.r34Input')});
  console.log(width,'mixed text size',font(initial.panel)?.value,'→',font(text.panel)?.value,
    'Tab to',tab.panel.focus?.value,'Escape left',leading(esc.panel)?.value,
    'rectangle fields unchanged');
});
