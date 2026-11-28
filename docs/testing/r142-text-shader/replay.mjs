import assert from 'node:assert/strict';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual} from 'node:util';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {crop,edited,locate,movingInk,stage,target} from './model.mjs';

const [dir,bundleArg,serverArg,choice='both',mode='candidate']=process.argv.slice(2);
assert(dir&&bundleArg&&serverArg&&['both','wide','narrow'].includes(choice)
  &&['candidate','control'].includes(mode),'Usage: replay.mjs NEW_OUT BUNDLE SERVER [both|wide|narrow] [candidate|control]');
const out=resolve(dir), bundle=await realpath(bundleArg), server=await realpath(serverArg);
const artifacts={wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),server:await hashFile(server)};
const previous='4dcb3bed58322c1b5182dc91338f9367a8eb40ba01f1ef2b6caef576101997b0';
assert.equal(artifacts.wasm===previous,mode==='control','predecessor must be named as a control');
const witness=fileURLToPath(new URL('./witness.op',import.meta.url)), witnessHash=await hashFile(witness);
process.env.OPENPENCIL_REPLAY_DAEMON=server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out);

const saveRoute='/api/file/save';
function a11y() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    if(!(r>x&&b>y))return [];
    return [{id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      selected:e.getAttribute('aria-selected'),bounds:[x,y,r,b]}];
  });
}

async function session(base,b,view,folder) {
  assert.equal(new URL(base).hostname,'127.0.0.1');
  const [w,,dpr]=view;
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  const wasm=base+'/pkg/op_host_web_bg.wasm';
  const response=await fetch(wasm,{cache:'no-store'});
  assert(response.ok&&sha(Buffer.from(await response.arrayBuffer()))===artifacts.wasm);
  let saving=false;
  const gate=await guardNetwork(b,(url,method)=>localBoot(base)(url,method)||
    (url.origin===base&&method==='POST'&&(url.pathname==='/api/mcp/document'||(saving&&url.pathname===saveRoute))));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.r142Input=[];
    addEventListener("pointerdown",e=>{if(e.isTrusted)r142Input.push({at:[e.clientX,e.clientY],tag:e.target.tagName})},true);
  `});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  assert.deepEqual(await until(()=>b.js('document.readyState!=="loading"&&[innerWidth,innerHeight,devicePixelRatio]'),'viewport'),view);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
    &&e.params.response.status===200),'mounted exact release Wasm',15000);
  const mod=await b.js('navigator.platform.includes("Mac")?4:2');
  const rows=()=>b.js(`(${a11y})()`);
  const lookup=async(id,role)=> (await rows()).find(n=>(n.id===id||n.name===id)&&(!role||role===n.role));
  const find=(id,role)=>until(()=>lookup(id,role),`visible ${id}`,10000);
  const click=async(id,role,modifiers=0)=>{
    const [x,y,r,bottom]=(await find(id,role)).bounds;
    const point=[(x+r)/2,(y+bottom)/2];
    await b.click(point,{modifiers});
    return point;
  };
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const noSelection=()=>until(async()=>(await selected()).length===0,'blank canvas deselects');
  const mix=async()=>until(async()=>isDeepStrictEqual((await selected()).slice().sort(),target),'both actual selected layers',8000);
  const shot=async(tag)=>{
    await b.stable();
    const png=await b.shot(), bytes=Buffer.from(png,'base64');
    if(tag)await writeFile(join(folder,tag+'.png'),bytes);
    return {image:screenPng(png),sha256:sha(bytes)};
  };
  const openLayers=async()=>{
    await find('4000');
    if(!(await lookup('1000'))) {
      if(!(await lookup('1011')))await click('3010');
      await click('1011');
    }
    await find('R142 Text Shader','treeitem');
  };
  const closeLayers=async()=>{
    if((await find('4000')).bounds[0]>0)await click('3010');
    await until(async()=>(await lookup('4000'))?.bounds[0]===0,'left sidebar folded');
  };
  const position=async()=>{
    await openLayers();
    await closeLayers();
    await b.key('0','Digit0',mod);
    await until(async()=>(await lookup('43510'))?.name==='100%','actual 100% zoom');
    const shot0=(await shot()).image;
    const start=locate(shot0,dpr,true);
    assert(start,'authored first registration square is visible');
    const delta=stage.map((v,i)=>v-start[i]/dpr);
    const p=[Math.min(w-100,450),200], q=p.map((v,i)=>v+delta[i]);
    const d=p.map((v,i)=>v+Math.max(0,60-q[i])), u=q.map((v,i)=>v+Math.max(0,60-q[i]));
    await b.move(d);
    await b.down(d,{button:'middle',buttons:4});
    await b.move(u,{button:'middle',buttons:4});
    await b.up(u,{button:'middle'});
    await b.click([stage[0]+40,stage[1]-60]);
    await noSelection();
  };
  const registered=async(tag)=>{
    const frame=await shot(tag), origin=locate(frame.image,dpr);
    assert(origin,`${tag}: both registration squares must be visible and 100%`);
    return {...frame,origin};
  };
  const choose=async(textOnly=false)=>{
    await openLayers();
    await delay(200); // Wait for the sidebar's opening motion to leave its rows stationary.
    try {
      if(!(await lookup('Shader glyphs','treeitem'))) {
        await click('R142 Text Shader','treeitem');
        await b.key('ArrowRight');
      }
      await click('Shader glyphs','treeitem');
      await until(async()=>isDeepStrictEqual(await selected(),['r142-ink']),'actual glyph selection',8000);
      if(!textOnly) {
        await click('Shader rectangle','treeitem',mod);
        await mix();
      }
    } catch(error) {
      console.log({selected:await selected(),layerRows:(await rows()).filter(row=>row.role==='treeitem'),
        inputs:await b.js('r142Input')});
      await shot('selection-debug');
      throw error;
    }
    await closeLayers();
  };
  const waitDoc=(value,label)=>until(async()=>isDeepStrictEqual(await doc(),value),label,12000);
  const fileSave=async()=>{
    const first=b.events.length;
    saving=true;
    try {
      await click('File menu','button');
      await click('Save','menuitem');
      const entry=await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+saveRoute),'actual File Save',10000);
      assert.equal(entry.params.response.status,200);
      await until(()=>b.events.some(e=>e.method==='Network.loadingFinished'
        &&e.params.requestId===entry.params.requestId),'save finished');
      return entry.params.response.status;
    } finally {saving=false;}
  };
  return {b,dpr,mod,click,lookup,find,doc,waitDoc,selected,noSelection,mix,position,registered,choose,fileSave,rows,
    network:()=>gate.result().delivered.every(([,origin])=>origin===base)};
}

async function verify(lane,view) {
  const folder=join(out,lane), saved=join(folder,'saved.op');
  await mkdir(folder);
  const record={view,artifacts,mode};
  let baseline, expected;
  try {
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const s=await session(base,b,view,folder);
      await s.position();
      baseline=await s.registered('01-baseline');
      const initial=await s.doc();
      assert(edited(initial)?.length===4);
      await s.choose();
      await s.click('42100','button');
      await s.click('Shaders','tab');
      await s.find('Goodies','dialog');
      if(mode==='control') {
        assert.equal(await s.lookup('42130','button'),undefined,'pre-text build blocks the mixed action');
        await b.key('Escape');
        assert.deepEqual(await s.doc(),initial);
        record.control='mixed layer selection stays unchanged';
        return;
      }
      const action=await s.find('42130','button');
      assert.equal(action.name,'Add Shader Fill · Iridescent Glass');
      const before=(await b.js('r142Input.length'));
      const point=await s.click('42130','button');
      const trace=await b.js(`r142Input.slice(${before})`);
      assert.deepEqual(trace.map(e=>e.at),[point.map(Math.fround)]);
      await until(async()=>!(await s.lookup('Goodies','dialog')),'gallery closes after real apply');
      await s.mix();
      expected=structuredClone(initial);
      for(const node of edited(expected))if(target.includes(node.id))
        node.fill.unshift({type:'shader',preset:'iridescent_glass'});
      await s.waitDoc(expected,'only original text and rectangle fill stacks changed');
      record.pointer={label:action.name,trace,selection:await s.selected()};
      const clear=async()=>{await b.click([stage[0]+40,stage[1]-60]);await s.noSelection();};
      await clear();
      const after=await s.registered('02-applied');
      record.live=crop(baseline.image,after.image,baseline.origin,after.origin,s.dpr);
      await delay(125);
      record.animatedInk=movingInk(baseline,after,await s.registered('02-animated'),s.dpr);
      await b.key('z','KeyZ',s.mod);
      await s.waitDoc(initial,'one Undo restores full document');
      await clear();
      const undo=await s.registered('03-undo');
      record.undo=crop(baseline.image,undo.image,baseline.origin,undo.origin,s.dpr,false);
      await b.key('Z','KeyZ',s.mod|8);
      await s.waitDoc(expected,'one Redo restores both shader fills');
      await s.choose(true);
      if(!(await s.lookup('2000')))await s.click('2010');
      const inspector=await s.find('2000');
      assert.equal(inspector.name,'Text');
      const inspectorFrame=Buffer.from(await b.shot(),'base64');
      await writeFile(join(folder,'03-text-inspector.png'),inspectorFrame);
      record.inspector={name:inspector.name,bounds:inspector.bounds,selected:await s.selected(),png:sha(inspectorFrame),
        visibleLabels:(await s.rows()).filter(e=>e.bounds[0]>=inspector.bounds[0]).map(e=>e.name).filter(Boolean)};
      if(lane==='narrow') {
        // The fixture's actual 760×760 Text inspector shows its first
        // Vec4 field 636 CSS px below the top of the Inspector. The
        // property field is a painted widget rather than a DOM textbox.
        const point=[(inspector.bounds[0]+inspector.bounds[2])/2,inspector.bounds[1]+636];
        const active=()=>b.js('({tag:document.activeElement.tagName,id:document.activeElement.id,value:document.activeElement.value})');
        await b.click(point);
        await b.stable();
        const focused=await active();
        await b.key('a','KeyA',s.mod);
        await b.cdp('Input.insertText',{text:'0.5, 0.5, 0.25, 1'});
        const entered=await active();
        await b.key('Enter');
        const paramEdit=structuredClone(expected);
        const ink=edited(paramEdit).find(n=>n.id==='r142-ink');
        ink.fill[0].uniforms={sphere:[0.5,0.5,0.25,1]};
        try {
          await s.waitDoc(paramEdit,'actual inspector writes only the text sphere uniform');
        } catch(error) {
          const current=await s.doc();
          record.parameterMismatch={point,focused,entered,selection:await s.selected(),actual:edited(current)};
          await s.registered('parameter-debug');
          throw error;
        }
        await clear();
        await b.key('z','KeyZ',s.mod);
        await s.waitDoc(expected,'one Undo restores text shader parameter only');
        record.uniformEdit={point,applied:ink.fill[0].uniforms,oneUndo:true};
      }
      const status=await s.fileSave(), bytes=await readFile(file);
      assert.deepEqual(edited(JSON.parse(bytes)),edited(expected));
      await writeFile(saved,bytes);
      record.save={status,sha256:sha(bytes)};
      assert(s.network(),'browser admitted only scratch loopback routes');
    }),witness);
    if(mode==='candidate')await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      assert.equal(await hashFile(file),record.save.sha256);
      const s=await session(base,b,view,folder);
      await s.position();
      assert.deepEqual(edited(await s.doc()),edited(expected));
      const fresh=await s.registered('04-cold');
      record.cold=crop(baseline.image,fresh.image,baseline.origin,fresh.origin,s.dpr);
      assert(s.network());
    }),saved);
  } catch(error) {
    record.error=error.message;
    throw error;
  } finally {
    await writeFile(join(folder,'receipt.json'),JSON.stringify(record,null,2)+'\n');
  }
  console.log(`PASS ${lane} ${mode}: actual Goodies action and glyph witness`);
}

for(const [lane,view] of [['wide',[1100,760,2]],['narrow',[760,760,2]]]) {
  if(choice==='both'||choice===lane)await verify(lane,view);
}
assert.equal(await hashFile(witness),witnessHash,'source design is unchanged');
