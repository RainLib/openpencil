#!/usr/bin/env node
// R50 anonymous physical-pixel reference. Only a new offline scratch is edited.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {capEnd,corners,directedCapEnd,strokePixels} from './replay-stroke-geometry-pixels.mjs';
import {probeOpenCapInspector} from './replay-open-cap-inspector-pen.mjs';
import {probeStrokeUpstream} from './replay-stroke-upstream-pen.mjs';
import {probeOpenPathHeader} from './replay-open-path-header-pen.mjs';
import {probePathContextReference} from './replay-open-path-context-pen.mjs';
import {probePathAppearanceReference} from './replay-open-path-appearance-pen.mjs';

const [,,out]=process.argv;
assert.ok(out,'Usage: node tools/replay-stroke-geometry-pen.mjs OUTPUT');
await mkdir(out,{recursive:true});
const [width,height,dpr]=[1298,1029,2];
const rectangle=[[535,292],[679,390]];
const endpoints=[[780,430],[932,430]];

await withChrome(async({cdp,js,size,stable,move,click,drag,key,shot})=>{
  const trace=[];
  const log=async(stage,data={})=>{
    trace.push({stage,...data});
    await writeFile(join(out,'pen.ndjson'),trace.map(r=>JSON.stringify(r)).join('\n')+'\n');
  };
  const save=async tag=>{
    const data=await shot();
    await writeFile(join(out,tag+'.png'),Buffer.from(data,'base64'));
    return data;
  };
  await size(width,height);
  await cdp('Page.navigate',{url:'https://app.pen.dev/'});
  const ready='document.readyState==="complete" && !!document.querySelector("canvas") && [...document.querySelectorAll("button")].some(e=>e.textContent.trim()==="Sign In") && new URL(location.href).searchParams.has("d")';
  await until(()=>js(ready).catch(()=>false),'fresh guest document',25000);
  const url=await js('location.href');
  assert.match(url,/^https:\/\/app\.pen\.dev\/\?d=/);
  await cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  await until(()=>js('!navigator.onLine'),'offline before first authored change');
  const guard=async()=>assert.equal(await js('!navigator.onLine && location.href==='+JSON.stringify(url)),true);
  await js(`(()=>{
    const read=e=>{const r=e.getBoundingClientRect();return {tag:e.tagName,
      role:e.getAttribute('role'),label:e.getAttribute('aria-label')||e.title||e.placeholder||null,
      text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,60),value:e.matches('input')?e.value:null,
      selected:e.getAttribute('aria-selected'),level:Number(e.getAttribute('aria-level')),
      expanded:e.getAttribute('aria-expanded'),box:[r.x,r.y,r.width,r.height]};};
    const visible=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&
      r.right>=0&&r.left<innerWidth&&getComputedStyle(e).visibility==='visible';};
    window.r50Read={
      controls:()=>[...document.querySelectorAll('input,button,[role=combobox],[role=option],[role=menuitem]')].filter(visible).map(read),
      rows:()=>[...document.querySelectorAll('[role=treeitem]')].filter(visible).map(read),
      headers:()=>[...document.querySelectorAll('div,span,label,h1,h2,h3')].filter(e=>e.childElementCount===0&&visible(e)&&
        e.getBoundingClientRect().x>innerWidth-231&&['Stroke','Effects','Position','Dimensions'].includes(e.textContent.trim())).map(read),
      env:()=>({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,offline:!navigator.onLine,dark:matchMedia('(prefers-color-scheme:dark)').matches}),
    };
    window.r50Input=[];
    for(const type of ['pointerdown','focusin','input','keydown']) document.addEventListener(type,e=>{
      if(e.isTrusted)window.r50Input.push({type,key:e.key??null,text:e.data??null,x:e.clientX??null,y:e.clientY??null,
        control:document.activeElement===document.body?null:read(document.activeElement)});
    },true);
  })()`);
  const controls=()=>js('r50Read.controls()');
  const rows=()=>js('r50Read.rows()');
  const headers=()=>js('r50Read.headers()');
  const center=({box:[x,y,w,h]})=>[x+w/2,y+h/2];
  const named=async name=>(await controls()).find(e=>e.role!=='option'&&(e.label===name||e.text===name));
  const press=async (name)=>{await guard();await click(center(await until(()=>named(name),name)));await stable();};
  const chooseRow=async label=>{
    await guard();const e=await until(async()=> (await rows()).find(e=>e.label===label),label);
    await click([e.box[0]+135,e.box[1]+e.box[3]/2]);await stable();
  };
  if(!await named('Layers'))await press('Sidebar');
  await until(async()=> (await named('Frame'))?.box[0]>=390,'docked Frame tool');
  await press('Layers');
  await until(()=>js('!!document.querySelector("[role=tree]")'),'visible Layers');
  assert.deepEqual(await rows(),[],'Never use a populated draft');
  await press('Frame');await drag([462,211],[1008,620]);
  const exists=()=>rows().then(r=>r.find(r=>r.level===2));
  await press('Rectangle');await drag(...rectangle);
  const shape=await until(exists,'nested Rectangle',1500).catch(async()=>{
    await guard();await drag(...rectangle);return until(exists,'nested Rectangle retry',2100);
  });
  const stroke=async()=>{
    const hs=await headers(), top=hs.find(e=>e.text==='Stroke')?.box[1], bottom=hs.find(e=>e.text==='Effects')?.box[1];
    const paneWidth=await js('innerWidth');
    return (await controls()).filter(e=>e.box[0]>=paneWidth-231&&e.box[0]<paneWidth-8&&
      top!==undefined&&e.box[1]>=top-7&&(bottom===undefined||e.box[1]<bottom-7));
  };
  const widthField=async()=>{
    const fs=await stroke(), w=fs.find(e=>e.tag==='BUTTON'&&e.text==='W');
    return w&&fs.find(e=>e.tag==='INPUT'&&e.box[0]===w.box[0]&&e.box[1]===w.box[1]);
  };
  const edge=async name=>{
    const w=await widthField();
    return w&&(await stroke()).find(e=>e.role==='combobox'&&Math.abs(e.box[1]-w.box[1]-46)<2&&
      (name==='join'?e.box[0]<w.box[0]:e.box[0]===w.box[0]));
  };
  const alignment=async()=>(await stroke()).find(e=>e.role==='combobox'&&['Inside','Outside','Center'].includes(e.text));
  const show=async get=>{
    let e=await until(get,'real Inspector control');
    for(let i=0;i<4&&(e.box[1]<100||e.box[1]+e.box[3]>height-14);i++){
      await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-100,y:700,deltaX:0,deltaY:e.box[1]-height*.58});
      await stable();e=await until(get,'scrolled Inspector control');
    }
    assert.ok(e.box[1]>=100&&e.box[1]+e.box[3]<=height-14,JSON.stringify(e));
    return e;
  };
  const menu=()=>controls().then(x=>x.filter(e=>e.role==='option'));
  const option=async (get,label)=>{
    await guard();await click(center(await show(get)));await stable();
    const e=await until(async()=> (await menu()).find(e=>e.text===label),'visible option '+label);
    const choices=await menu();
    await click(center(e));await stable();
    await until(async()=> (await get())?.expanded==='false','choice commits and closes');
    return choices;
  };
  const ensureStroke=async()=>{
    if(!await widthField()){
      const add=async()=>{
        const y=(await headers()).find(e=>e.text==='Stroke')?.box[1];
        return (await stroke()).find(e=>e.tag==='BUTTON'&&e.box[0]>width-55&&Math.abs(e.box[1]-y)<7);
      };
      await click(center(await show(add)));await stable();
    }
    await click(center(await show(widthField)));await key('a','KeyA',4);
    await cdp('Input.insertText',{text:'24'});await key('Enter');await stable();
    assert.equal((await widthField()).value,'24');
  };
  const zoom=()=>controls().then(c=>c.find(e=>e.text==='100%'||e.value==='100%')??null);
  const capture=async (stage,label,regions,options=[])=>{
    assert.equal((await widthField()).value,'24');
    const inputs=(await controls()).filter(e=>e.tag==='INPUT'&&e.box[0]>=width-231);
    const view=await zoom();
    assert.ok(inputs.some(e=>e.value==='0°'),'no authored rotation');
    assert.equal(view?.text,'100%','fixed reference zoom');
    const meta={selection:(await rows()).filter(r=>r.selected==='true'),stroke:await stroke(),
      inspector:inputs,zoom:view,options};
    await click([441,186]);await move([441,186]);await stable();
    assert.ok(!(await rows()).some(r=>r.label===label&&r.selected==='true'),'no selection paint in the sample');
    const data=await save(stage);
    const pixels=regions.map(probe=>strokePixels(data,dpr,probe.box,probe.points,probe.paper));
    await log(stage,{...meta,pixels});
    console.log(stage,meta.stroke.filter(e=>e.role==='combobox').map(e=>e.text));
    await chooseRow(label);
    return pixels;
  };
  const env=await js('r50Read.env()');assert.deepEqual(env,{width,height,dpr,offline:true,dark:true});
  await log('environment',{env,rectangle,endpoints});
  try {
    await chooseRow(shape.label);
    await ensureStroke();
    await log('rectangle-ui',{rows:await rows(),stroke:await stroke(),headers:await headers()});
    if((await alignment())?.text!=='Center')await option(alignment,'Center');
    assert.equal((await alignment()).text,'Center');
    const corner=[corners(...rectangle[0])];
    const joins=[];
    for(const name of ['Miter','Round','Bevel']){
      const choices=await option(()=>edge('join'),name);
      joins.push(...await capture('join-'+name.toLowerCase(),shape.label,corner,choices));
    }
    await key('z','KeyZ',4);await stable();
    assert.deepEqual(await capture('join-undo',shape.label,corner),[joins[1]]);
    assert.deepEqual(joins.map(p=>[p.probes.miterOnly,p.probes.roundNotBevel]),[[255,255],[0,255],[0,0]]);

    // R44's original fixture uses Inside. Control ONLY alignment for this
    // additional measurement, normalizing against the authored gray fill.
    await option(alignment,'Inside');
    assert.equal((await alignment()).text,'Inside');
    const [x,y]=rectangle[0];
    const inside=[{box:[x+1,y+1,16,16],points:{corner:[x+2,y+2],side:[x+12,y+2]},paper:204}];
    for(const name of ['Miter','Round','Bevel']){
      const choices=await option(()=>edge('join'),name);
      await capture('inside-'+name.toLowerCase(),shape.label,inside,choices);
    }

    await key('Escape');await stable();
    await press('Pen');
    for(const p of endpoints){await click(p);await stable();}
    if(await named('Done'))await press('Done');
    await press('Move');
    const path=await until(async()=> (await rows()).find(e=>e.level===2&&e.label!==shape.label),'new nested open path');
    await chooseRow(path.label);await ensureStroke();
    await log('path-ui',{rows:await rows(),stroke:await stroke(),headers:await headers()});
    const regions=[capEnd(...endpoints[0],-1),capEnd(...endpoints[1],1)];
    assert.equal((await alignment()).text,'Center','open path uses the same controlled placement');
    const caps=[];
    for(const name of ['None','Round','Square']){
      const choices=await option(()=>edge('cap'),name);
      caps.push(await capture('cap-'+name.toLowerCase(),path.label,regions,choices));
    }
    await key('z','KeyZ',4);await stable();
    assert.deepEqual(await capture('cap-undo',path.label,regions),caps[1]);
    assert.deepEqual(caps.map(p=>p.map(s=>[s.probes.extension,s.probes.corner])),[[[0,0],[0,0]],[[255,0],[255,0]],[[255,255],[255,255]]]);
    if(process.env.OPENPENCIL_R56_REFERENCE){
      await key('Escape');await stable();
      const before=(await rows()).length;
      const diagonal=[[595,446],[715,526]];
      await press('Pen');
      for(const p of diagonal){await click(p);await stable();}
      if(await named('Done'))await press('Done');
      await press('Move');
      const tilted=await until(async()=>{
        const current=await rows();
        return current.length===before+1&&current.find(r=>r.level===2&&r.selected==='true');
      },'fresh diagonal open path');
      await chooseRow(tilted.label);await ensureStroke();
      assert.equal((await alignment()).text,'Center');
      await log('r56-diagonal-control',{diagonal,stroke:await stroke(),rows:await rows()});
      const zones=diagonal.map((p,i)=>directedCapEnd(p,diagonal[1-i]));
      const expected={None:[0,0],Round:[255,0],Square:[255,255]};
      let round;
      for(const name of ['None','Round','Square']){
        const choices=await option(()=>edge('cap'),name);
        const read=await capture('r56-diagonal-'+name.toLowerCase(),tilted.label,zones,choices);
        for(const {probes:p} of read)assert.deepEqual([p.extension,p.corner,p.body,p.white,p.normal],[...expected[name],255,0,0]);
        if(name==='Round')round=read;
      }
      await key('z','KeyZ',4);await stable();
      assert.deepEqual(await capture('r56-diagonal-undo',tilted.label,zones),round);
    }
    if(process.env.OPENPENCIL_R70_REFERENCE){
      await probeStrokeUpstream({log,save,rows,controls,guard,click,stable,cdp,js,size});
    }
    if(process.env.OPENPENCIL_R71_REFERENCE||process.env.OPENPENCIL_R74_REFERENCE||process.env.OPENPENCIL_R75_REFERENCE){
      await probeOpenPathHeader({log,save,rows,guard,click,stable,cdp,js,size,key,press,ensureStroke,
        nested:path,rectangle:shape,move,out,
        contextReplay:process.env.OPENPENCIL_R75_REFERENCE?probePathAppearanceReference:
          process.env.OPENPENCIL_R74_REFERENCE?probePathContextReference:null});
    }
    if(process.env.OPENPENCIL_R64_REFERENCE){
      await probeOpenCapInspector({log,save,rows,controls,headers,stroke,widthField,edge,
        guard,click,key,stable,cdp,js,size});
    }
  } catch(error) {
    await log('diagnostic',{rows:await rows(),all:await controls(),headers:await headers()});
    await save('diagnostic');
    throw error;
  }finally{
    await log('trusted-input',{events:await js('window.r50Input??[]')});
  }
});
