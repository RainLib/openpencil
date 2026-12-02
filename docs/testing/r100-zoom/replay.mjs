#!/usr/bin/env node
// Compare the served Rust/CanvasKit camera with the checked-in Pen receipts.
// All controls are driven by trusted browser input on a scratch document.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,outArg,mode='verify']=process.argv.slice(2);
assert(bundle && outArg && ['baseline','verify'].includes(mode),'Usage: node replay.mjs PACKAGE OUT [baseline|verify]');
const out=resolve(outArg), fixture=join(out,'camera.op');
const hash=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
const references=JSON.parse(await readFile(new URL('reference.json',import.meta.url),'utf8'));
const color=[243,38,168];
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'page',name:'Camera',children:[
  {type:'rectangle',id:'witness',name:'Zoom witness',x:0,y:0,width:22,height:14,fill:[{type:'solid',color:'#F326A8'}]},
]}]}));

const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
function marker(img,w,h,dpr,inspector) {
  let x0=img.width,y0=img.height,x1=0,y1=0,count=0;
  for(let y=86*dpr;y<(h-60)*dpr;y++) for(let x=60*dpr;x<(w-(inspector?240:24))*dpr;x++) {
    if(!img.pixel(x,y).every((v,i)=>v===color[i])) continue;
    x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y);count++;
  }
  assert(count>12,'visible authored zoom witness');
  return {bounds:[x0/dpr,y0/dpr,(x1+1)/dpr,(y1+1)/dpr],point:[(x0+x1+1)/2/dpr,(y0+y1+1)/2/dpr]};
}
function pivot(before,after,ratio=after.zoom/before.zoom) {
  assert(ratio!==1,'an effective zoom step');
  return before.point.map((p,i)=>(after.point[i]-ratio*p)/(1-ratio));
}
function closePoint(actual,expected,tolerance,title) {
  assert(actual.every((v,i)=>Math.abs(v-expected[i])<=tolerance),title+': '+JSON.stringify({actual,expected,tolerance}));
}

for(const ref of references) await withDaemon(bundle,false,base=>withChrome(async b=>{
  const [w,h,dpr]=ref.size, lane=ref.lane;
  await b.size(w,h,dpr);
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const box=(id,ms=6500)=>until(()=>b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.dataset.opBounds`),String(id),ms)
    .then(s=>s.split(',').map(Number));
  const el=(label,role)=>until(()=>b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]')).find(e=>
    e.getAttribute('aria-label')===${JSON.stringify(label)}&&e.getAttribute('role')===${JSON.stringify(role)})?.dataset.opBounds`),label)
    .then(s=>s.split(',').map(Number));
  const tap=async id=>b.click(center(await box(id)));
  const settle=async (ms=230)=>{await delay(ms);await b.stable();};
  const doc=async()=> (await get(base,'/api/mcp/document')).document;
  const zoom=async()=> Number((await b.js(`document.querySelector('[data-op-a11y-id="43510"]')?.getAttribute('aria-label')`))?.replace(/[^\d.]/g,''));
  const ctrlCrop=async(n,tag)=>{
    const image=await b.shot();
    await writeFile(join(out,lane+'-'+tag+'.png'),Buffer.from(image,'base64'));
    assert.equal(await zoom(),n);
    return screenPng(image);
  };
  const choose=async label=>{await tap(43510);await b.click(center(await el(label,'menuitem')));await settle();};
  const preset=n=>choose(`Zoom to ${n}%`);
  const step=async up=>{
    const z=await box(43510);
    await b.click([up?z[2]+18:z[0]-18,(z[1]+z[3])/2]);
    await settle(65);
    return zoom();
  };
  const steps=async up=>{
    const numbers=[await zoom()];
    for(let i=0;i<24;i++) {
      numbers.push(await step(up));
      if(numbers.at(-1)===numbers.at(-2)) break;
    }
    assert.equal(numbers.at(-1),numbers.at(-2),'zoom step reached cap');
    return numbers;
  };
  const readMarker=async inspector=>{
    const data=await b.shot();
    try { return marker(screenPng(data),w,h,dpr,inspector); }
    catch (error) {
      await writeFile(join(out,lane+'-marker-missing.png'),Buffer.from(data,'base64'));
      throw error;
    }
  };
  const sample=async(tag,inspector)=>{
    await b.move([w*.73,110]);await settle(100);
    const z=await zoom(),img=await ctrlCrop(z,tag);
    return {zoom:z,...marker(img,w,h,dpr,inspector)};
  };
  const pan=async delta=>{
    if(Math.abs(delta[0])<0.3&&Math.abs(delta[1])<0.3) return;
    const place=[w*.63,h*.67],to=place.map((v,i)=>v+delta[i]);
    // Focus the canvas so Space belongs to the pan gesture, not the dock.
    await b.click(place);
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    await space('rawKeyDown');await b.drag(place,to);await space('keyUp');await settle();
  };
  const sidebar=async open=>{
    const want=async()=> (await box(3010))[0]>40;
    if(await want()!==open) await tap(3010);
    await until(async()=>await want()===open,'sidebar position');
    await settle(410);
  };
  const wheel=async(point,dy)=>{
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:point[0],y:point[1],deltaX:0,deltaY:dy,modifiers:2});
    await settle();
    return zoom();
  };
  const original=await doc();
  await sidebar(false);
  await b.js(`window.r100=[];for(const t of ['pointerdown','pointerup','keydown','wheel'])
    addEventListener(t,e=>r100.push({type:t,key:e.key??null,trusted:e.isTrusted}),true)`);
  await preset(100);
  const up=await steps(true);
  await ctrlCrop(up.at(-1), 'ceiling');
  await preset(100);
  const down=await steps(false);
  await ctrlCrop(down.at(-1), 'floor');

  // The rounded percent alone cannot distinguish 1/64× from 2%. Prove
  // the camera ratio through the real editor's document-space drag.
  const startAtFloor=[w*.63,h*.44];
  await b.click(startAtFloor);
  await b.key('r','KeyR');
  await b.drag(startAtFloor,[startAtFloor[0]+30,startAtFloor[1]+20]);
  const nodes=async()=> (await doc()).pages[0].children;
  const created=async()=> (await nodes()).find(n=>n.id!=='witness');
  const first=await until(created,'a rectangle drawn at the floor');
  const expectedFloor=mode==='verify'?[1500,1000]:[300,200];
  // The daemon can still expose a transient drag size on the first read
  // after mouseup. Keep that sample and require the final authored size.
  const finished=await until(async()=>{
    const node=await created();
    return node&&[node.width,node.height].every((dim,i)=>Math.abs(dim-expectedFloor[i])<=0.1)&&node;
  },'final rectangle size at the actual camera floor');
  const floor={zoom:down.at(-1),dragCss:[30,20],firstObservedAfterRelease:[first.width,first.height],
    authored:[finished.width,finished.height]};
  closePoint(floor.authored,expectedFloor,0.1,'actual camera floor');
  await b.key('z','KeyZ',2);
  await until(async()=> (await nodes()).length===1,'undo floor sample');
  await b.key('v','KeyV');
  await settle();

  const offStop=[];
  for(const dy of [-24,24,-0.5,0.5]) {
    const point=[w*.47,h*.43];
    await preset(100);const before=await wheel(point,dy);const plus=await step(true);
    await preset(100);const again=await wheel(point,dy);const minus=await step(false);
    assert.equal(before,again);
    offStop.push({dy,before,plus,minus});
  }

  await choose('Zoom to fit');
  await preset(100);
  const read=await readMarker(false);
  const desired=ref.anchors.closed.before.point;
  await pan(desired.map((v,i)=>v-read.point[i]));
  const anchors={};
  const measure=async(kind,inspector)=>{
    await preset(100);
    const a=await sample(kind+'-100',inspector);
    await step(true);
    const bSnap=await sample(kind+'-step',inspector);
    await preset(100);await preset(200);
    const c=await sample(kind+'-preset',inspector);
    await preset(100);
    const ratio=mode==='baseline'?Math.exp(120*0.0015):2;
    anchors[kind]={before:a,step: bSnap,preset:c,stepPivot:pivot(a,bSnap,ratio),presetPivot:pivot(a,c,2)};
  };
  await measure('closed',false);
  await sidebar(true);
  const start=(await readMarker(false)).point;
  await pan(ref.anchors.sidebar.before.point.map((v,i)=>v-start[i]));
  await measure('sidebar',false);
  const shifted=(await readMarker(false)).point;
  await pan(desired.map((v,i)=>v-shifted[i]));
  await sidebar(false);
  await b.click((await readMarker(false)).point);await settle();
  await measure('inspector',true);
  await b.key('k','KeyK');
  await settle();
  await box(2072);
  await measure('scale',true);
  await b.key('Escape','Escape');await b.key('v','KeyV');
  await b.click([w*.28,h*.7]);
  await settle();

  // The ordinary menu and keyboard share the same camera action.
  await preset(100);
  await choose('Zoom in');const menu=await zoom();
  await b.click([w*.64,h*.71]);
  await b.key('-','Minus',2);await settle();const keyboard=await zoom();
  await choose('Zoom to fit');
  const fit={page:await zoom()};
  const pageCenter=(await readMarker(false)).point;
  await b.click(pageCenter);await settle();
  await choose('Zoom to selection');
  fit.selection=await zoom();
  await ctrlCrop(fit.selection,'selection-fit');

  let extreme=null;
  if(mode==='verify') {
    const fromFit=await steps(true);
    assert.equal(fromFit.at(-1),25600);
    // A 256× camera must really paint the selected artwork; it must not
    // merely return a new label over a blank, lost or exhausted surface.
    const high=await ctrlCrop(25600,'selected-25600');
    const [cx,cy]=ref.anchors.inspector.step;
    let art=0;
    for(let y=Math.ceil(cy*dpr)+9;y<Math.ceil(cy*dpr)+29;y++)
      for(let x=Math.ceil(cx*dpr)+9;x<Math.ceil(cx*dpr)+29;x++)
        if(high.pixel(x,y).every((v,i)=>v===color[i]))art++;
    assert(art>300,'art still present at 256×');
    extreme={steps:fromFit,artPixels:art};
  }
  const events=await b.js('r100');
  assert(events.length>120&&events.every(e=>e.trusted));
  assert.deepEqual(await doc(),original,'camera, selection and rails leave the document unchanged');
  const result={lane,mode,hash,up,down,floor,offStop,anchors,fit,menu,keyboard,extreme,trustedEvents:events.length};
  await writeFile(join(out,lane+'.json'),JSON.stringify(result,null,2)+'\n');
  console.log(JSON.stringify({lane,up,down,fit,menu,keyboard,extreme,anchors:Object.fromEntries(
    Object.entries(anchors).map(([k,v])=>[k,[v.stepPivot,v.presetPivot]]))}));
  if(mode==='verify') {
    assert.deepEqual(up,ref.up);
    assert.deepEqual(down,ref.down);
    assert.deepEqual(fit,ref.fit);
    assert.deepEqual([menu,keyboard],[200,100]);
    for(const row of offStop) assert.deepEqual([row.plus,row.minus],row.dy<0?[200,100]:[100,50]);
    for(const [kind,track] of Object.entries(anchors)) {
      assert.deepEqual([track.step.zoom,track.preset.zoom],[200,200]);
      closePoint(track.stepPivot,ref.anchors[kind].step,1.0,kind+' step anchor');
      closePoint(track.presetPivot,ref.anchors[kind].preset,1.0,kind+' preset anchor');
    }
  } else {
    assert.equal(up.at(-1),800);
    assert.equal(down.at(-1),10);
    assert.notDeepEqual(up,ref.up);
  }
}),fixture);
