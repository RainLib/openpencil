// Exercise the actual Web picker on a supplied build, never a shared preview.
import assert from 'node:assert/strict';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {chooser, digest, sha} from '../r124-gradient-inspector/browser.mjs';
import {checkImport, reference} from '../r140-affine-svg-reference/check-pen-import.mjs';

const [output,pkg,server,width='760']=process.argv.slice(2);
assert(output&&pkg&&server&&['760','1100'].includes(width),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER [760|1100]');
const out=resolve(output), bundle=await realpath(pkg), daemon=await realpath(server);
const view=[Number(width),760,2], dpr=view[2];
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
await mkdir(out);
const wasm=await digest(join(bundle,'op_host_web_bg.wasm'));
const inputs=[
  ['r139','../r139-svg-linear-import/linear-geometry.svg'],
  ['isolates','../r140-affine-svg-reference/affine-isolates.svg'],
];
const receipt={view,artifacts:{wasm,daemon:await digest(daemon)},lanes:{}};
const model=async base=>(await get(base,'/api/mcp/document')).document;
const roots=doc=>doc.pages?.[0]?.children??doc.children;
const artwork=(doc,name)=>roots(doc).find(n=>n.name===name&&n.type==='frame');

const a11y=b=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
  id:e.dataset.opA11yId, name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
  bounds:e.dataset.opBounds?.split(',').map(Number)
}))`);
const control=(b,key,role)=>until(async()=>(await a11y(b)).find(e=>
  (e.id===String(key)||e.name===key)&&(!role||e.role===role)&&e.bounds?.length===4),
  String(key),14000);
async function click(b,key,role) {
  const {bounds:[l,t,r,h]}=await control(b,key,role);
  await b.click([(l+r)/2,(t+h)/2]);
}

async function boot(b,base,readyName) {
  await b.size(...view);
  const allow=localBoot(base);
  const network=await guardNetwork(b,(url,method)=>allow(url,method) ||
    url.origin===base&&method==='POST'&&['/api/mcp/document','/api/file/save'].includes(url.pathname));
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  const response=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
  assert(response.ok&&sha(Buffer.from(await response.arrayBuffer()))===wasm,'use the supplied bundle');
  await control(b,readyName,'treeitem');
  if((await control(b,4000)).bounds[0]>0)await click(b,3010);
  await until(async()=>(await control(b,4000)).bounds[0]===0,'sidebar closed');
  if((await control(b,43510)).name!=='100%') {
    await b.key('0','Digit0',(await b.js('navigator.platform.includes("Mac")'))?4:2);
    await until(async()=>(await control(b,43510)).name==='100%','actual 100% zoom');
  }
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  return network;
}

async function registered(b,dir,stage) {
  await b.move([4,92]);
  await delay(260);
  await b.stable();
  const full=await b.shot();
  await writeFile(join(dir,stage+'-full.png'),Buffer.from(full,'base64'));
  const {width,height,pixel}=screenPng(full);
  assert.deepEqual([width,height],view.slice(0,2).map(n=>n*dpr));
  let x=width,y=height,right=0,bottom=0;
  for(let v=60*dpr;v<height-12;v++)for(let u=47*dpr;u<width-12;u++) {
    const [r,g,b]=pixel(u,v);
    if(r!==21||g!==159||b!==136)continue;
    x=Math.min(x,u); y=Math.min(y,v); right=Math.max(right,u+1); bottom=Math.max(bottom,v+1);
  }
  assert.deepEqual([right-x,bottom-y],[460,276],'both authored markers must be unobscured');
  const origin=[x/dpr,y/dpr];
  const shot=await b.cdp('Page.captureScreenshot',{format:'png',
    clip:{x:origin[0],y:origin[1],width:230,height:138,scale:1}});
  const crop=Buffer.from(shot.data,'base64');
  await writeFile(join(dir,stage+'-artwork.png'),crop);
  return {origin,crop};
}

const starter=join(out,'starter.op');
await writeFile(starter,JSON.stringify({version:'1.0.0',pages:[{id:'r143-page',name:'Reference',children:[
  {type:'rectangle',id:'r143-starter',name:'R143 Starter',x:0,y:0,width:10,height:10,visible:false},
]}]}));
const blank=[110,185];
const selected=async base=>(await get(base,'/api/mcp/selection')).selectedIds;

try {
  for(const [lane,relative] of inputs) {
    const docRef=await reference(lane), name=docRef.fixture.name;
    const source=fileURLToPath(new URL(relative,import.meta.url));
    assert.equal(await digest(source),docRef.fixture.sha256,'use the measured source verbatim');
    const r=receipt.lanes[lane]={source:docRef.fixture};
    const dir=join(out,lane), saved=join(dir,'saved.op');
    await mkdir(dir);
    let mounted,savedDoc,savedFrame,opened,cold;
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const gate=await boot(b,base,'R143 Starter');
      r.chooser=await chooser(b,async()=>{
        await click(b,71000); // Primitives
        await click(b,71105,'menuitem'); // Import Image or SVG
      },source);
      for(const event of r.chooser.events)
        assert.deepEqual(event.files,[[name,'image/svg+xml',docRef.fixture.bytes]]);
      const frame=await until(async()=>artwork(await model(base),name),'editable imported frame',16000);
      r.selected=await until(async()=>{
        const ids=await selected(base);
        return ids.length===1&&ids[0]===frame.id&&ids;
      },'the picker selects its inserted frame');
      await until(async()=>!(await a11y(b)).some(e=>e.id==='71105'&&e.bounds),'Primitives menu closed');
      await b.click(blank);
      await until(async()=>(await selected(base)).length===0,'clear selection before crop');
      mounted=await registered(b,dir,'mounted');
      r.mountedOrigin=mounted.origin;
      const from=b.events.length;
      await click(b,43540); // File
      await click(b,'Save','menuitem');
      const event=await until(()=>b.events.slice(from).find(e=>e.method==='Network.responseReceived' &&
        new URL(e.params.response.url).pathname==='/api/file/save'),'real bound File > Save',14000);
      assert.equal(event.params.response.status,200);
      const bytes=await readFile(file);
      savedDoc=JSON.parse(bytes);
      savedFrame=artwork(savedDoc,name);
      assert.deepEqual(savedFrame,frame);
      await writeFile(saved,bytes);
      r.save={status:200,sha256:sha(bytes),frameId:frame.id};

      await b.click(blank);
      await b.key('z','KeyZ',(await b.js('navigator.platform.includes("Mac")'))?4:2);
      await until(async()=>!artwork(await model(base),name),'one Undo removes the whole imported frame',14000);
      assert.deepEqual(roots(await model(base)).map(n=>n.id),['r143-starter']);
      r.undo=true;
      assert(gate.result().delivered.every(([,where])=>where===base));
    }),starter);
    await withDaemon(bundle,false,base=>withChrome(async b=>{
      const gate=await boot(b,base,name);
      opened=await model(base);
      assert.deepEqual(artwork(opened,name),savedFrame,'saved frame and fills reopen unchanged');
      await b.click(blank);
      await until(async()=>(await selected(base)).length===0,'clear cold-start selection before crop');
      cold=await registered(b,dir,'cold');
      r.coldOrigin=cold.origin;
      assert(gate.result().delivered.every(([,where])=>where===base));
    }),saved);
    // Preserve the actual saved file and both captures before applying the strict oracle.
    r.mounted=checkImport(docRef,savedDoc,mounted.crop);
    r.cold=checkImport(docRef,opened,cold.crop);
    console.log(`PASS ${lane} at ${width}: trusted picker, actual Save, one Undo and cold crop vs Pen`);
  }
} catch(error) {
  receipt.failure=error.message;
  throw error;
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}
