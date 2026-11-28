// Real Open, Save As, bound Save, and a cold Open. No substituted file path.
import assert from 'node:assert/strict';
import { copyFile, mkdir, readFile, readdir, realpath, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { chooser } from '../r124-gradient-inspector/browser.mjs';
import { guardNetwork } from '../r118-model-picker/network.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import {
  canonical, delta, frame, frozenR134, hashFile, here, json, markers, raster, sampledRgb,
  sha, specs, validateReference, viewports,
} from './model.mjs';

const [outArg,bundleArg,serverArg,mode='candidate',widthArg='both'] = process.argv.slice(2);
assert(outArg && bundleArg && serverArg && ['candidate','frozen-r134'].includes(mode)
  && ['both','wide','narrow'].includes(widthArg),
  'Usage: node browser.mjs OUT PACKAGE WEB_SERVER [candidate|frozen-r134] [both|wide|narrow]');
const out=resolve(outArg), bundle=await realpath(bundleArg), server=await realpath(serverArg);
process.env.OPENPENCIL_REPLAY_DAEMON=server;
const artifacts={wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),daemon:await hashFile(server)};
assert.equal(artifacts.wasm===frozenR134,mode==='frozen-r134','frozen control and candidate receipts are distinct');
validateReference();
const pen=here('normalized-box.pen'), legacy=here('legacy-control.op');
const fixtureHashes={pen:await hashFile(pen),legacy:await hashFile(legacy)};
await mkdir(out,{recursive:true});
const starter=join(out,'before-open.op');
await writeFile(starter,JSON.stringify({version:'1.0.0',pages:[{id:'r137-start-page',name:'Before Open',children:[
  {type:'rectangle',id:'r137-before',name:'Before R137 Open',x:32,y:48,width:120,height:80,
    fill:[{type:'solid',color:'#817060'}]},
]}]}));

function dom() {
  const nodes=[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=e.dataset.opBounds?.split(',').map(Number)??[];
    return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      box:x===undefined?null:[x,y,r-x,b-y]};
  });
  const get=id=>nodes.find(n=>n.id===id);
  const a=document.activeElement;
  return {nodes,selection:get(2000)?.label,pane:get(2000)?.box,
    disclosure:get(2010)?.box,sidebar:get(3010)?.box,canvas:get(4000)?.box,
    zoom:get(43510)?.label,active:{tag:a.tagName,value:a.value}};
}

const center=([x,y,w,h])=>[x+w/2,y+h/2];
const ready=async()=>delay(230);
const documentRoutes=new Set(['/api/mcp/server','/api/mcp/document','/api/mcp/version',
  '/api/mcp/selection','/api/mcp/indicators','/api/mcp/events']);
function isStatic(path) {
  return path==='/'||path==='/favicon.ico'||['/pkg/','/canvaskit/','/assets/'].some(dir=>path.startsWith(dir));
}

function markerBox(image,color) {
  const {width,height,pixel}=image;
  const bounds=[width,height,-1,-1];
  for(let y=0;y<height;y++) for(let x=0;x<width;x++){
    const p=pixel(x,y);
    if(p[0]!==color[0] || p[1]!==color[1] || p[2]!==color[2]) continue;
    bounds[0]=Math.min(bounds[0],x); bounds[1]=Math.min(bounds[1],y);
    bounds[2]=Math.max(bounds[2],x); bounds[3]=Math.max(bounds[3],y);
  }
  return bounds[2]>=0?bounds:null;
}

function markerOrigin(image,box,color,dpr) {
  const [x,y,x1,y1]=box, span=6*dpr;
  const {pixel}=image;
  function coverage(at,edge,background) {
    const rgb=pixel(...at), bg=pixel(...background);
    const contrast=color.map((n,i)=>Math.abs(n-bg[i]));
    const i=contrast.indexOf(Math.max(...contrast));
    return edge-(rgb[i]-bg[i])/(color[i]-bg[i]);
  }
  assert([span-1,span].includes(x1-x+1)&&[span-1,span].includes(y1-y+1),'registration sizes confirm scale');
  // An aligned marker has all 12 full pixels at DPR 2. If the origin is
  // fractional, recover the covered fraction of the immediately preceding
  // pixel instead of rounding camera phase into a different sample.
  return [
    x1-x+1===span?x:coverage([x-1,y+3],x,[x-2,y+3]),
    y1-y+1===span?y:coverage([x+3,y-1],y,[x+3,y-2]),
  ];
}

function selectedOutline(before,after,origin,dpr,s) {
  const at=(x,y)=>[Math.round(origin[0]+x*dpr),Math.round(origin[1]+y*dpr)];
  const edges=[[],[]];
  for(const u of [0.23,.39,.63,.78]) {
    const [left,top]=at(s.x,s.y+u*s.height);
    edges[0].push([-3,-2,-1,0,1,2].some(d=>delta([...before.pixel(left+d,top)],[...after.pixel(left+d,top)])>30));
    const [right,bottom]=at(s.x+u*s.width,s.y+s.height);
    edges[1].push([-3,-2,-1,0,1,2].some(d=>delta([...before.pixel(right,bottom+d)],[...after.pixel(right,bottom+d)])>30));
  }
  const changes=edges.map(side=>side.filter(Boolean).length);
  assert(changes.every(n=>n>=3),`${s.key}: the selected Path outline must cover its own box ${changes}`);
  return changes;
}

async function browser(b,base,view,dir,bound) {
  assert(!/^431[0-8]$/.test(new URL(base).port),'not a shared preview');
  await mkdir(dir,{recursive:true});
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  const response=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
  assert(response.ok&&sha(Buffer.from(await response.arrayBuffer()))===artifacts.wasm,'daemon serves the supplied release');
  let saving=false;
  const gate=await guardNetwork(b,(url,method)=>url.origin===base&&(
    method==='GET'&&(isStatic(url.pathname)||documentRoutes.has(url.pathname))||
    method==='POST'&&(url.pathname==='/api/mcp/selection'||
      (bound?saving&&url.pathname==='/api/file/save':url.pathname==='/api/file/unbind'))));
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const mod=await until(()=>b.js('document.readyState!=="loading" && (navigator.platform.includes("Mac")?4:2)'),'browser platform');
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const chrome=(await b.cdp('Browser.getVersion')).product;
  await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&
    e.params.response.url===base+'/pkg/op_host_web_bg.wasm'&&e.params.response.status===200),
    'Chromium loaded that same-origin wasm',15000);
  const read=()=>b.js(`(${dom})()`);
  const wait=(fn,what)=>until(async()=>fn(await read()),what,15000);
  const layer=name=>wait(s=>s.nodes.find(n=>n.role==='treeitem'&&n.label===name),`visible layer ${name}`);
  const click=box=>b.click(center(box));
  const settle=async()=>{await ready(); await b.stable();};
  const a11yClick=(id,label)=>wait(s=>s.nodes.find(n=>n.id===id&&n.box),label).then(n=>click(n.box));
  const menu=async(pattern)=>{
    await a11yClick(43540,'File menu trigger');
    const item=await wait(s=>s.nodes.find(n=>n.role==='menuitem'&&pattern.test(n.label)&&n.box),String(pattern));
    await click(item.box);
  };
  const grab=async(name)=>{
    await settle();
    const png=await b.shot(), bytes=Buffer.from(png,'base64');
    if (name) await writeFile(join(dir,name+'.png'),bytes);
    const image=screenPng(png);
    assert.deepEqual([image.width,image.height],view.slice(0,2).map(v=>v*view[2]));
    return {image,pngSha256:sha(bytes)};
  };
  const open=async(file)=>{
    const event=await chooser(b,()=>menu(/^Open File/i),file);
    await layer(frame.name);
    return event;
  };
  const download=async(filename)=>{
    const scratch=join(dir,filename+'-download');
    await mkdir(scratch);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:scratch});
    await menu(/^Save As\b(?!.*Template)/i);
    const name=await until(async()=> (await readdir(scratch)).find(n=>/\.(?:op|pen)$/i.test(n)),'real document download',10000);
    const from=join(scratch,name), to=join(dir,filename+'.op');
    await copyFile(from,to);
    await wait(s=>s.selection==='Path','File Save As leaves the Path selected');
    return {path:to,sha256:await hashFile(to),browserDownload:name,PathSelected:true};
  };
  const save=async(file)=>{
    const from=b.events.length;
    saving=true;
    await menu(/^Save$/);
    const response=await until(()=>b.events.slice(from).find(e=>e.method==='Network.responseReceived'
      && e.params.response.url===base+'/api/file/save'),'actual bound File Save',12000);
    const request=b.events.slice(from).find(e=>e.method==='Network.requestWillBeSent'
      && e.params.requestId===response.params.requestId);
    await until(()=>b.events.slice(from).find(e=>e.method==='Network.loadingFinished'
      && e.params.requestId===response.params.requestId),'bound Save response body');
    saving=false;
    assert.equal(request?.params.request.method,'POST');
    assert.equal(response.params.response.status,200);
    const data=JSON.parse(request.params.request.postData??
      (await b.cdp('Network.getRequestPostData',{requestId:response.params.requestId})).postData);
    assert(data.document,'the real file request carries the typed browser document');
    const dest=join(dir,'saved.op');
    await copyFile(file,dest);
    await wait(s=>s.selection==='Path','File Save leaves the Path selected');
    return {path:dest,status:200,sha256:await hashFile(dest),posted:data.document,PathSelected:true};
  };
  const prepare=async()=>{
    const [w,h,dpr]=view;
    await layer(frame.name);
    for(const s of specs) await layer(s.name);
    const current=await read();
    if(current.canvas?.[0]>0) {
      await click(current.sidebar);
      await wait(s=>s.canvas?.[0]===0,'left sidebar closed');
    }
    await b.key('0','Digit0',mod);
    await wait(s=>s.zoom==='100%','actual 100% canvas zoom');
    let {image}=await grab();
    let mark=markerBox(image,markers[0].rgb);
    assert(mark,'registration origin is visible before aligning');
    // Align safely left of the full Inspector at either width using a
    // genuine pan. Width and height are verified from both device marks.
    const [left,top]=markerOrigin(image,mark,markers[0].rgb,dpr).map(v=>v/dpr);
    const x=Math.max(116,left), y=Math.max(240,top);
    const moved=[x+116-left,y+240-top];
    await b.down([x,y],{button:'middle',buttons:4});
    await b.move(moved,{button:'middle',buttons:4});
    await b.up(moved,{button:'middle'});
    ({image}=await grab('unselected-at-100'));
    mark=markerBox(image,markers[0].rgb);
    const corner=markerBox(image,markers[1].rgb);
    assert(mark && corner,'both registration marks are visible after real camera pan');
    const origin=markerOrigin(image,mark,markers[0].rgb,dpr);
    const far=markerOrigin(image,corner,markers[1].rgb,dpr);
    assert(far.every((v,i)=>Math.abs(v-origin[i]-markers[1].at[i]*dpr)<=.08),'both markers agree at 100%');
    assert(mark[0]>=40*dpr&&mark[1]>=100*dpr&&corner[0]<(w-235)*dpr&&corner[1]<(h-80)*dpr,
      'witnesses are clear of chrome and the full Inspector');
    assert.equal((await read()).zoom,'100%');
    return {origin,marks:[mark,corner],unselected:image};
  };
  const pickAndMeasure=async(mode)=>{
    const {origin,marks,unselected}=await prepare(), [,,dpr]=view;
    const paths={};
    for(const s of specs) {
      await b.click([origin[0]/dpr+s.x+s.width/2,origin[1]/dpr+s.y+s.height/2],{modifiers:mod});
      const paneOrToggle=await wait(u=>u.pane||u.disclosure,`${s.name} Inspector`);
      if(!(await read()).pane) await click(paneOrToggle);
      await wait(u=>u.selection==='Path'&&u.pane,`${s.name} editable type`);
      await b.move([4,95]);
      const {image,pngSha256}=await grab(s.key+'-selected');
      assert.deepEqual(markerBox(image,markers[0].rgb),marks[0],'camera/origin stable on selection');
      paths[s.key]={...raster(image,origin,dpr,mode,[s])[s.key],layer:s.name,pngSha256,
        selectedOutline:selectedOutline(unselected,image,origin,dpr,s)};
    }
    return {originDevice:origin,marks,PathSelected:(await read()).selection==='Path',paths};
  };
  return {base,chrome,layer,open,download,save,pickAndMeasure,network:()=>{
    const {delivered,blocked}=gate.result();
    assert(delivered.every((r)=>r[1]===base),'the browser never leaves its private loopback origin');
    return {delivered:[...new Set(delivered.map(r=>r[0]+' '+r[2]))],
      blocked:[...new Set(blocked.map(r=>r[0]+' '+r[1]+r[2]))]};
  }};
}

async function prove(view,input,dir,boundDoc,run) {
  let result;
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    const ui=await browser(b,base,view,dir,boundDoc);
    await ui.layer(boundDoc?frame.name:'Before R137 Open');
    result={...await run(ui,file,input),origin:base,browser:ui.chrome,network:ui.network()};
  }),boundDoc?input:starter);
  return result;
}

async function suite(lane,view,input,label,projection,stopAfterPicker=false) {
  const root=join(out,lane,label);
  const opened=await prove(view,input,join(root,'picker'),false,async(ui,file)=>{
    const fingerprint=await hashFile(file);
    const inputEvents=await ui.open(input);
    const measured=await ui.pickAndMeasure(projection);
    const download=await ui.download('picked');
    const authored=canonical(await json(download.path),projection);
    assert.equal(await hashFile(file),fingerprint,'file picker never overwrites the previously bound file');
    return {inputEvents,measured,download,authored};
  });
  if(stopAfterPicker) return {opened};
  const bound=await prove(view,opened.download.path,join(root,'bound'),true,async(ui,file)=>{
    const measured=await ui.pickAndMeasure(projection);
    const {posted,...saved}=await ui.save(file);
    const authored=canonical(await json(saved.path),projection);
    assert.deepEqual(canonical(posted,projection),authored,'visible UI Save request and daemon disk agree');
    assert.deepEqual(authored,opened.authored,'canonical fields on disk are unchanged by binding and saving');
    assert.deepEqual(sampledRgb(measured.paths),sampledRgb(opened.measured.paths));
    return {measured,saved,authored};
  });
  const cold=await prove(view,bound.saved.path,join(root,'cold'),false,async(ui)=>{
    const inputEvents=await ui.open(bound.saved.path);
    const measured=await ui.pickAndMeasure(projection);
    const download=await ui.download('reopened');
    const authored=canonical(await json(download.path),projection);
    assert.deepEqual(authored,bound.authored,'real cold browser load retains precision and stops');
    assert.deepEqual(sampledRgb(measured.paths),sampledRgb(bound.measured.paths),'cold paint is exact at the sampled pixels');
    return {inputEvents,measured,download,authored};
  });
  assert.equal(new Set([opened.origin,bound.origin,cold.origin]).size,3,'three independent daemons');
  return {opened,bound,cold};
}

const lanes={};
const control=mode==='candidate'?await json(here('control.json')):null;
if(control) assert.deepEqual(control.fixtureHashes,fixtureHashes,'frozen control belongs to these exact fixtures');
for (const [i,lane] of ['wide','narrow'].entries()) {
  if(widthArg!=='both' && widthArg!==lane) continue;
  const view=viewports[i];
  const cases={};
  cases.legacy=await suite(lane,view,legacy,'legacy','legacy');
  const legacyRgb=sampledRgb(cases.legacy.opened.measured.paths);
  if(control) assert.deepEqual(legacyRgb,control.browser[lane].legacyRgb,'exact unchanged legacy samples vs frozen R134');
  cases[mode==='candidate'?'normalized':'penDropsBox']=await suite(
    lane,view,pen,'pen',mode==='candidate'?'box':'legacy',mode!=='candidate');
  if(mode==='frozen-r134') {
    const dropped=cases.penDropsBox.opened.measured.paths;
    assert.deepEqual(sampledRgb(dropped),legacyRgb,'the frozen browser renders the actual .pen as angle-only');
    assert(dropped.start.boxMax>60&&dropped.endFree.boxMax>45,'negative control cannot masquerade as normalized paint');
  }
  lanes[lane]={view,legacyRgb,cases};
  console.log(`PASS ${lane} ${mode}: File picker, selected Paths, 100% paints, Save 200, cold load`);
}
assert.deepEqual({pen:await hashFile(pen),legacy:await hashFile(legacy)},fixtureHashes);
await writeFile(join(out,'browser.json'),JSON.stringify({mode,artifacts,fixtureHashes,lanes},null,2)+'\n');
