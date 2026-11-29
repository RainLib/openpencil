// Compare the verified Tube variant through the actual editor, save and Skia.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [output,bundlePath,daemonPath,desktopPath,penWide,penCompact]=process.argv.slice(2);
assert(penCompact,'OUTPUT BUNDLE DAEMON DESKTOP PEN_WIDE_RECEIPT PEN_COMPACT_RECEIPT');
const out=resolve(output), [bundle,daemon,desktop]=await Promise.all([bundlePath,daemonPath,desktopPath].map(p=>realpath(p)));
await mkdir(out,{recursive:true});
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const origin='https://app.pen.dev', sourcePath='/goodies/shader-library/assets/tube.glsl';
const reference='shaders/tube.glsl', sourceHash='1dfb0cd0022670a6b8051ff56bb10f87b187e24b3169c40ab315484d92fe484c';
const poster='/pkg/assets/shader_gallery/tube_real_usage.jpg';
const shadow={type:'shadow',offsetX:0,offsetY:4,blur:4,spread:0,color:'#00000040'};
const marker=[255,2,202], dpr=2;
const keys=['u_hueSpread','u_hueShadow','u_thickness','u_posY','u_tilt','u_curveAmt','u_curveScale','u_curvePhase',
  'u_loopDur','u_sweepWidth','u_bloomAmt','u_flexAmt','u_focusX','u_focusY','u_focusSize','u_softness','u_glowSpill'];
const pen=await Promise.all([penWide,penCompact].map(async path=>{
  const {catalog,view,network,galleryDelta,galleryState}=JSON.parse(await readFile(path,'utf8'));
  assert(catalog?.applied&&catalog.sample==='Tube — Real usage scene'&&catalog.reference===reference);
  assert(catalog.motion.inside.changed>1000&&catalog.motion.outside.changed===0);
  assert(network.responses.some(r=>r.origin===origin&&r.path===sourcePath&&r.status===200));
  assert.equal(catalog.fields.length,18);
  const uniforms={u_key:'#'+catalog.fields[0].value.toLowerCase()+'ff',
    ...Object.fromEntries(keys.map((key,i)=>[key,Number(catalog.fields[i+1].value)]))};
  return {view,uniforms,motion:catalog.motion,apply:galleryDelta,dialog:galleryState.dialog,
    tile:galleryState.tileMedia[0],fields:catalog.fields.map(x=>x.name||'Key Color')};
}));
assert.deepEqual(pen[0].uniforms,pen[1].uniforms);
const receipt={reference,sourceHash,wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),pen,web:[]};
const rect=(id,x,y,width,height,color,extra={})=>({type:'rectangle',id,name:id,x,y,width,height,
  fill:[{type:'solid',color}],...extra});
const artboard={type:'frame',id:'artboard',name:'Tube lab',x:0,y:0,width:366,height:306,layout:'none',fill:'#E3E5E9',children:[
  rect('reference-marker',24,12,12,12,'#FF02CA'),
  rect('Tube witness',52,50,232,200,'#CC3668',{effects:[shadow]}),
  rect('Other layer',54,264,53,24,'#0E6B39'),
]};
const fixture=join(out,'tube-lab.op'),saved=join(out,'saved.op');
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'lab',name:'Tube lab',children:[artboard]}]}));

function axControls() {
  return [...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e=>({
    id:e.dataset.opA11yId, box:e.dataset.opBounds.split(',').map(Number), role:e.getAttribute('role'),
    label:e.getAttribute('aria-label'), pressed:e.getAttribute('aria-pressed'), expanded:e.getAttribute('aria-expanded'),
    value:e.getAttribute('aria-description'),
  })).filter(e=>e.box.length===4&&e.box[2]>e.box[0]&&e.box[3]>e.box[1]);
}
const named=(label,role)=>e=>e.label===label&&(!role||e.role===role);
const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
function register(base64) {
  const png=screenPng(base64);
  const same=(x,y)=>png.pixel(x,y).every((v,i)=>v===marker[i]);
  for(let y=0;y<png.height-12*dpr;y++) for(let x=0;x<png.width-12*dpr;x++) {
    if(same(x,y)&&same(x+12*dpr-1,y)&&same(x,y+12*dpr-1)) {
      return {point:[x/dpr,y/dpr],pixel:(u,v)=>png.pixel(x+(u-24)*dpr,y+(v-12)*dpr)};
    }
  }
  return null;
}
const stats=(a,b,[x0,y0,x1,y1])=>{
  let changed=0,count=0;
  for(let y=y0;y<y1;y+=2) for(let x=x0;x<x1;x+=2){
    if(a.pixel(x,y).some((v,i)=>Math.abs(v-b.pixel(x,y)[i])>2)) changed++;
    count++;
  }
  return {changed,count};
};
const inside=[80,75,237,227], outside=[53,265,103,284];
const tone=probe=>new Set(Array.from({length:100},(_,i)=>probe.pixel(90+(i%10)*13,83+Math.floor(i/10)*14).join(','))).size;
const label='Apply Shader Effect · Tube — Real usage scene';
const shaOfEffect=e=>sha(Buffer.from(e.penShader.glsl));
function checkDocument(doc,loaded) {
  const sheet=doc.pages[0].children[0];
  const [mark,witness,other]=sheet.children;
  assert.equal(mark.id,'reference-marker');
  assert.equal(witness.id,'Tube witness');
  assert.deepEqual(witness.effects[0],shadow);
  assert.deepEqual(other,artboard.children[2]);
  assert.equal(witness.effects.length,2);
  const effect=witness.effects[1];
  assert.equal(effect.type,'shader');
  if(!loaded) assert(!effect.penShader);
  else {
    assert.equal(effect.penShader.url,reference);
    assert.equal(shaOfEffect(effect),sourceHash);
    assert.deepEqual(effect.uniforms,pen[0].uniforms);
  }
}

async function lane(viewport,cold=false) {
  const result={viewport,cold};
  const name=viewport[0]+'-'+(cold?'cold-':'');
  await withDaemon(bundle,false,async(base,file)=>withChrome(async b=>{
    let sourceAllowed=false;
    const boot=localBoot(base);
    const gate=await guardNetwork(b,(u,m,t)=>boot(u,m,t)
      || (u.origin===base&&m==='POST'&&['/api/mcp/document','/api/file/save'].includes(u.pathname))
      || (sourceAllowed&&u.origin===origin&&u.pathname===sourcePath&&!u.search&&m==='GET'));
    const data=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
    assert(data.ok&&sha(Buffer.from(await data.arrayBuffer()))===receipt.wasm);
    await b.size(...viewport,dpr);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const list=()=>b.js('('+axControls+')()');
    const lookup=async pred=>(await list()).find(pred);
    const find=(pred,message)=>until(()=>lookup(pred),message,13000);
    const click=async e=>{const point=center(e.box);await b.move(point);await b.click(point);};
    const button=(label)=>find(named(label,'button'),label);
    const snap=async(label,wait=true)=>{
      if(wait)await b.stable();
      const png=await b.shot();
      await writeFile(join(out,name+label+'.png'),Buffer.from(png,'base64'));
      return register(png);
    };
    const doc=async()=>(await get(base,'/api/mcp/document')).document;
    const loaded=async flag=>until(async()=>{
      const state=await doc();
      const effects=state.pages[0].children[0].children[1].effects;
      return effects.length===2&&Boolean(effects[1].penShader?.glsl)===flag&&state;
    },flag?'Tube source committed':'Shader effect remains empty',16000);
    const align=async()=>{
      const detected=await until(async()=>register(await b.shot()),'marked artboard at 100%');
      const wanted=[65,165],delta=wanted.map((v,i)=>v-detected.point[i]);
      const range=[[100,viewport[0]-245],[86,viewport[1]-76]];
      const n=Math.max(1,...delta.map((v,i)=>Math.ceil(Math.abs(v)/(range[i][1]-range[i][0]-24))));
      const step=delta.map(v=>v/n), a=range.map(([lo,hi],i)=>(Math.max(lo,lo-step[i])+Math.min(hi,hi-step[i]))/2);
      const z=a.map((v,i)=>v+step[i]);
      for(let i=0;i<n;i++){
        await b.move(a);await b.down(a,{button:'middle',buttons:4});
        await b.move(z,{button:'middle',buttons:4});await b.up(z,{button:'middle'});await b.stable();
      }
      result.marker=await until(async()=>{
        const p=register(await b.shot())?.point;
        return p?.every((v,i)=>Math.abs(v-wanted[i])<=2)&&p;
      },'registered unobstructed stage');
    };
    const navigate=async (pred,title)=>{
      const bounds=await find(e=>e.id==='2000','inspector');
      const [x,y]=center(bounds.box);
      for(let i=0;i<7;i++){
        const found=await lookup(pred);
        if(found&&found.box[3]-found.box[1]>=12)return found;
        await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaY:340,deltaX:0});
        await b.stable();
      }
      throw Error('no reachable '+title);
    };
    const motion=async()=>{
      const a=await snap('applied');
      assert(a&&tone(a)>20,'animated Tube rather than a flat or absent shader');
      await delay(510);
      const z=await snap('later',false);
      assert(z);
      const pixels={inside:stats(a,z,inside),outside:stats(a,z,outside),tones:tone(a)};
      assert(pixels.inside.changed>100&&pixels.outside.changed===0,JSON.stringify(pixels));
      return {pixels,a};
    };
    try {
      await find(e=>e.id==='4000','mounted editor');
      const sidebar=await find(e=>e.id==='1022','sidebar');
      if((sidebar.pressed??sidebar.expanded)!=='true')await click(sidebar);
      await click(await find(e=>e.id==='1011','Layers'));
      await click(await find(named('Tube witness','treeitem'),'synthetic layer'));
      const open=await find(e=>e.id==='1022','sidebar');
      if((open.pressed??open.expanded)==='true')await click(open);
      await align();
      if(cold) {
        assert.equal(await hashFile(file),receipt.saved);
        checkDocument(await loaded(true),true);
        result.motion=(await motion()).pixels;
        const {delivered,blocked}=gate.result();
        assert([...delivered,...blocked].every(([,o,p])=>o!==origin||p!==sourcePath),'cold-open never requests the source');
        result.sourceRequests=0;
        return;
      }
      const meta=await b.js('navigator.platform.includes("Mac")?4:2');
      await click(await navigate(named('Effects +','button'),'Effects +'));
      await click(await find(e=>e.label==='Shader'&&['menuitem','button'].includes(e.role)&&e.expanded===null,'Shader'));
      checkDocument(await loaded(false),false);
      const before=await snap('empty');
      assert(before&&tone(before)===1,'empty shader keeps the flat source');
      await click(await button('Shader Gallery…'));
      await click(await button('Motion'));
      const dlg=await find(named('Goodies','dialog'),'targeted Goodies');
      const [x,y]=center(dlg.box);
      let tube=await lookup(named(label,'button'));
      for(let i=0;i<7;i++){
        if(tube&&tube.box[1]>=dlg.box[1]+108&&tube.box[3]<=dlg.box[3]-12) break;
        await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaY:390,deltaX:0});
        await b.stable();
        tube=await lookup(named(label,'button'));
      }
      assert(tube,'Tube is reachable in the Motion section');
      await b.move(center(tube.box));
      const jpeg=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.url===base+poster),
        'the lazy thumbnail is served');
      assert.equal(jpeg.params.response.status,200);
      await delay(300);
      await snap('gallery');
      assert(!gate.result().delivered.some(([,o,p])=>o===origin&&p===sourcePath),'opening/hovering the gallery does not fetch the source');
      sourceAllowed=true;
      await click(tube);
      checkDocument(await loaded(true),true);
      sourceAllowed=false;
      await until(async()=>!await lookup(named('Goodies','dialog')),'success closes Goodies');
      assert(await find(named('Shader','dialog'),'original effect card returns'));
      const request=b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.url===origin+sourcePath);
      assert.equal(request?.params.response.status,200);
      const rendered=await motion();
      result.motion=rendered.pixels;
      result.apply={inside:stats(before,rendered.a,inside),outside:stats(before,rendered.a,outside)};
      assert(result.apply.inside.changed>1000&&result.apply.outside.changed===0);
      await b.key('z','KeyZ',meta);
      checkDocument(await loaded(false),false);
      const undone=await snap('undo');
      assert.equal(stats(before,undone,inside).changed,0);
      await b.key('z','KeyZ',meta|8);
      checkDocument(await loaded(true),true);
      if(viewport[0]===1298){
        await b.key('Escape','Escape');
        await click(await find(e=>e.id==='43540','File menu'));
        const start=b.events.length;
        await click(await find(named('Save','menuitem'),'Save'));
        const savedResponse=await until(()=>b.events.slice(start).find(e=>e.method==='Network.responseReceived'
          &&e.params.response.url===base+'/api/file/save'),'real Save acknowledgement');
        assert.equal(savedResponse.params.response.status,200);
        const bytes=await readFile(file);
        checkDocument(JSON.parse(bytes),true);
        await writeFile(saved,bytes);
        receipt.saveStatus=200;
        receipt.saved=sha(bytes);
      }
      result.sourceRequests=gate.result().delivered.filter(([,o,p])=>o===origin&&p===sourcePath).length;
      assert.equal(result.sourceRequests,1);
    } catch(error){
      await snap('failed',false);
      await writeFile(join(out,name+'failed.json'),JSON.stringify({message:error.message,list:await list(),network:gate.result()},null,2));
      throw error;
    }
  }),cold?saved:fixture);
  receipt.web.push(result);
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}

await lane([1298,900]);
await lane([820,760]);
await lane([820,760],true);
const shots=join(out,'native');
await mkdir(shots,{recursive:true});
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const render=(fixture,path)=>spawnSync(sandbox??desktop,[
  ...(sandbox?['-p','(version 1)(allow default)(deny network*)',desktop]:[]),
  '--render-shots',fixture,path,String(dpr),
],{encoding:'utf8',timeout:60000,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),
  OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},stdio:['ignore','ignore','pipe']});
await mkdir(join(shots,'flat'),{recursive:true});
for(const [input,path] of [[saved,shots],[fixture,join(shots,'flat')]]){
  const run=render(input,path);assert(!run.error&&!run.signal&&run.status===0,run.stderr);
}
const nativePath=join(shots,'artboard.png');
const frame=register((await readFile(nativePath)).toString('base64'));
const flat=register((await readFile(join(shots,'flat','artboard.png'))).toString('base64'));
assert(frame&&flat);
const native={inside:stats(frame,flat,inside),outside:stats(frame,flat,outside),tones:tone(frame)};
assert(native.inside.changed>1000&&native.outside.changed===0&&native.tones>20);
receipt.native={...native,desktop:await hashFile(desktop),image:await hashFile(nativePath)};
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
console.log(JSON.stringify(receipt));
