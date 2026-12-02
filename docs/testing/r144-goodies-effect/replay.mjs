#!/usr/bin/env node
import assert from 'node:assert/strict';
import {mkdir,readFile,readdir,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual as same} from 'node:util';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {center,chooser,sha} from '../r124-gradient-inspector/browser.mjs';
import {applied,cropOrigin,dpr,firstMark,fixture,frame,layout,node,page,paintDiff,register,text,vector,verifyPaint} from './model.mjs';

const [outArg,pkgArg,serverArg,width='both',mode='candidate']=process.argv.slice(2);
assert(outArg&&pkgArg&&serverArg&&['wide','narrow','both'].includes(width)&&['candidate','r142'].includes(mode),
  'Usage: node replay.mjs NEW_OUT WEB_PACKAGE WEB_SERVER [wide|narrow|both] [candidate|r142]');
const [out,pkg,server]=[resolve(outArg),await realpath(pkgArg),await realpath(serverArg)];
const digest=async path=>sha(await readFile(path));
const artifacts={wasm:await digest(join(pkg,'op_host_web_bg.wasm')),server:await digest(server)};
const r142={wasm:'653796e7086d9abfe38fc493d88fe5fad4aa2b35eae89af7756ce34a8d1a0870',
  server:'c35ad7ea5d095dd5a96588fb2365df863ccc90979a359dedbf6bea9c32d065ad'};
if(mode==='r142')assert.deepEqual(artifacts,r142,'use the immutable verified R142 pair');
else assert.notEqual(artifacts.wasm,r142.wasm,'R142 is the named negative control');
process.env.OPENPENCIL_REPLAY_DAEMON=server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out);

const original=JSON.parse(await readFile(new URL('../r144-goodies-effect-reference/witness.op',import.meta.url)));
const source=join(out,'registered-witness.op'), landing=join(out,'unrelated-landing.op');
const writeJson=(path,value)=>writeFile(path,JSON.stringify(value,null,2)+'\n');
await writeJson(source,fixture(original));
await writeJson(landing,{version:'1.0.0',pages:[{id:'r144-cold-page',name:'Before File Open',children:[
  {type:'rectangle',id:'cold-landing',name:'R144 Cold Landing',width:72,height:60},
]}]});

const submit='/api/file/save';
const readRoutes=new Set(['/api/mcp/document','/api/mcp/server','/api/mcp/version','/api/mcp/events',
  '/api/mcp/selection','/api/mcp/indicators']);
const syncRoutes=new Set(['/api/mcp/document','/api/mcp/selection','/api/mcp/sync-reset']);
const localStatic=path=>path==='/'||path==='/favicon.ico'||['/pkg/','/canvaskit/','/assets/'].some(prefix=>path.startsWith(prefix));
function a11y(){
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    if(!(r>x&&b>y))return [];
    return [{id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      expanded:e.getAttribute('aria-expanded'),box:[x,y,r-x,b-y]}];
  });
}
function input(){
  window.r144Input=[];
  for(const kind of ['pointerdown','keydown'])addEventListener(kind,e=>{
    if(e.isTrusted)r144Input.push({kind,key:e.key??null,tag:e.target.tagName,
      at:'clientX' in e?[e.clientX,e.clientY]:null,modifiers:(e.metaKey?4:0)+(e.ctrlKey?2:0)+(e.shiftKey?8:0)});
  },true);
}
const modal='Goodies', preview='Shader only · ASCII', example='Use Shader Example · ASCII',
  effect='Apply Shader Effect · ASCII', fill='Add Shader Fill · Iridescent Glass', badge='Show ASCII shader effect';
const shown=[preview,example,effect,fill,badge];

async function session(base,b,view,folder,r,bound) {
  assert(new URL(base).hostname==='127.0.0.1'&&!/^43(?:1[0-9]|2[0-3])$/.test(new URL(base).port),
    'disposable loopback, not a stable preview');
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  let saving=false,origin;
  const gate=await guardNetwork(b,(url,method)=>url.origin===base&&(
    method==='GET'&&(readRoutes.has(url.pathname)||localStatic(url.pathname))||
    method==='POST'&&(bound?(syncRoutes.has(url.pathname)||saving&&url.pathname===submit):
      ['/api/mcp/sync-reset','/api/mcp/selection','/api/file/unbind'].includes(url.pathname))));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${input})()`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const wasm=base+'/pkg/op_host_web_bg.wasm';
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
    &&e.params.response.status===200),'exact package mounted',15000);
  const served=await fetch(wasm,{cache:'no-store',redirect:'error'});
  assert(served.ok&&sha(Buffer.from(await served.arrayBuffer()))===artifacts.wasm);
  const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
  const snapshot=()=>b.js(`(${a11y})()`);
  const lookup=async(id,role)=>(await snapshot()).find(n=>
    (id instanceof RegExp?id.test(n.name??''):n.name===id||n.id===id)&&(!role||n.role===role));
  const find=(id,role)=>until(()=>lookup(id,role),'visible '+id,10000);
  const click=async(id,role,mods=0)=>{
    const item=await find(id,role);
    const p=center(item.box);
    await b.click(p,{modifiers:mods});
    return p;
  };
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const selection=ids=>until(async()=>same((await selected()).slice().sort(),[...ids].sort()),'selection '+ids,10000);
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const waitDoc=(expected,label)=>until(async()=>same(page(await doc()),page(expected)),label,10000);
  const pause=async()=>{await delay(230);await b.stable();};
  const trace=()=>b.js('r144Input');
  const key=(char,code=char,mods=0)=>b.key(char,code,mods);
  async function shot(label,{registered=true,semantics=false}={}) {
    await pause();
    const png=await b.shot(), bytes=Buffer.from(png,'base64'), image=screenPng(png);
    assert.deepEqual([image.width,image.height],view.slice(0,2).map(v=>v*dpr));
    if(label) {
      await writeFile(join(folder,label+'.png'),bytes);
      r.frames[label]={sha256:sha(bytes)};
      if(semantics)r.frames[label].rows=(await snapshot()).filter(n=>shown.includes(n.name)||n.name===modal||n.id===2000);
    }
    if(registered) {
      const point=register(image,origin);
      if(label)r.frames[label].origin=point;
      return {image,origin:point};
    }
    return {image};
  }
  async function closeLayers(){
    if((await find(4000)).box[0]>0)await click(3010);
    await until(async()=>(await lookup(4000))?.box[0]===0,'sidebar folded');
  }
  async function showLayers(){
    if((await find(4000)).box[0]===0)await click(3010);
    await pause();
    if(!(await lookup(1000)))await click(1011);
  }
  async function selectChildren(ids) {
    await showLayers();
    if(!(await lookup('ECHO 144','treeitem'))) {
      await click('R144 Frame','treeitem');
      await key('ArrowRight');
    }
    await click('ECHO 144','treeitem');
    if(ids.includes(vector))await click('R144 Vector','treeitem',mod);
    await selection(ids);
    await closeLayers();
  }
  async function position(refit=false) {
    await closeLayers();
    if(refit) {
      await pause();
      await key('!','Digit1',8);
      await pause();
    }
    await key('0','Digit0',mod);
    await until(async()=>(await lookup(43510))?.name==='100%','100% canvas zoom');
    const first=await until(async()=>firstMark((await shot(null,{registered:false})).image),
      'first registration mark before actual pan',8000);
    const offset=cropOrigin.map((v,i)=>v-first[i]/dpr);
    const from=[Math.min(view[0]-96,466),220].map((v,i)=>v+Math.max(0,60-v-offset[i]));
    const to=from.map((v,i)=>v+offset[i]);
    await b.move(from);
    await b.down(from,{button:'middle',buttons:4});
    await b.move(to,{button:'middle',buttons:4});
    await b.up(to,{button:'middle'});
    const settled=await shot(null);
    origin=settled.origin;
    assert(origin.every((v,i)=>Math.abs(v-cropOrigin[i]*dpr)<=2),'both marks at the visible target');
  }
  async function selectFrame() {
    const p=[16,136].map((v,i)=>v+origin[i]/dpr);
    await b.click(p);
    if(bound)await selection([frame]);
    else await find(badge,'button');
  }
  async function gallery(onlyEffects=true) {
    await click(42100,'button');
    await click('Shaders','tab');
    if(onlyEffects)await click('Textures','button');
    await find(modal,'dialog');
    await pause();
  }
  const closed=()=>until(async()=>!(await lookup(modal,'dialog')),'Goodies dismissed');
  const openFile=async()=>chooser(b,async()=>{
    await click('File menu','button');
    await click(/^Open File\b/i,'menuitem');
  },r.savedPath);
  async function save(path,expected) {
    saving=true;
    const first=b.events.length;
    try {
      await click('File menu','button');
      await click('Save','menuitem');
      const entry=await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+submit),'actual managed Save');
      assert.equal(entry.params.response.status,200);
      await until(()=>b.events.some(e=>e.method==='Network.loadingFinished'
        &&e.params.requestId===entry.params.requestId),'Save completed');
      const request=b.events.slice(first).find(e=>e.method==='Network.requestWillBeSent'
        &&e.params.requestId===entry.params.requestId);
      assert.equal(request?.params.request.method,'POST');
      const bytes=await readFile(path);
      assert.deepEqual(page(JSON.parse(bytes)),page(expected));
      await writeFile(r.savedPath,bytes);
      return {status:entry.params.response.status,sha256:sha(bytes)};
    } finally {saving=false;}
  }
  async function saveAs(expected) {
    const download=join(folder,'cold-download');
    await mkdir(download);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:download});
    await click('File menu','button');
    await click(/^Save As\b(?!.*Template)/i,'menuitem');
    const name=await until(async()=>(await readdir(download)).find(f=>/\.(?:op|pen)$/i.test(f)),
      'actual cold document download',10000);
    const bytes=await readFile(join(download,name));
    assert.deepEqual(page(JSON.parse(bytes)),page(expected));
    return {name,sha256:sha(bytes)};
  }
  return {lookup,find,click,key,mod,snapshot,trace,shot,doc,waitDoc,selection,selectFrame,selectChildren,showLayers,
    position,gallery,closed,openFile,save,saveAs,pause,network:()=>gate.result().delivered};
}

function changedMenu(a,z,box){
  let n=0;
  const [x,y,w,h]=box.map(v=>Math.round(v*dpr));
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++){
    if(z.pixel(i,j).some((v,k)=>Math.abs(v-a.pixel(i,j)[k])>12))n++;
  }
  return n;
}

async function verify(lane,view) {
  const folder=join(out,lane);
  await mkdir(folder);
  const r={view,mode,artifacts,fixture:await digest(source),frames:{},savedPath:join(folder,'saved.op')};
  let before,baseline,expected;
  try {
    await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
      const s=await session(base,b,view,folder,r,true);
      const photo=(tag,extra)=>s.shot(tag,extra);
      const png=tag=>photo(tag,{registered:false,semantics:true});
      r.phase='mount 100% witness';
      await s.position();
      await s.selectFrame();
      before=await s.doc();
      assert.equal(node(before,frame).effects.length,1);
      assert.equal(node(before,text).fill[0].color.toLowerCase(),'#000000');
      baseline=await photo('01-baseline');
      const observe=async(tag,kind)=>{
        const sampled=await photo(tag,{semantics:true});
        const stats=paintDiff(baseline.image,sampled.image,baseline.origin,sampled.origin);
        r.frames[tag].paint=stats;
        verifyPaint(stats,kind);
      };
      await s.gallery();
      if(mode==='r142') {
        r.phase='R142 ASCII absent';
        for(const label of [preview,example,effect])assert.equal(await s.lookup(label,'button'),undefined);
        await png('02-r142-gallery');
        await s.key('Escape');
        await s.closed();
        await s.selection([frame]);
        await s.waitDoc(before,'R142 gallery did not write');
        await observe('03-r142-escape','unchanged');
      } else {
        r.phase='candidate hover, leave, keyboard Escape';
        const tile=(await s.find(preview,'button')).box;
        const idle=await png('02-idle');
        assert.equal(await s.lookup(effect,'button'),undefined);
        await b.move([tile[0]+tile[2]*0.5,tile[1]+9]);
        const row=await s.find(effect,'button'), use=await s.find(example,'button');
        const panel=(await s.find(modal,'dialog')).box;
        const hover=await png('03-hover');
        r.stack={tile,panel,example:use.box,apply:row.box,metrics:layout(panel,tile,use.box,row.box)};
        r.stack.paintChange=changedMenu(idle.image,hover.image,row.box);
        assert(r.stack.paintChange>300,'painted hover affordance, not just semantic nodes');
        await b.move(center(row.box));
        const hot=await png('04-hover-row');
        assert(changedMenu(hover.image,hot.image,row.box)>200,'painted pointer row highlight');
        await b.move([panel[0]+28,panel[1]+26]);
        const leave=await png('05-leave');
        assert.equal(await s.lookup(effect,'button'),undefined);
        assert.equal(changedMenu(idle.image,leave.image,row.box),0,'no painted menu on leave');
        for(let i=0;i<4;i++)await s.key('Tab');
        await s.find(effect,'button');
        const keyboard=await png('06-keyboard');
        assert(changedMenu(hover.image,keyboard.image,row.box)>200,'keyboard focus paints the row');
        await s.key('Escape');
        await s.closed();
        await s.selection([frame]);
        await s.waitDoc(before,'Escape retained exact document');
        await s.key('z','KeyZ',s.mod);
        await s.pause();
        await s.waitDoc(before,'Escape did not leave an Undo write');
        await observe('07-escape','unchanged');

        r.phase='trusted effect press';
        await s.gallery();
        const eligible=(await s.find(preview,'button')).box;
        await b.move([eligible[0]+eligible[2]*0.5,eligible[1]+9]);
        const start=(await s.trace()).length;
        const clicked=await s.click(effect,'button');
        await s.closed();
        expected=applied(before,[frame],'effect');
        await s.waitDoc(expected,'only the selected Frame effect stack appended');
        await s.selection([frame]);
        const press=(await s.trace()).slice(start).find(e=>e.kind==='pointerdown');
        assert(press?.tag==='CANVAS'&&press.at.every((v,i)=>Math.abs(v-clicked[i])<0.02));
        r.effect={clicked,press,frame:node(await s.doc(),frame)};
        await observe('08-parent-effect','effect');

        r.phase='actual focused Inspector row';
        await s.click(badge,'button');
        await until(async()=>(await s.lookup(badge,'button'))?.expanded==='true','real scoped active effect row');
        await s.find(2000);
        await s.selection([frame]);
        await photo('09-effect-row',{semantics:true});
        await s.key('Escape');
        await until(async()=>(await s.lookup(badge,'button'))?.expanded==='false','Escape only dismisses the effect focus');
        await s.selection([frame]);
        await s.waitDoc(expected,'badge and Escape did not edit');
        await s.selectChildren([text]);
        await photo('10-child-retained',{semantics:true});
        await s.waitDoc(expected,'child remains independently selected and editable');
        await s.selectFrame();
        await s.key('z','KeyZ',s.mod);
        await s.waitDoc(before,'one Undo restores complete page');
        await s.selection([frame]);
        await observe('11-undo','unchanged');
        await s.key('Z','KeyZ',s.mod|8);
        await s.waitDoc(expected,'one Redo restores the effect');
        await s.selection([frame]);
        await observe('12-redo','effect');
        r.phase='bound Save';
        r.save=await s.save(file,expected);
        await s.key('z','KeyZ',s.mod);
        await s.waitDoc(before,'Undo restores baseline for independent controls');
      }

      r.phase='direct Fill control';
      await s.gallery(false);
      await s.click(fill,'button');
      await s.closed();
      await s.selection([frame]);
      await s.waitDoc(applied(before,[frame],'fill'),'direct fill changes Fill only');
      await observe('13-frame-fill','fill');
      await s.key('z','KeyZ',s.mod);
      await s.waitDoc(before,'one Undo restores unchanged Fill control');
      if(mode==='candidate') {
        r.phase='mixed support and Text-only';
        await s.selectChildren([text,vector]);
        await s.gallery();
        const mixed=(await s.find(preview,'button')).box;
        await b.move([mixed[0]+mixed[2]*0.5,mixed[1]+9]);
        await s.find(example,'button');
        assert.equal(await s.lookup(effect,'button'),undefined);
        await png('14-mixed-no-effect');
        await s.key('Escape');
        await s.closed();
        await s.selection([text,vector]);
        await s.waitDoc(before,'mixed selection is untouched');
        await s.gallery(false);
        await s.click(fill,'button');
        await s.closed();
        await s.waitDoc(applied(before,[text,vector],'fill'),'existing mixed shape and glyph Add Fill is intact');
        await s.key('z','KeyZ',s.mod);
        await s.waitDoc(before,'mixed Fill restores in one Undo');
        await s.selectChildren([text]);
        await s.gallery();
        const single=(await s.find(preview,'button')).box;
        await b.move([single[0]+single[2]*0.5,single[1]+9]);
        await s.click(effect,'button');
        await s.closed();
        await s.selection([text]);
        await s.waitDoc(applied(before,[text],'effect'),'effect belongs to Text, not to Fill or parent');
        await observe('15-text-effect','text');
        await s.key('z','KeyZ',s.mod);
        await s.waitDoc(before,'one Undo restores Text exactly');

        r.phase='trusted ASCII example insertion';
        await s.gallery();
        const tile=(await s.find(preview,'button')).box;
        await b.move([tile[0]+tile[2]*0.5,tile[1]+9]);
        await s.click(example,'button');
        await s.closed();
        const placed=await until(async()=>{
          const actual=await s.doc();
          const item=page(actual).children.find(n=>n.name==='ASCII — Shader Example');
          return item&&{actual,item};
        },'actual authored ASCII example');
        assert.deepEqual([placed.item.width,placed.item.height],[512,288]);
        assert.equal(placed.item.children.length,3);
        assert.deepEqual(placed.item.effects,[{type:'shader',preset:'ascii'}]);
        await s.selection([placed.item.id]);
        const without=structuredClone(placed.actual);
        page(without).children=page(without).children.filter(n=>n.id!==placed.item.id);
        assert.deepEqual(without,before,'the example does not rewrite the previously selected layer');
        await png('15b-ascii-example');
        await s.key('z','KeyZ',s.mod);
        await s.waitDoc(before,'one Undo removes the example');
        r.example={id:placed.item.id,undo:true};
      }
      r.warmInput=await s.trace();
      r.routes=s.network();
    }),source);
    if(mode==='candidate')await withDaemon(pkg,false,(base,unrelated)=>withChrome(async b=>{
      r.phase='cold File Open';
      assert.equal(await digest(r.savedPath),r.save.sha256);
      const s=await session(base,b,view,folder,r,false);
      await s.showLayers();
      await s.find('R144 Cold Landing','treeitem');
      const initialHash=await digest(unrelated);
      const eventsBefore=b.events.length;
      r.coldPicker=await s.openFile();
      const unbind=await until(()=>b.events.slice(eventsBefore).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/unbind'),'opened document unbinds the previous file');
      assert.equal(unbind.params.response.status,200);
      await s.find('R144 Frame','treeitem');
      assert.equal(await s.lookup('R144 Cold Landing','treeitem'),undefined);
      r.coldOpened={unbind:unbind.params.response.status,layer:'R144 Frame'};
      try {
        await s.position(true);
      } catch(error) {
        await s.shot('cold-camera-failure',{registered:false});
        r.coldCamera=(await s.snapshot()).filter(n=>n.id===43510||n.id===4000||n.role==='treeitem');
        r.coldRoutes=s.network();
        throw error;
      }
      await s.selectFrame();
      const cold=await s.shot('16-cold-open',{semantics:true});
      r.frames['16-cold-open'].paint=paintDiff(baseline.image,cold.image,baseline.origin,cold.origin);
      verifyPaint(r.frames['16-cold-open'].paint,'effect');
      r.coldSaveAs=await s.saveAs(expected);
      assert.equal(r.coldSaveAs.sha256,r.save.sha256,'the cold save preserves exact authored bytes');
      assert.equal(await digest(unrelated),initialHash,'cold Open does not change the prior bound file');
      r.coldInput=await s.trace();
      r.coldRoutes=s.network();
    }),landing);
    r.phase='complete';
  } catch(error) {
    r.error=error.message;
    throw error;
  } finally {
    await writeJson(join(folder,'receipt.json'),r);
  }
}
for(const [lane,view] of [['wide',[1298,1029,dpr]],['narrow',[760,760,dpr]]])
  if(width==='both'||width===lane)await verify(lane,view);
