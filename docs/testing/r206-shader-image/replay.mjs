// Exercise the shipped CanvasKit editor with a disposable authored file and PNG.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, readFile, realpath, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork, localBoot } from '../r118-model-picker/network.mjs';

const [outArg, bundleArg, daemonArg, desktopArg] = process.argv.slice(2);
assert(outArg && bundleArg && daemonArg, 'Usage: node replay.mjs OUTPUT EXISTING_BUNDLE EXISTING_SERVER [EXISTING_DESKTOP]');
const out = resolve(outArg), bundle = await realpath(bundleArg);
process.env.OPENPENCIL_REPLAY_DAEMON = await realpath(daemonArg);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';

const png = fileURLToPath(new URL('../../../crates/op-editor-core/tests/fixtures/shader-texture-2x2.png', import.meta.url));
const bytes = await readFile(png);
const original = '#CC3668';
const label = 'Texture witness';
const dpr = 2, fixture = join(out, 'source.op'), saved = join(out, 'saved.op');
const fragment = `#version 100
precision highp float;
/** @backdrop */
uniform sampler2D u_backdrop;
void main() { gl_FragColor = texture2D(u_backdrop, vec2(0.5, 0.5)); }
`;
const rect = (id, x, y, width, height, color, extra={}) => ({type:'rectangle', id, name:id, x, y, width, height,
  fill:[{type:'solid',color}], ...extra});
const doc = {version:'1.0.0',pages:[{id:'shader-lab',name:'Shader lab',children:[
  {type:'frame',id:'artboard',name:'Shader lab',x:0,y:0,width:380,height:245,layout:'none',
    fill:[{type:'solid',color:'#E3E5E9'}],children:[
    rect('reference-marker',24,12,12,12,'#FF02CA'),
    rect(label,57,50,151,142,original,{effects:[{type:'shader',penShader:{url:'fixture.frag',glsl:fragment}}]}),
    rect('Other layer',258,96,53,42,'#0E6B39'),
  ]},
]}]};
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify(doc));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const receipt={wasm:sha(await readFile(join(bundle,'op_host_web_bg.wasm'))),lanes:[]};

function elements() {
  return [...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e=>({
    id:e.dataset.opA11yId, parent:e.parentElement?.dataset.opA11yId,
    box:e.dataset.opBounds.split(',').map(Number), label:e.getAttribute('aria-label'),
    role:e.getAttribute('role'), expanded:e.getAttribute('aria-expanded'), pressed:e.getAttribute('aria-pressed'),
    disabled:e.disabled||e.getAttribute('aria-disabled')==='true',
  })).filter(e=>e.box.length===4&&e.box[2]>e.box[0]&&e.box[3]>e.box[1]);
}

const center = ([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const extent = ([x,y,r,b])=>[r-x,b-y];
const named = (role,label)=>e=>e.role===role&&e.label===label;
const near = (a,b,tolerance=2)=>a.every((n,i)=>Math.abs(n-b[i])<=tolerance);
const dialog = named('dialog','Shader');

function registration(shot) {
  const png = screenPng(shot);
  const isMark = (x,y)=>near([...png.pixel(x,y)],[255,2,202],0);
  for(let y=0;y<png.height-12*dpr;y++)for(let x=0;x<png.width-12*dpr;x++){
    if(isMark(x,y)&&isMark(x+12*dpr-1,y)&&isMark(x,y+12*dpr-1))return [x/dpr,y/dpr];
  }
  return null;
}

async function placeWitness(b, width, height) {
  const from = await until(async()=>registration(await b.shot()),'100% fixture marker');
  const target=[70,156], delta=target.map((v,i)=>v-from[i]);
  const ranges=[[88,width-249],[70,height-74]];
  const steps=Math.max(1,...delta.map((v,i)=>Math.ceil(Math.abs(v)/(ranges[i][1]-ranges[i][0]-24))));
  const move=delta.map(v=>v/steps);
  const start=ranges.map(([lo,hi],i)=>(Math.max(lo,lo-move[i])+Math.min(hi,hi-move[i]))/2);
  const finish=start.map((v,i)=>v+move[i]);
  for(let i=0;i<steps;i++){
    await b.move(start);
    await b.down(start,{button:'middle',buttons:4});
    await b.move(finish,{button:'middle',buttons:4});
    await b.up(finish,{button:'middle'});
    await b.stable();
  }
  return until(async()=>{
    const point=registration(await b.shot());
    return point&&near(point,target)&&point;
  },'canvas clear of Shader card');
}

async function lane(view, cold=false) {
  await withDaemon(bundle,false,async(base,file,scratch)=>withChrome(async b=>{
    const [width,height]=view;
    await b.size(width,height,dpr);
    await b.cdp('DOM.enable');
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const boot=localBoot(base);
    const network=await guardNetwork(b,(u,m,t)=>boot(u,m,t)||u.origin===base&&m==='POST'&&
      ['/api/mcp/document','/api/file/save'].includes(u.pathname));
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
    const list=()=>b.js(`(${elements})()`);
    const lookup=async pred=>{
      const snapshot=await list();
      return snapshot.find(e=>pred(e,snapshot));
    };
    const find=async(pred,name)=>{
      try {return await until(()=>lookup(pred),name,13000);}
      catch(error){
        await writeFile(join(out,`${width}-failed-ax.json`),JSON.stringify({name,controls:await list()},null,2)+'\n');
        await writeFile(join(out,`${width}-failed.png`),Buffer.from(await b.shot(),'base64'));
        throw error;
      }
    };
    const click=e=>b.click(center(e.box));
    const chooserEvents=offset=>b.events.slice(offset).filter(e=>e.method==='Page.fileChooserOpened');
    const restore=async()=>{
      const panel=await find(e=>e.id==='2000','Inspector');
      const [x,y]=center(panel.box);
      const row=e=>e.role==='button'&&e.label==='Shader'&&e.expanded!==null;
      if(!await lookup(dialog)){
        for(let i=0;i<7&&!await lookup(row);i++){
          await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaY:355,deltaX:0});
          await b.stable();
        }
        await click(await find(row,'Shader effect row'));
      }
      return find(dialog,'loaded Shader dialog');
    };
    const controls=async(name,role)=>{
      return find((e,snapshot)=>e.parent===snapshot.find(dialog)?.id
        &&e.label===name&&(!role||e.role===role),name);
    };
    const screenshot=async tag=>{
      await b.stable();
      const shot=await b.shot();
      await writeFile(join(out,`${width}-${tag}.png`),Buffer.from(shot,'base64'));
      return shot;
    };
    const selectedNode=async()=> (await get(base,'/api/mcp/document')).document.pages[0].children[0].children.find(n=>n.id===label);
    const sampler=async()=>{
      const node=await selectedNode();
      assert.equal(node.effects.length,1);
      assert.equal(node.effects[0].type,'shader');
      assert.equal(node.effects[0].penShader.glsl,fragment);
      return node.effects[0].uniforms?.u_backdrop;
    };
    const expect=(pred,label)=>until(async()=>pred(await sampler()),label,15000);
    const assigned=value=>typeof value==='object'&&value?.source==='image'&&value.url.startsWith('data:image/png;name=shader-texture-2x2.png;base64,');
    const pick=async path=>{
      const offset=b.events.length;
      await click(await controls('Choose image file','button'));
      const found=await until(()=>chooserEvents(offset)[0],'real Image chooser');
      const {backendNodeId,mode}=found.params;
      assert.equal(mode,'selectSingle');
      const {node}=await b.cdp('DOM.describeNode',{backendNodeId});
      const attrs=Object.fromEntries(node.attributes.flatMap((v,i,a)=>i%2?[]:[[v,a[i+1]]]));
      assert.equal(attrs.type,'file');
      assert.equal(attrs.accept,'image/*');
      assert(!Object.hasOwn(attrs,'multiple'));
      await b.cdp('DOM.setFileInputFiles',{backendNodeId,files:path?[path]:[]});
      if(!path){
        // Some CDP implementations intercept the native cancel along with the
        // picker. Deliver only its cancel event if the input is still present.
        await b.js(`document.querySelector('input[type=file][accept="image/*"]')?.dispatchEvent(new Event('cancel'))`);
      }
    };
    const inert = async (name,role)=>{
      const offset=b.events.length;
      await click(await controls(name,role));
      await b.stable();
      assert.equal(chooserEvents(offset).length,0);
    };

    await find(e=>e.id==='4000','editor mounted');
    const sidebar=await find(e=>e.id==='1022','layer sidebar');
    if ((sidebar.pressed??sidebar.expanded)!=='true') await click(sidebar);
    await click(await find(e=>e.id==='1011','Layers tab'));
    await click(await find(named('treeitem',label),'fixture layer'));
    const sidebarNow=await find(e=>e.id==='1022','sidebar toggle');
    if ((sidebarNow.pressed??sidebarNow.expanded)==='true') await click(sidebarNow);
    const [mx,my]=await placeWitness(b,width,height);
    const pixel=async()=> [...screenPng(await b.shot()).pixel((mx+86)*dpr,(my+93)*dpr)];
    await restore();

    const lane={view,cold};
    const readPreview=async()=>{
      const preview=await controls('Image preview','note');
      assert.deepEqual(extent(preview.box),[230,92]);
      const [l,t,r,h]=preview.box, y=(t+h)*dpr/2;
      return until(async()=>{
        const screen=screenPng(await b.shot());
        const left=[...screen.pixel(Math.round((l+35)*dpr),Math.round(y))];
        const right=[...screen.pixel(Math.round((r-35)*dpr),Math.round(y))];
        return !near(left,right,35)&&[left,right];
      },'decoded cover preview paints two distinct source colors',12000);
    };
    if(cold){
      assert(assigned(await sampler()));
      lane.preview=await readPreview();
      lane.canvas=await until(async()=>{
        const current=await pixel();
        return near(current,receipt.savedCanvas)&&current;
      },'cold shader rendering without a project image or network asset');
      await screenshot('cold-offline');
    }else{
      await click(await controls('Image','button'));
      const empty=await controls('No image','note');
      assert.deepEqual(extent(empty.box),[230,92]);
      assert.deepEqual(extent((await controls('Image path or URL','textbox')).box),[202,24]);
      assert.deepEqual(extent((await controls('Choose image file','button')).box),[24,24]);
      await inert('No image','note');
      await expect(v=>v==='','empty Image override');
      await click(await controls('Image path or URL','textbox'));
      await b.stable();
      await b.cdp('Input.insertText',{text:'images/missing.png'});
      await b.key('Enter');
      await expect(v=>v==='images/missing.png','committed typed image reference');
      await controls("Couldn't load image",'note');
      assert.deepEqual(extent((await controls('Image path or URL','textbox')).box),[174,24]);
      assert((await controls('Show in folder','button')).disabled);
      await inert('Show in folder','button');
      await b.key('z','KeyZ',mod);
      await expect(v=>v==='','missing path Undo');

      await pick(null);
      await expect(v=>v==='','cancel left it empty');
      // Hold only the authored PNG's genuine decode result, not the picker or
      // editor. Switching sampler modes before releasing it exercises staleness.
      await b.js(`(() => {
        const decode=createImageBitmap.bind(window);
        window.createImageBitmap=async blob=>{
          const bitmap=await decode(blob);
          if (blob.size===${bytes.length}) {
            window.createImageBitmap=decode;
            await new Promise(resolve=>window.r206Release=resolve);
          }
          return bitmap;
        };
      })()`);
      await pick(png);
      await until(()=>b.js('typeof window.r206Release==="function"'),'real pending PNG completion');
      await click(await controls('Background','button'));
      await expect(v=>v===undefined,'Background after switching modes');
      await b.js('window.r206Release()');
      await delay(200);
      assert.equal(await sampler(),undefined,'stale PNG cannot replace Background');

      await click(await controls('Image','button'));
      await expect(v=>v==='','Image after the mode switch');
      const flat=await until(async()=>{ const rgb=await pixel();return near(rgb,[204,54,104])&&rgb; },'flat untextured layer');
      await pick(png);
      await expect(assigned,'one real embedded Image texture');
      const texture=await sampler();
      assert.deepEqual(Buffer.from(texture.url.split(',')[1],'base64'),bytes);
      lane.preview=await readPreview();
      lane.canvas=await until(async()=>{const rgb=await pixel();return !near(rgb,flat,24)&&rgb;},'Image effect paints the rectangle');
      await inert('Image preview','note');
      await screenshot('image-import');

      const invalid=join(scratch,'unsupported.png');
      await writeFile(invalid,bytes.subarray(0,24));
      await pick(invalid);
      await controls("Couldn't decode image",'note');
      assert.deepEqual(await sampler(),texture,'failed replacement keeps the last working texture');
      await b.key('z','KeyZ',mod);
      await expect(v=>v==='','one Undo after the only successful import');
      await b.key('Z','KeyZ',mod|8);
      await expect(assigned,'one Redo restores the embedded texture');
      await readPreview();

      if(width===1298){
        await b.key('Escape');
        await click(await find(e=>e.id==='43540','File menu'));
        const offset=b.events.length;
        await click(await find(named('menuitem','Save'),'Save'));
        const response=await until(()=>b.events.slice(offset).find(e=>e.method==='Network.responseReceived'&&
          e.params.response.url===base+'/api/file/save'),'real Save acknowledgement');
        assert.equal(response.params.response.status,200);
        const savedBytes=await readFile(file);
        assert(savedBytes.includes(Buffer.from(texture.url)),'the tiny texture is in the canonical saved bytes');
        await writeFile(saved,savedBytes);
        receipt.saveStatus=response.params.response.status;
        receipt.saved=sha(savedBytes);
        receipt.savedCanvas=lane.canvas;
      }
    }
    const delivered=network.result().delivered;
    assert(delivered.every(([,origin])=>origin===base),'only the disposable local editor was reached');
    lane.nonlocalRequests=0;
    receipt.lanes.push(lane);
  }),cold?saved:fixture);
}

await lane([1298,900]);
await lane([820,760]);
await lane([820,760],true);
if(desktopArg){
  const desktop=await realpath(desktopArg), shots=join(out,'native');
  await mkdir(shots,{recursive:true});
  const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
  const args=['--render-shots',saved,shots,String(dpr)];
  const result=spawnSync(sandbox??desktop,sandbox?['-p','(version 1)(allow default)(deny network*)',desktop,...args]:args,{
    encoding:'utf8',timeout:60000,stdio:['ignore','ignore','pipe'],
    env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),
      OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},
  });
  assert(!result.error&&!result.signal&&result.status===0,result.stderr);
  const shot=await readFile(join(shots,'artboard.png'));
  const [x,y]=registration(shot.toString('base64'))??[];
  assert(x!==undefined&&y!==undefined,'native fixture marker');
  const canvas=[...screenPng(shot.toString('base64')).pixel((x+86)*dpr,(y+93)*dpr)];
  assert(near(canvas,receipt.savedCanvas),'same texture on the same saved pixel in native Skia');
  receipt.native={canvas,image:sha(shot),desktop:sha(await readFile(desktop)),networkDenied:!!sandbox};
}
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
