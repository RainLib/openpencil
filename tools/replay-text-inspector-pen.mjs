#!/usr/bin/env node
// Public reference. Always creates a new empty anonymous scratch, then edits
// only that scratch while offline. Reads rendered DOM controls, not app state.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from './replay-layer-tree-browser.mjs';

const [,,out]=process.argv;
assert.ok(out,'Usage: node tools/replay-text-inspector-pen.mjs OUTPUT');
await mkdir(out,{recursive:true});
await withChrome(async b=>{
  const {cdp,js,size,click,key,drag,shot,stable,move}=b;
  const save=async n=>writeFile(join(out,n+'.png'),Buffer.from(await shot(),'base64'));
  await size(1298,1029);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(async()=>{
    try { return await js('document.readyState==="complete" && !!document.querySelector("canvas") && Array.from(document.querySelectorAll("button")).some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")'); }
    catch { return false; }
  },'new anonymous editor',25000);
  const location=await js('location.href');
  assert.ok(/^https:\/\/app\.pen\.dev\/\?d=/.test(location),'Fresh anonymous document route');
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  const guard=async()=>assert.equal(await js('!navigator.onLine && location.href==='+JSON.stringify(location)),true);
  await until(()=>js('!navigator.onLine'),'offline scratch');
  const findButton=label=>js(`(() => {
    const el=[...document.querySelectorAll('button')].find(e=>
      [e.textContent.trim(),e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)})&&
      e.getBoundingClientRect().left>=0 && e.getBoundingClientRect().width>0);
    if(!el)return null;const r=el.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
  })()`);
  const press=async label=>{await guard();await click(await until(()=>findButton(label),label));await stable();};
  const rows=()=>js(`Array.from(document.querySelectorAll('[role=treeitem]'),e=>{
    const r=e.getBoundingClientRect();return {id:e.dataset.layerNodeId,label:e.getAttribute('aria-label'),
      selected:e.getAttribute('aria-selected')==='true',level:Number(e.getAttribute('aria-level')),
      box:[r.x,r.y,r.width,r.height]};
  })`);
  if(!await findButton('Layers')) await press('Sidebar');
  await until(async()=>{const p=await findButton('Frame');return p?.[0]>402;},'tool rail reaches rest');
  await press('Layers');
  await until(()=>js("!!document.querySelector('[role=tree]')"),'empty Layers tree');
  assert.deepEqual(await rows(),[],'Do not edit an existing document');
  await press('Frame');
  await drag([462,211],[1008,557]);
  await press('Rectangle');
  await drag([749,341],[875,446]);
  await press('Text');
  await click([530,308]);
  await cdp('Input.insertText',{text:'Studio notes'});
  await key('Escape');
  if(!(await rows()).length) await press('Layers');
  const tree=await until(async()=>{const l=await rows();return l.length===3&&l;},'three visible UI rows').catch(async error=>{
    await save('pen-setup-failed');throw Error(error.message+' '+JSON.stringify(await rows()));
  });
  const rectRow=tree.find(r=>r.label==='Rectangle');
  const textRow=tree.find(r=>r!==rectRow&&r.level===2);
  assert.ok(rectRow&&textRow&&textRow.label==='Studio notes',JSON.stringify(tree));
  const rowClick=async (row,modifiers=0)=>{await guard();await click([row.box[0]+135,row.box[1]+row.box[3]/2],{modifiers});await stable();};
  await js(`(()=>{
    const rect=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const label=e=>e?.getAttribute('aria-label')||e?.getAttribute('title')||e?.placeholder||null;
    const describe=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),label:label(e),
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,90),
      value:e.matches('input,textarea')?e.value:null,placeholder:e.placeholder??null,
      disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',
      box:rect(e)});
    const inPanel=e=>{const r=e.getBoundingClientRect();return r.x>=1067&&r.y>=52&&r.x<1290&&
      r.width>0&&r.height>0&&getComputedStyle(e).visibility==='visible';};
    window.r17Read=()=>({
      controls:[...document.querySelectorAll('input, textarea, button, [role=combobox], [role=spinbutton], [contenteditable=true]')]
        .filter(inPanel).map(describe),
      labels:[...document.querySelectorAll('div,h1,h2,h3,h4,span,label,[role=heading]')]
        .filter(e=>e.childElementCount===0&&e.textContent.trim()&&inPanel(e)).map(describe),
      scroll:[...document.querySelectorAll('aside,section,div')].filter(e=>inPanel(e)&&
        /auto|scroll/.test(getComputedStyle(e).overflowY)).map(e=>({box:rect(e),top:e.scrollTop,
          height:e.clientHeight,content:e.scrollHeight})),
      focus:describe(document.activeElement===document.body?null:document.activeElement),
    });
    window.r17Events=[];
    for(const t of ['keydown','pointerdown','focusin','focusout','input','scroll'])document.addEventListener(t,e=>{
      if(!e.isTrusted)return;
      window.r17Events.push({type:t,key:e.key??null,meta:e.metaKey??null,shift:e.shiftKey??null,
        focus:describe(document.activeElement===document.body?null:document.activeElement),t:+performance.now().toFixed(1)});
    },true);
  })()`);
  const capture=async name=>{
    await stable();
    await save(name);
    return {tree:await rows(),panel:await js('window.r17Read()')};
  };
  await rowClick(textRow);
  await until(async()=> (await rows()).filter(r=>r.selected).map(r=>r.id).join()===textRow.id,'single text selection');
  const data={env:await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,offline:!navigator.onLine})')};
  data.text=await capture('pen-text');
  const editable=data.text.panel.controls.filter(c=>c.tag==='INPUT');
  console.log('Text inputs:',JSON.stringify(editable));
  // No name was exposed on the first capture. Probe the actual 16 control
  // next to the weight selector, not an inferred accessible name.
  const input=editable.find(c=>c.value==='16'&&c.box[0]>1180&&c.box[1]>670);
  if(input){
    await click([input.box[0]+input.box[2]*.7,input.box[1]+input.box[3]/2]);
    await stable();
    data.focusInput=await js('window.r17Read().focus');
    await key('Tab');
    data.focusTab=await js('window.r17Read().focus');
    await key('Enter');
    data.focusEnter=await js('window.r17Read().focus');
    await key('Escape');
    data.focusEscape=await js('window.r17Read().focus');
  }
  await rowClick(textRow);
  const disclosure=[1264,72];
  await click(disclosure);
  data.textCollapsed=await capture('pen-text-collapsed');
  const show=await js(`(() => {
    const b=[...document.querySelectorAll('button')].find(e=>{
      const r=e.getBoundingClientRect();return r.x>1240&&r.y>=52&&r.y<90&&
        !e.getAttribute('aria-label')&&r.width===24;
    });
    if(!b)return null;const r=b.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
  })()`);
  if(show) await click(show);
  else await click(disclosure);
  data.textReopened=await capture('pen-text-reopened');
  await rowClick(rectRow,8);
  await until(async()=> (await rows()).filter(r=>r.selected).length===2,'actual mixed selection');
  data.mixed=await capture('pen-mixed');
  await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:1210,y:706,deltaX:0,deltaY:498});
  data.mixedScroll=await capture('pen-mixed-scrolled');
  await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:1210,y:706,deltaX:0,deltaY:-590});
  await stable();
  const x= (await js('window.r17Read().controls')).find(c=>c.tag==='INPUT'&&c.value==='Mixed'&&c.box[0]<1150&&!c.disabled);
  if(x){
    await click([x.box[0]+48,x.box[1]+12]);
    data.mixedXFocus=await js('window.r17Read().focus');
    if(data.mixedXFocus?.tag==='INPUT'){
      await key('a','KeyA',4);
      await cdp('Input.insertText',{text:'111'});
      await key('Enter');
      data.mixedXCommit=(await js('window.r17Read().controls')).filter(c=>c.tag==='INPUT'&&c.box[1]<260);
      for(const [name,row] of [['Text',textRow],['Rect',rectRow]]){
        await rowClick(row);
        data['xAfter'+name]=(await js('window.r17Read().controls')).filter(c=>c.tag==='INPUT'&&c.value==='111');
      }
    }
  }
  data.events=await js('window.r17Events');
  await writeFile(join(out,'pen-inspector.ndjson'),Object.entries(data)
    .map(([stage,observed])=>JSON.stringify({stage,observed})).join('\n')+'\n');
  console.log('Mixed inputs:',JSON.stringify(data.mixed.panel.controls.filter(c=>c.tag==='INPUT')));
});
