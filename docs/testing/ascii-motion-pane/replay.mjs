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
import {cropOrigin,dpr,firstMark,fixture,frame,node,page,register} from '../r144-goodies-effect/model.mjs';
import {png} from '../r149-ascii-echo-reference/png.mjs';

const [outArg,pkgArg,serverArg,choice='both']=process.argv.slice(2);
assert(outArg&&pkgArg&&serverArg&&['wide','narrow','both'].includes(choice),
  'Usage: node replay.mjs NEW_OUT WEB_PACKAGE WEB_SERVER [wide|narrow|both]');
const [out,pkg,daemon]=[resolve(outArg),await realpath(pkgArg),await realpath(serverArg)];
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const artifact=async path=>sha(await readFile(path));
const digests={daemon:await artifact(daemon),wasm:await artifact(join(pkg,'op_host_web_bg.wasm'))};
const write=(path,value)=>writeFile(path,JSON.stringify(value,null,2)+'\n');
await mkdir(out);
const source=join(out,'registered-witness.op'), landing=join(out,'landing.op');
const raw=JSON.parse(await readFile(new URL('../r144-goodies-effect-reference/witness.op',import.meta.url),'utf8'));
const witness=fixture(raw);
const active=doc=>node(doc,frame).effects[1];
const target=node(witness,frame);
target.effects.push({type:'shader',preset:'ascii_motion',uniforms:{rows:68.08}});
const reference='r153-swatches.png', imageMode='Image · '+reference;
const colours=[[244,211,61],[150,47,190],[64,23,112],[240,114,42]];
const referenceBytes=png(32,32,(x,y)=>colours[Number(x>=16)+2*Number(y>=16)]);
const stageAssets=scratch=>writeFile(join(scratch,reference),referenceBytes);
// Paint order is topmost first. Keep the authored stripes below the owner.
for(const [i,colour] of ['#098974BF','#AE395FBF'].entries())page(witness).children.push({
  type:'rectangle',id:'r153-underlay-'+i,x:target.x+15+i*147,y:target.y+5,width:147,height:274,
  fill:[{type:'solid',color:colour}],
});
// An existing project reference lets the ordinary loader resolve the PNG.
page(witness).children.push({type:'image',id:'r153-image-seed',src:reference,width:32,height:32,visible:false});
await write(source,witness);
await write(landing,{version:'1.0.0',pages:[{id:'cold',name:'Unrelated landing',children:[
  {type:'rectangle',id:'landing',name:'ASCII cold landing',width:72,height:60},
]}]});

const saveRoute='/api/file/save';
const read=new Set(['/api/mcp/document','/api/mcp/version','/api/mcp/server','/api/mcp/events',
  '/api/mcp/selection','/api/mcp/indicators','/api/collab/state']);
const sync=new Set(['/api/mcp/document','/api/mcp/selection','/api/mcp/sync-reset']);
const badge='Show ASCII Motion settings';
const close='Close ASCII Motion settings';
const pause=ms=>delay(ms??185);
function mirror(){
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    if(!(r>x&&b>y))return [];
    return [{id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),
      value:e.getAttribute('aria-description'),role:e.getAttribute('role'),
      expanded:e.getAttribute('aria-expanded'),pressed:e.getAttribute('aria-pressed'),box:[x,y,r-x,b-y]}];
  });
}

function delta(first,second) {
  const result={};
  for(const [name,rect] of Object.entries({
    paper:[12,110,76,32], glyph:[42,52,178,48], vector:[86,169,130,43],
    outside:[-48,104,25,98],
  })){
    const [x,y,w,h]=rect.map(v=>v*dpr);
    let max=0,changed=0,energy=0;
    for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++){
      const a=first.image.pixel(first.origin[0]+i,first.origin[1]+j);
      const z=second.image.pixel(second.origin[0]+i,second.origin[1]+j);
      const channels=Array.from(a.slice(0,3),(v,k)=>Math.abs(v-z[k]));
      const diff=Math.max(...channels);
      max=Math.max(max,diff);changed+=diff>3;
      energy+=channels.reduce((i,j)=>i+j,0);
    }
    result[name]={changed,max,energy,sampled:w*h};
  }
  assert.equal(result.outside.max,0,'outside registration is exact');
  return result;
}
const inside=r=>r.paper.changed+r.glyph.changed+r.vector.changed;
const energy=r=>r.paper.energy+r.glyph.energy+r.vector.energy;
const change=(doc,key,value)=>{
  const next=structuredClone(doc);
  if(key==='speed'&&value===1 || key==='keyLevel'&&value===1 || value===null)delete active(next).uniforms[key];
  else active(next).uniforms[key]=value;
  return next;
};

async function open(base,b,view,folder,r,bound) {
  const where=new URL(base);
  assert(where.hostname==='127.0.0.1'&&!/^43[1-9][0-9]$/.test(where.port));
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  let saving=false,origin;
  const gate=await guardNetwork(b,(url,method)=>url.origin===base&&(
    method==='GET'&&(read.has(url.pathname)||['/','/favicon.ico'].includes(url.pathname)
      ||['/pkg/','/canvaskit/','/assets/'].some(dir=>url.pathname.startsWith(dir)))||
    method==='POST'&&(bound?(sync.has(url.pathname)||saving&&url.pathname===saveRoute):
      ['/api/mcp/sync-reset','/api/mcp/selection','/api/file/unbind'].includes(url.pathname))));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`window.motionInput=[];
    for(const kind of ['pointerdown','keydown','input'])addEventListener(kind,e=>{
      if(e.isTrusted)motionInput.push({kind,key:e.key??null,data:e.data??null,tag:e.target.tagName});
    },true)`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const wasm=base+'/pkg/op_host_web_bg.wasm';
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
    &&e.params.response.status===200),'actual mounted package',15000);
  const served=await fetch(wasm,{cache:'no-store',redirect:'error'});
  assert(served.ok&&sha(Buffer.from(await served.arrayBuffer()))===digests.wasm,'exact package digest');
  const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
  const getNode=async id=>(await b.js(`(${mirror})()`)).find(n=>n.id===id||n.name===id);
  const find=id=>until(()=>getNode(id),'visible '+id,10000);
  const click=async id=>b.click(center((await find(id)).box));
  const key=(name,code=name,mods=0)=>b.key(name,code,mods);
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const match=async(expected,message)=>{
    const actual=await until(async()=>{const d=await doc();return same(page(d),page(expected))&&d;},message,9000);
    assert.deepEqual(page(actual),page(expected));
  };
  const selection=()=>until(async()=>same((await get(base,'/api/mcp/selection')).selectedIds,[frame]),
    'same authored layer selected',9000);
  async function photo(name,registered=true) {
    await b.stable();
    const png=await b.shot(), bytes=Buffer.from(png,'base64'), image=screenPng(png);
    assert.deepEqual([image.width,image.height],view.slice(0,2).map(v=>v*dpr));
    const point=registered?register(image,origin):null;
    if(name){
      await writeFile(join(folder,name+'.png'),bytes);
      r.frames[name]={sha256:sha(bytes),origin:point,ui:(await b.js(`(${mirror})()`))
        .filter(e=>[2000,43590,43592,43593,43594,43595,43596,43597,93000].includes(e.id))};
    }
    return {image,origin:point};
  }
  async function showLayers() {
    if((await find(4000)).box[0]===0)await click(3010);
    await pause(260);
    if(!(await getNode(1000)))await click(1011);
  }
  async function position(refit=false) {
    if((await find(4000)).box[0]>0)await click(3010);
    await until(async()=>(await getNode(4000))?.box[0]===0,'sidebar folded',9000);
    if(refit){await pause(260);await key('!','Digit1',8);await pause(260);}
    await key('0','Digit0',mod);
    await until(async()=>(await getNode(43510))?.name==='100%','100% canvas zoom');
    const first=await until(async()=>firstMark((await photo(null,false)).image),'first scratch mark',9000);
    const shift=cropOrigin.map((v,i)=>v-first[i]/dpr);
    const from=[Math.min(view[0]-96,466),220].map((v,i)=>v+Math.max(0,60-v-shift[i]));
    const to=from.map((v,i)=>v+shift[i]);
    await b.move(from);
    await b.down(from,{button:'middle',buttons:4});
    await b.move(to,{button:'middle',buttons:4});
    await b.up(to,{button:'middle'});
    await pause();
    origin=(await photo(null)).origin;
    assert(origin.every((v,i)=>Math.abs(v-cropOrigin[i]*dpr)<=2),'same CSS/device registration');
    await b.click([16,136].map((v,i)=>v+origin[i]/dpr));
    if(bound)await selection();
    await find(badge);
  }
  const value=async(name,want)=>until(async()=>(await getNode(name))?.value===want,
    name+' shows '+want,5000);
  const pressed=name=>until(async()=>(await getNode(name))?.pressed==='true',name+' is active',5000);
  const activeField=()=>b.js(`({id:document.activeElement?.id,value:document.activeElement?.value,
    selection:[document.activeElement?.selectionStart,document.activeElement?.selectionEnd]})`);
  async function pane() {
    await click(badge);
    const row=await find('Rows');
    const panel=await find(2000);
    assert.equal(panel.name,'ASCII Motion settings');
    assert.deepEqual(panel.box.slice(0,3),[view[0]-229,52,221]);
    assert.deepEqual(row.box,[view[0]-213,166,191,24]);
    assert.deepEqual((await find('Key')).box,[row.box[0],198,191,24]);
    assert.deepEqual((await find('Speed')).box,[row.box[0],230,191,24]);
    assert.deepEqual((await find('Background')).box,[view[0]-154,132,79,22]);
    assert.deepEqual((await find('Object')).box,[view[0]-73,132,51,22]);
    assert.equal((await find(badge)).expanded,'true');
  }
  async function edit(name,text,submit='Enter') {
    const row=await find(name);
    await b.click([row.box[0]+row.box[2]-18,row.box[1]+12]);
    await until(async()=>(await activeField()).id==='op-ime-input','real Inspector IME focus');
    // The hidden input buffers composition only. The painted field's Rust
    // selection is tested by replacing its entire current value below.
    if(text!==null)await b.cdp('Input.insertText',{text});
    if(text!==null)await value(name,text);
    if(submit)await key(submit);
  }
  const openFile=path=>chooser(b,async()=>{
    await click('File menu');
    const item=await until(async()=>(await b.js(`(${mirror})()`))
      .find(n=>/^Open File\b/i.test(n.name??'')&&n.role==='menuitem'),'user-facing Open File');
    await b.click(center(item.box));
  },path);
  async function save(path,dest,expected) {
    saving=true;
    const start=b.events.length;
    try {
      await click('File menu');
      await click('Save');
      const response=await until(()=>b.events.slice(start).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+saveRoute),'user-facing bound Save',10000);
      assert.equal(response.params.response.status,200);
      await until(()=>b.events.some(e=>e.method==='Network.loadingFinished'
        &&e.params.requestId===response.params.requestId),'Save completed');
      const bytes=await readFile(path);
      assert.deepEqual(page(JSON.parse(bytes)),page(expected));
      await writeFile(dest,bytes);
      return {status:200,sha256:sha(bytes),effect:active(JSON.parse(bytes))};
    } finally {saving=false;}
  }
  async function saveAs(expected) {
    const dest=join(folder,'cold-download');
    await mkdir(dest);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:dest});
    await click('File menu');
    const item=await until(async()=>(await b.js(`(${mirror})()`))
      .find(n=>/^Save As\b(?!.*Template)/i.test(n.name??'')&&n.role==='menuitem'),'user-facing Save As');
    await b.click(center(item.box));
    const name=await until(async()=>(await readdir(dest)).find(f=>/\.(?:op|pen)$/i.test(f)),
      'actual cold file download',10000);
    const bytes=await readFile(join(dest,name));
    assert.deepEqual(page(JSON.parse(bytes)),page(expected));
    return {name,sha256:sha(bytes),effect:active(JSON.parse(bytes))};
  }
  return {click,find,showLayers,position,photo,pane,edit,activeField,value,pressed,key,mod,doc,match,selection,openFile,save,saveAs,
    trace:()=>b.js('motionInput'),routes:()=>gate.result().delivered};
}

async function lane(name,view) {
  const folder=join(out,name);await mkdir(folder);
  const r={view,digests,imageSha256:sha(referenceBytes),frames:{},paint:{},phase:'bound mount'};
  const saved=join(folder,'saved.op'), savedImage=join(folder,'saved-image.op');
  let expected, expectedImage, warmModes;
  try{
    await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
      const s=await open(base,b,view,folder,r,true);
      await s.position();
      const start=await s.doc();
      assert.deepEqual(active(start),active(witness));
      r.phase='clock while idle';
      const idle1=await s.photo('01-idle');await pause(430);
      r.paint.idle=delta(idle1,await s.photo('02-idle-later'));
      assert(inside(r.paint.idle)>150,'actual canvas animation with no input');
      await s.match(start,'animation does not author time or mutate file');

      r.phase='Speed 0 remains live';
      await s.pane();await s.value('Rows','68');
      await s.pressed('Background');
      await s.edit('Rows',null);
      await s.match(start,'unchanged rounded display retains exact 68.08');
      await s.edit('Speed','0');await s.value('Speed','0.00');
      const slow=change(start,'speed',0);
      await s.match(slow,'only Speed authored');
      const background=await s.photo('03-speed-zero-background');await pause(430);
      r.paint.residual=delta(background,await s.photo('04-speed-zero-later'));
      assert(inside(r.paint.residual)>30,'Speed 0 retains real motion');

      r.phase='real Object and linked Image sources';
      const object=change(slow,'sampleInput',{source:'object'});
      await s.click('Object');await s.pressed('Object');
      await s.match(object,'Object changes only the reference binding');
      const objectPixels=await s.photo('05-object');
      r.paint.object=delta(background,objectPixels);
      assert(energy(r.paint.object)>2*energy(r.paint.residual),'Object changes more than the residual clock');
      expectedImage=change(slow,'sampleInput',{source:'image',url:reference});
      await s.click(imageMode);await s.pressed(imageMode);
      await s.match(expectedImage,'Image authors the linked project reference only');
      const imagePixels=await s.photo('06-project-image');
      r.paint.image=delta(objectPixels,imagePixels);
      assert(energy(r.paint.image)>2*energy(r.paint.residual),'the real image changes the raster');
      r.imageSave=await s.save(file,savedImage,expectedImage);
      warmModes={objectPixels,imagePixels};
      await s.key('z','KeyZ',s.mod);await s.match(object,'one Undo restores Object');
      await s.pane();await s.pressed('Object');
      await s.click('Background');await s.pressed('Background');
      await s.match(slow,'return to Background deletes only the source override');
      await s.key('z','KeyZ',s.mod);await s.match(object,'one Undo restores its Object binding');
      await s.pane();await s.click('Background');await s.match(slow,'implicit Background restored');

      r.phase='Rows 24 then Rows 112, Tab to Key';
      await s.edit('Rows','24');await s.value('Rows','24');
      const small=change(slow,'rows',24);
      await s.match(small,'Rows 24, otherwise exact authoring');
      const image24=await s.photo('07-rows-24');
      await s.edit('Rows','112','Tab');
      await s.value('Key','1.00');
      r.tab=await s.activeField();
      assert([43_593, 'op-ime-input'].some(id=>String(r.tab.id).includes(String(id))),'Tab is in the Key control');
      const dense=change(slow,'rows',112);
      await s.match(dense,'Rows 112, otherwise exact authoring');
      const image112=await s.photo('08-rows-112-tab-key');
      await b.cdp('Input.insertText',{text:'0.25'});
      await s.value('Key','0.25');
      await s.key('Escape');await s.value('Key','1.00');
      await s.match(dense,'canceled Tab-landed Key draft does not write');
      r.paint.rows=delta(image24,image112);
      assert(inside(r.paint.rows)>1000,'Rows changes composed canvas, not only field text');

      r.phase='scoped draft Escape, then pane Escape, two independent Undo steps';
      await s.edit('Rows','39',null);
      r.paint.uncommitted=delta(image112,await s.photo('09-uncommitted-39'));
      await s.match(dense,'uncommitted input changed no model field despite continuing motion');
      await s.key('Escape');await s.value('Rows','112');
      await s.match(dense,'first Escape discards draft');
      await s.photo('10-escape-draft');
      await s.key('Escape');
      await until(async()=>!(await b.js(`(${mirror})()`)).some(n=>n.name===close),'second Escape closed pane');
      await s.selection();
      await s.key('z','KeyZ',s.mod);await s.match(small,'first Undo restores Rows 24');
      await s.key('z','KeyZ',s.mod);await s.match(slow,'second Undo restores exact Rows 68.08');
      await s.pane();await s.edit('Key','0.25');
      const keyed=change(slow,'keyLevel',0.25);
      await s.match(keyed,'Key is a real typed override');
      r.paint.key=delta(background,await s.photo('11-key-025'));
      assert(energy(r.paint.key)>2*energy(r.paint.residual),'Key exceeds the residual-motion change');
      await s.key('z','KeyZ',s.mod);await s.match(slow,'one Undo restores Key');

      r.phase='exact fractional Save';
      await s.pane();await s.edit('Rows','42.75');await s.value('Rows','43');
      await s.edit('Speed','1');await s.value('Speed','1.00');
      expected=change(change(slow,'rows',42.75),'speed',1);
      await s.match(expected,'Rows fraction retained, runtime clock not serialized');
      await s.selection();
      r.saved=await s.save(file,saved,expected);
      r.boundInput=await s.trace();
      assert(r.boundInput.some(e=>e.kind==='pointerdown'&&e.tag==='CANVAS'),'trusted canvas press');
      r.boundRoutes=s.routes();
    }),source,stageAssets);
    r.phase='cold File Open';
    await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
      const s=await open(base,b,view,folder,r,false);
      await s.showLayers();
      await s.find('ASCII cold landing');
      const before=await artifact(file);
      const events=b.events.length;
      r.picker=await s.openFile(saved);
      const unbind=await until(()=>b.events.slice(events).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/unbind'),'actual Open unbinds the previous file');
      assert.equal(unbind.params.response.status,200);
      await s.find('R144 Frame');
      await s.position(true);await s.pane();await s.value('Rows','43');
      await s.pressed('Background');
      const first=await s.photo('12-cold-rows-43');await pause(430);
      r.paint.cold=delta(first,await s.photo('13-cold-motion'));
      assert(inside(r.paint.cold)>150,'cold paint still animates');
      r.coldSaved=await s.saveAs(expected);
      assert.equal(r.coldSaved.sha256,r.saved.sha256,'cold reopen preserves authored bytes');
      assert.equal(await artifact(file),before,'prior managed file is untouched');
      r.coldRoutes=s.routes();
    }),landing);
    r.phase='cold managed project binding';
    await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
      const s=await open(base,b,view,folder,r,true);
      const before=await artifact(file);
      await s.position();await s.pane();await s.pressed(imageMode);
      await s.match(expectedImage,'cold managed document resolved the authored relative Image');
      const coldImage=await s.photo('14-cold-linked-image');
      r.paint.restoredImage=delta(warmModes.imagePixels,coldImage);
      r.paint.coldVersusObject=delta(warmModes.objectPixels,coldImage);
      assert(energy(r.paint.coldVersusObject)>2*energy(r.paint.restoredImage),
        'cold resolved image matches its captured source more closely than Object');
      assert.equal(await artifact(file),before,'cold selection did not write its bound document');
      r.coldImageRoutes=s.routes();
    }),savedImage,stageAssets);
    r.phase='complete';
  } catch(error) {
    r.error=error.message;
    throw error;
  } finally {
    await write(join(folder,'receipt.json'),r);
  }
}
for(const [name,view] of [['wide',[1298,1029,dpr]],['narrow',[760,760,dpr]]])
  if(choice==='both'||choice===name)await lane(name,view);
