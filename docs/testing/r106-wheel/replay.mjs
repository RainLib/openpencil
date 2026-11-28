#!/usr/bin/env node
// Trusted paired-DPR camera replay against an isolated managed daemon.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,directory,mode='verify']=process.argv.slice(2);
assert(bundle && directory && ['verify','baseline'].includes(mode),
  'Usage: node replay.mjs PACKAGE OUT [verify|baseline]');
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const out=resolve(directory), fixture=join(out,'wheel-fixture.op');
const W=1298,H=1029, normal=[657,504], alternate=[796,407];
const names=['F326A8','3CE58B'], sizes=[[36,28],[30,24]];
const shades=names.map(n=>Buffer.from(n,'hex'));
const sha=b=>createHash('sha256').update(b).digest('hex');
const center=([l,t,r,b])=>[(l+r)/2,(t+b)/2];
const modifierKeys=n=>[!!(n&8),!!(n&2),!!(n&4),!!(n&1)];
const blob="openpencil-rust-web-settings::anon";
const asset=['/pkg/op_host_web_bg.wasm','/pkg/op_host_web.js'];
const comparison=[
  ['fractional',0,0.5], ['down',0,24], ['up',0,-24],
  ['oversize-down',0,3000], ['oversize-up',0,-3000],
  ['diagonal',18,-24], ['diagonal-cap',90,-120], ['pure-x',24,0],
  ['shift-y',0,24,8], ['shift-diagonal',18,-24,8], ['alt-y',0,24,1],
  ['ctrl-up',0,-24,2], ['ctrl-down-cap',0,3000,2], ['ctrl-ignore-x',3000,-24,2],
  ['ctrl-no-y',24,0,2], ['meta-small',0,14,4], ['meta-cap',0,-3000,4],
  ['meta-and-ctrl',0,3000,6], ['meta-no-y',24,0,4],
  ['pointer-control',0,-24,2,alternate], ['pointer-bare',0,-24,0,alternate],
];
const serial=['split-zoom',0,-6,0,normal,4];
const children=sizes.map(([width,height],i)=>({
  id:'witness-'+i,type:'rectangle',name:'Camera witness '+i,
  x:i?45:-79,y:i?41:-68,width,height,fill:[{type:'solid',color:'#'+names[i]}],
}));
// Tiny camouflaged layers inside the witness extents make Layers scrollable
// without changing the content bounds or either colored box.
for(let i=0;i<92;i++) children.push({
  id:'scroll-'+i,type:'rectangle',name:'Scroll witness '+String(i).padStart(2,'0'),
  x:0,y:0,width:1,height:1,fill:[{type:'solid',color:'#18181B'}],
});
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'page',name:'Wheel witnesses',children}]}));

function boxes(bytes,dpr){
  const image=screenPng(bytes);
  assert.deepEqual([image.width,image.height],[W*dpr,H*dpr]);
  const roi=[64*dpr,80*dpr,(W-30)*dpr,(H-65)*dpr];
  const found=names.map(()=>[Infinity,Infinity,-Infinity,-Infinity]);
  for(let y=roi[1];y<roi[3];y++) for(let x=roi[0];x<roi[2];x++){
    const p=image.pixel(x,y);
    const i=p.equals(shades[0])?0:p.equals(shades[1])?1:-1;
    if(i<0)continue;
    const r=found[i];
    if(x<r[0])r[0]=x;
    if(y<r[1])r[1]=y;
    if(x+1>r[2])r[2]=x+1;
    if(y+1>r[3])r[3]=y+1;
  }
  assert(found.every(r=>r.every(Number.isFinite)
    && r[0]>roi[0] && r[1]>roi[1] && r[2]<roi[2] && r[3]<roi[3]),
    'both witness rectangles are visible: '+JSON.stringify(found));
  return found.map(r=>r.map(v=>v/dpr));
}

// Fit the independently measured R102 curves to real delivered DOM events.
// Baseline uses the historical route on purpose and never claims R106.
function expected(running,e,pref,legacy) {
  let {dx,dy,x,y,ctrl,meta,alt,shift}=e;
  let f=1,v=[0,0];
  const clamp=(v,cap)=>Math.max(-cap,Math.min(cap,v));
  if(legacy ? (ctrl||meta||alt||(!dx&&!shift)) : (ctrl||meta||pref)) {
    f=legacy
      ? Math.exp(-0.0015*clamp(dy*(ctrl||meta||alt?4:1.35),175))
      : 1-0.012*clamp(dy,meta?15:30);
    v=[(1-f)*x,(1-f)*y];
  } else {
    if(legacy&&shift&&!dx)[dx,dy]=[dy,0];
    const gain=Math.min(1.5,120/Math.hypot(dx,dy));
    v=[-dx*gain,-dy*gain];
  }
  return {ratio:running.ratio*f,offset:running.offset.map((n,i)=>f*n+v[i])};
}
const measure=(before,after,model)=>Math.max(...before.flatMap((r,k)=>r.map((v,i)=>
  Math.abs(after[k][i]-(v*model.ratio+model.offset[i%2])))));

async function fingerprint(base,path){
  const r=await fetch(base+path,{cache:'no-store'});
  assert.equal(r.status,200,path);
  const content=Buffer.from(await r.arrayBuffer());
  if(path.endsWith('wasm'))assert.equal(content.readUInt32BE(0),0x0061736d);
  return {path,sha256:sha(content),bytes:content.length};
}

const lanes=[];
for(const dpr of [1,2])await withDaemon(bundle,false,(base,managedFile)=>withChrome(async b=>{
  assert.notEqual(Number(new URL(base).port),4310);
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  const beforeAsset=await Promise.all(asset.map(path=>fingerprint(base,path)));
  const fixtureHash=sha(await readFile(managedFile));
  const current=async()=> (await get(base,'/api/mcp/document')).document;
  const initialDoc=await current();
  const entry=base+'/?locale=en-US&theme=dark';
  const box=id=>until(()=>b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.dataset.opBounds`),
    'control '+id,8000).then(s=>s.split(',').map(Number));
  const settle=async(ms=88)=>{await delay(ms);await b.stable();};
  const zoom=()=>b.js(`Number(document.querySelector('[data-op-a11y-id="43510"]')?.getAttribute('aria-label')?.replace('%',''))`);
  const drawer=async open=>{
    if(((await box(3010))[0]>40)!==open) await b.click(center(await box(3010)));
    await until(async()=>(((await box(3010))[0]>40)===open),'Layers sidebar placement');
    await settle(360);
  };
  const choose=async name=>{
    await b.click(center(await box(43510)));
    const item=await until(()=>b.js(`[...document.querySelectorAll('[role=menuitem]')]
      .find(e=>e.getAttribute('aria-label')===${JSON.stringify(name)})?.dataset.opBounds`),name,5000);
    await b.click(center(item.split(',').map(Number)));
    await settle();
  };
  const reset=async start=>{
    await choose('Zoom to fit');
    await choose(start===100?'Zoom to 100%':'Zoom to 200%');
    if(start===400){
      const [,t,r,bt]=await box(43510);
      await b.click([r+18,(t+bt)/2]);
      await settle();
    }
    await until(async()=>await zoom()===start,'exact start '+start);
  };
  const preferences=()=>b.js(`(() => {const v=JSON.parse(localStorage.getItem(${JSON.stringify(blob)})??'{}');
    return {version:v.version??null,grid:v.show_pixel_grid??null,wheel:v.scroll_wheel_zoom??null};})()`);
  const screenshot=async name=>writeFile(join(out,`dpr${dpr}-${name}.png`),Buffer.from(await b.shot(),'base64'));
  async function settings(want,tag) {
    // Real System row geometry already used by the R96 and R101 replays.
    await b.size(1024,768,dpr);
    await settle(230);
    await b.click([574,26]);await settle(240);
    await b.click([483,88]);await settle(210);
    await b.key('Tab'); // Pixel grid, still first and unchanged.
    if((await preferences()).grid!==false){
      await b.key('Enter');
      await until(async()=>((await preferences()).grid===false),'System grid reset for optical witness');
    }
    if(want!==null){
      await b.key('Tab'); // New wheel-zoom switch.
      await screenshot(`system-${tag}-before`);
      await b.key('Enter');
      await until(async()=>((await preferences()).wheel===want),'persisted wheel setting '+want,4000);
      await screenshot(`system-${tag}-after`);
    } else await screenshot(`system-${tag}`);
    await b.key('Escape');
    await b.size(W,H,dpr);
    await settle(270);
    return preferences();
  }
  const install=()=>b.js(`(() => {
    window.r106={events:[],epoch:performance.timeOrigin};
    addEventListener('wheel',e=>{
      const mode=e.deltaMode;
      const item={dx:e.deltaX,dy:e.deltaY,mode,x:e.clientX,y:e.clientY,shift:e.shiftKey,ctrl:e.ctrlKey,
        meta:e.metaKey,alt:e.altKey,trusted:e.isTrusted,target:e.target.id,dpr:devicePixelRatio};
      r106.events.push(item);
      setTimeout(()=>{item.prevented=e.defaultPrevented;},0);
    },{capture:true,passive:true});
  })()`);
  async function mount(reload=false) {
    await b.size(W,H,dpr);
    const previous=reload ? await b.js('performance.timeOrigin') : null;
    if(reload)await b.cdp('Page.reload',{ignoreCache:true});
    else assert(!(await b.cdp('Page.navigate',{url:entry})).errorText);
    await until(()=>b.js(`performance.timeOrigin!==${previous??0}
      && !!document.querySelector('[data-op-a11y-id="43510"]')`),'fresh mounted editor',18000);
    const epoch=await b.js('performance.timeOrigin');
    await drawer(false);
    await install();
    return epoch;
  }
  async function packet(test){
    const [label,dx,dy,flags=0,point=normal,times=1]=test;
    await b.move(point);
    await b.js('r106.events.length=0');
    const cdp={type:'mouseWheel',x:point[0],y:point[1],deltaX:dx*dpr,deltaY:dy*dpr,modifiers:flags};
    for(let i=0;i<times;i++){
      if(i)await delay(30);
      await b.cdp('Input.dispatchMouseEvent',cdp);
    }
    await settle(105);
    const delivered=await b.js('r106.events');
    assert.equal(delivered.length,times,`real wheel count for ${label}`);
    for(const e of delivered){
      assert.equal(e.trusted,true);
      assert.equal(e.prevented,true);
      assert.deepEqual([e.mode,e.dpr,e.target],[0,dpr,'op']);
      assert.deepEqual([e.x,e.y],point);
      assert.deepEqual([e.shift,e.ctrl,e.meta,e.alt],modifierKeys(flags));
      assert(Math.max(Math.abs(e.dx-dx),Math.abs(e.dy-dy))<=0.001,`matched CSS deltas for ${label}`);
    }
    return {cdp,delivered};
  }
  const shot=async()=>boxes(await b.shot(),dpr);
  const observations=[],owned=[],reloaded=[];
  async function run(test,start,pref,phase){
    await reset(start);
    const before=await shot();
    for(const [i,r] of before.entries()){
      const actual=[r[2]-r[0],r[3]-r[1]];
      assert(actual.every((n,j)=>Math.abs(n-sizes[i][j]*start/100)<=1.25),'exact starting scale in pixels');
    }
    const input=await packet(test),after=await shot(),display=await zoom();
    const model=input.delivered.reduce((a,e)=>expected(a,e,pref,mode==='baseline'),{ratio:1,offset:[0,0]});
    const error=measure(before,after,model);
    const label=test[0];
    observations.push({phase,pref,start,label,display,error,model,before,after,...input});
    assert.equal(display,Math.round(start*model.ratio),`dpr${dpr} ${phase} ${start}% ${label} display`);
    assert(error<=1.25,`dpr${dpr} ${phase} ${start}% ${label} corners lost by ${error} CSS px`);
  }
  const rows=()=>b.js(`[...document.querySelectorAll('[role=treeitem][data-op-bounds]')].filter(e=>
    /^Scroll witness /.test(e.getAttribute('aria-label'))).map(e=>{
    const r=e.dataset.opBounds.split(',').map(Number); return [e.getAttribute('aria-label'),...r];
  }).filter(([,x,y,r,b])=>x<360&&r>80&&y>106&&b<innerHeight-95).sort((a,b)=>a[2]-b[2])`);
  async function panel(pref){
    await drawer(true);
    await reset(100);
    const rowsBefore=await until(async()=>{const r=await rows();return r.length>8&&r;},'visible Layers witnesses');
    const point=center(rowsBefore[6].slice(1)).map(Math.round);
    const before=await shot();
    const data=await packet(['layers-scroll',0,420,0,point]);
    const after=await shot();
    const rowsAfter=await rows();
    assert.equal(await zoom(),100,'Layers wheel never changes camera scale');
    assert.deepEqual(after,before,'Layers wheel never moves authored canvas content');
    assert(rowsAfter.length>8 && rowsAfter[0][0]!==rowsBefore[0][0],'Layers moved to a different set of visible rows');
    owned.push({pref,before,after,rowsBefore,rowsAfter,...data});
    await drawer(false);
  }
  // Read the browser's actual response before letting it continue unchanged.
  // The full Wasm body can be evicted from the Network inspector cache.
  await b.cdp('Fetch.enable',{patterns:asset.map(path=>({urlPattern:base+path,requestStage:'Response'}))});
  const captureNetwork=Promise.all(asset.map(async path=>{
    const paused=await until(()=>b.events.find(e=>
      e.method==='Fetch.requestPaused'&&e.params.request.url===base+path),path+' response',22000);
    const {requestId,responseStatusCode}=paused.params;
    try {
      assert.equal(responseStatusCode,200,path);
      const data=await b.cdp('Fetch.getResponseBody',{requestId});
      const content=Buffer.from(data.body,data.base64Encoded?'base64':'utf8');
      const fingerprint={path,sha256:sha(content),bytes:content.length};
      assert.deepEqual(fingerprint,beforeAsset.find(r=>r.path===path),'exact mounted response bytes');
      return fingerprint;
    } finally {
      await b.cdp('Fetch.continueResponse',{requestId});
    }
  }));
  const [browserEpoch,network]=await Promise.all([mount(),captureNetwork]);
  await b.cdp('Fetch.disable');
  const userAgent=await b.js('navigator.userAgent');
  const prefsAtMount=await preferences();
  assert.notEqual(prefsAtMount.wheel,true,'fresh browser starts in default mode');
  const prefsDefault=await settings(null,'default');
  assert.equal(prefsDefault.wheel,mode==='verify'?false:null);
  for(const start of [100,400])for(const t of comparison)await run(t,start,false,'default');
  await panel(false);
  if(mode==='verify'){
    assert.equal((await settings(true,'on')).wheel,true);
    for(const start of [100,400])for(const t of [...comparison,serial])await run(t,start,true,'enabled');
    await panel(true);
    const enabledEpoch=await mount(true);
    assert.notEqual(enabledEpoch,browserEpoch);
    assert.equal((await preferences()).wheel,true);
    await run(['after-reload-on',0,24],100,true,'enabled-reload');
    const off=await settings(false,'off');
    assert.equal(off.wheel,false);
    const disabledEpoch=await mount(true);
    assert.notEqual(disabledEpoch,enabledEpoch);
    assert.equal((await preferences()).wheel,false);
    await run(['after-reload-off',0,24],100,false,'disabled-reload');
    reloaded.push({enabledEpoch,disabledEpoch});
  }
  assert.deepEqual(await current(),initialDoc,'camera and settings leave the mounted document unchanged');
  assert.equal(sha(await readFile(managedFile)),fixtureHash,'managed document bytes unchanged');
  assert.deepEqual(await Promise.all(asset.map(path=>fingerprint(base,path))),beforeAsset,'package response stable');
  const lane={dpr,browserEpoch,userAgent,mode,network,prefsAtMount,prefsDefault,observations,owned,reloaded,
    documentUnchanged:true,fixtureHash};
  lanes.push(lane);
  await writeFile(join(out,`dpr${dpr}.json`),JSON.stringify(lane,null,2)+'\n');
  console.log(JSON.stringify({dpr,mode,tests:observations.length,owned:owned.length,reloaded:reloaded.length,
    maxError:Math.max(...observations.map(t=>t.error)),wasm:network[0].sha256}));
}),fixture);

const eventSignatures=lane=>lane.observations.map(({delivered,...a})=>[a.phase,a.label,a.start,
  delivered.map(e=>[e.dx,e.dy,e.x,e.y,e.mode,e.ctrl,e.meta,e.shift,e.alt])]);
assert.deepEqual(eventSignatures(lanes[0]),eventSignatures(lanes[1]),'paired DPRs received the same DOM WheelEvents');
assert.deepEqual(lanes[0].network,lanes[1].network,'paired DPRs used the same supplied package');
await writeFile(join(out,'receipt.json'),JSON.stringify({mode,matchedTrustedInput:true,lanes},null,2)+'\n');
