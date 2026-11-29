// Load authored Pen effects through the real file daemon and native renderer.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {copyFile,mkdir,readFile,readdir,realpath,writeFile} from 'node:fs/promises';
import {existsSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [output,sourceArg,bundleArg,serverArg,desktopArg,mode] = process.argv.slice(2);
assert(output && sourceArg && bundleArg && serverArg && desktopArg, 'OUTPUT ASCII_GLSL BUNDLE SERVER DESKTOP');
const out = resolve(output);
const [source,bundle,server,desktop] = await Promise.all([sourceArg,bundleArg,serverArg,desktopArg].map(p=>realpath(p)));
const probe = fileURLToPath(new URL('./typed-probe.glsl',import.meta.url));
const expectedSource = await hashFile(source);
const expectedProbe = await hashFile(probe);
const dpr=2, marker=[255,2,202];
const rect=(id,x,y,width,height,fill)=>({type:'rectangle',id,name:id,x,y,width,height,fill});
const frame=(id,x,y,width,height,fill,children,effect)=>({
  ...rect(id,x,y,width,height,fill),type:'frame',layout:'none',children,effect,
});
const typed={type:'shader',url:'./typed-probe.glsl',uniforms:{gate:true,steps:7,scene:'pencil:object'}};
const ascii={type:'shader',url:'./ascii-echo.glsl',uniforms:{
  u_rows:34,u_paper:'#004a25ff',u_ink:'#ff5763ff',u_backdrop:'pencil:object',
}};
const missing={type:'shader',url:'./unresolved.glsl'};
const art=frame('Pen GLSL reference',0,0,443,260,'#EFF1F5',[
  frame('Typed input',60,50,150,156,'#333366',[
    rect('top-typed',0,0,150,78,'#CC2244'),
  ],typed),
  frame('ASCII Echo',238,50,164,156,'#191A25',[
    rect('Echo green',12,14,130,52,'#64C6AA'),
    rect('Echo coral',40,62,105,20,'#EA6549'),
    rect('Echo cream',8,106,142,26,'#F0D2B3'),
  ],ascii),
  frame('Unresolved stays editable',60,220,150,22,'#9D4CBB',[],missing),
  rect('reference-marker',24,12,12,12,'#FF02CA'),
]);
await mkdir(out,{recursive:true});
const fixture=join(out,'source.pen');
await writeFile(fixture,JSON.stringify({version:'2.26',children:[art]},null,2)+'\n');
await Promise.all([copyFile(source,join(out,'ascii-echo.glsl')), copyFile(probe,join(out,'typed-probe.glsl'))]);
const stage=async (dir)=>await Promise.all([copyFile(source,join(dir,'ascii-echo.glsl')),
  copyFile(probe,join(dir,'typed-probe.glsl'))]);

function registered(png) {
  const image=screenPng(png), at=(x,y)=>Array.from(image.pixel(x,y));
  const matches=(x,y)=>at(x,y).every((value,i)=>value===marker[i]);
  for (let y=0;y<image.height-12*dpr;y++) for (let x=0;x<image.width-12*dpr;x++) {
    if (matches(x,y) && matches(x+12*dpr-1,y) && matches(x,y+12*dpr-1)) {
      const origin=[x-24*dpr,y-12*dpr];
      return {pixel:(u,v)=>at(origin[0]+u*dpr,origin[1]+v*dpr),origin};
    }
  }
  return null;
}

const checkRGB=(actual,expected,label)=>{
  assert(actual.every((v,i)=>Math.abs(v-expected[i])<=2),label+': '+actual+' vs '+expected);
};
function verify(reg) {
  const {pixel,origin}=reg;
  const top=pixel(84,70), bottom=pixel(84,170), unresolved=pixel(76,228);
  checkRGB(top,[204,222,179],'named texture, flipped fragment Y and typed inputs on top');
  checkRGB(bottom,[51,59,179],'named texture, flipped fragment Y and typed inputs at bottom');
  checkRGB(unresolved,[157,76,187],'unresolved source leaves the original paint alive');
  let paper=0, altered=0;
  for(let y=52;y<204;y++) for(let x=240;x<400;x++) {
    const [r,g,b]=pixel(x,y);
    if(r<=2 && Math.abs(g-74)<=2 && Math.abs(b-37)<=2) paper++;
    if(y>192 && (r>30 || Math.abs(g-26)>15 || Math.abs(b-37)>12)) altered++;
  }
  assert(paper>1000 && altered>500, 'the downloaded original applies its authored paper and replaces the unprocessed frame');
  return {origin,top,bottom,unresolved,asciiPaperSamples:paper,asciiBottomAltered:altered};
}

function motion(before,after,rect) {
  let n=0;
  for(let y=rect[1];y<rect[3];y++) for(let x=rect[0];x<rect[2];x++) {
    const start=before.pixel(x,y), end=after.pixel(x,y);
    if(start.some((c,i)=>Math.abs(c-end[i])>2)) n++;
  }
  return n;
}

async function click(browser, selector) {
  const point=await until(()=>browser.js(`(()=>{
    const el=document.querySelector(${JSON.stringify(selector)});
    const rect=el?.dataset.opBounds?.split(',').map(Number);
    if(rect?.length!==4 || rect[2]<=rect[0] || rect[3]<=rect[1]) return false;
    return [(rect[0]+rect[2])/2,(rect[1]+rect[3])/2];
  })()`),'mounted semantic target '+selector,10000);
  await browser.click(point);
}

const bound = doc=>{
  const children=doc.children?.[0]?.children ?? doc.pages?.[0]?.children?.[0]?.children;
  const child=id=>children.find(n=>n.id===id).effects[0];
  const loaded=[child('Typed input'),child('ASCII Echo'),child('Unresolved stays editable')];
  assert.deepEqual(loaded.map(e=>e.penShader.url),[typed.url,ascii.url,missing.url]);
  assert.equal(sha(Buffer.from(loaded[0].penShader.glsl)),expectedProbe);
  assert.equal(sha(Buffer.from(loaded[1].penShader.glsl)),expectedSource);
  assert(!Object.hasOwn(loaded[2].penShader,'glsl'));
  assert.deepEqual(loaded[0].uniforms,typed.uniforms);
  assert(Math.abs(loaded[1].uniforms.u_rows-ascii.uniforms.u_rows)<0.001);
  assert.equal(loaded[1].uniforms.u_backdrop,'pencil:object');
  return loaded;
};

process.env.OPENPENCIL_REPLAY_DAEMON=server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const nativeOnly=mode==='--native-only';
const receipt={source:expectedSource,typedSource:expectedProbe,fixture:await hashFile(fixture),dpr,web:{}};
if(!nativeOnly) receipt.wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
const canonical=join(out,'portable.op');
async function replay(viewport, cold=false) {
  const dir=cold?'cold':String(viewport[0]);
  await withDaemon(bundle,false,async(base,file)=>withChrome(async b=>{
    await b.size(...viewport,dpr);
    const boot=localBoot(base);
    const gate=await guardNetwork(b,(url,method,type)=>boot(url,method,type)
      || (url.origin===base&&url.pathname==='/api/file/save'&&method==='POST'));
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const wasm=base+'/pkg/op_host_web_bg.wasm';
    await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
      &&e.params.response.status===200),'served CanvasKit bundle',20000);
    assert.equal(sha(Buffer.from(await (await fetch(wasm)).arrayBuffer())),receipt.wasm);
    const {document}=await get(base,'/api/mcp/document');
    bound(document);
    if(cold) assert.equal(await hashFile(file),receipt.save.sha);
    const before=await until(async()=>{
      const png=await b.shot();
      return registered(png)&&png;
    },'registered Pen document',20000);
    const first=registered(before), image=verify(first);
    const later=await until(async()=>{
      const png=await b.shot(), second=registered(png);
      return second&&motion(first,second,[240,52,400,204])>=75&&{png,second};
    },'original ASCII GLSL clock changes visible pixels',15000);
    const changed=motion(first,later.second,[240,52,400,204]);
    const exterior=motion(first,later.second,[236,50,238,206]) + motion(first,later.second,[402,50,404,206]);
    assert.equal(exterior,0,'animation stays inside the effect');
    const path=join(out,'web-'+dir+'.png');
    await writeFile(path,Buffer.from(later.png,'base64'));
    receipt.web[dir]={viewport,...image,asciiAnimatedSamples:changed,exteriorAnimatedSamples:exterior,image:await hashFile(path)};
    if(!cold && viewport[0]===1298) {
      // Click the application's File menu, then cold-open only its bytes.
      assert.equal(await hashFile(file),receipt.fixture);
      const old=b.events.length;
      await click(b,'[data-op-a11y-id="43540"]');
      await click(b,'[data-op-a11y-id][role="menuitem"][aria-label="Save"]');
      const response=await until(()=>b.events.slice(old).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/save'),'actual Save response');
      assert.equal(response.params.response.status,200);
      const saved=await readFile(file);
      bound(JSON.parse(saved));
      await writeFile(canonical,saved);
      receipt.save={status:200,sha:sha(saved)};
    }
    assert(gate.result().delivered.every(([,origin])=>origin===base),'no outside fetch in the editor');
  }),cold?canonical:fixture,cold?undefined:stage);
}
if(!nativeOnly) {
  await replay([1298,900]);
  await replay([820,760]);
  await replay([820,760],true);
}

const folder=join(out,'native');
await mkdir(folder,{recursive:true});
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const args=['--render-shots',fixture,folder,String(dpr)];
const result=spawnSync(sandbox??desktop,sandbox?['-p','(version 1)(allow default)(deny network*)',desktop,...args]:args,{
  encoding:'utf8',timeout:60000,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),
    OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},stdio:['ignore','ignore','pipe'],
});
assert(!result.error&&!result.signal&&result.status===0,result.stderr);
const files=(await readdir(folder)).filter(p=>p.endsWith('.png'));
assert.equal(files.length,1);
const nativeImage=join(folder,files[0]);
const reg=registered((await readFile(nativeImage)).toString('base64'));
assert(reg,'native Skia snapshot from the original .pen');
receipt.native={...verify(reg),image:await hashFile(nativeImage),desktop:await hashFile(desktop)};
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
