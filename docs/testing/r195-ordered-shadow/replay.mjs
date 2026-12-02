// Compare actual ordered shader output against already verified ordinary shadows.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,readFile,readdir,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [output,bundleArg,serverArg,desktopArg,kind='candidate'] = process.argv.slice(2);
assert(output&&bundleArg&&serverArg&&desktopArg&&['candidate','control'].includes(kind),
  'Usage: node replay.mjs OUTPUT BUNDLE SERVER DESKTOP [candidate|control]');
const out=resolve(output), [bundle,server,desktop] = await Promise.all([bundleArg,serverArg,desktopArg].map(path=>realpath(path)));
await mkdir(out,{recursive:true});
process.env.OPENPENCIL_REPLAY_DAEMON=server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const dpr=2, columns=[58,230], modes=['multiply','screen','linear_dodge'];
const offset=68, marker=[255,2,202];
const rect=(id,x,y,width,height,fill,extra={})=>({type:'rectangle',id,name:id,x,y,width,height,fill,...extra});
const prior=`uniform shader object; half4 main(float2 p) {
  half a = object.eval(p).a; return half4(0.2*a, (128.0/255.0)*a, (85.0/255.0)*a, a); }`;
const children=[rect('reference-marker',18,12,12,12,'#FF02CA')];
for (const [row,blendMode] of modes.entries()) {
  const y=44+row*74;
  for (const [lane,x] of columns.entries()) {
    const shadow={type:'shadow',offsetX:offset,offsetY:0,blur:0,spread:0,color:'#D65C9EA6',blendMode};
    const ordered={type:'shader',sksl:prior,uniforms:{object:{source:'object'}}};
    const key=`${blendMode}-${lane}`;
    children.push(rect(key,x,y,45,28,lane?'#338055':'#BD3E70',{effects:lane?[shadow]:[ordered,shadow]}));
    children.push(rect(key+'-underlay-a',x+offset-7,y-6,28,40,'#75B98E'));
    children.push(rect(key+'-underlay-b',x+offset+21,y-6,30,40,'#7A83C9'));
  }
}
const fixture=join(out,'ordered-and-direct.op');
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'r195',name:'Ordered shader stacks',children:[
  {type:'frame',id:'paired-ordered-shadows',name:'Ordered and direct shadows',x:0,y:0,
    width:393,height:252,layout:'none',fill:'#EFF1F5',children},
]}]},null,2)+'\n');
const receipt={kind,dpr,wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),fixture:await hashFile(fixture),web:{}};

function registered(png) {
  const image=screenPng(png);
  const at=(x,y)=>Array.from(image.pixel(x,y));
  const matches=(x,y)=>at(x,y).every((c,i)=>c===marker[i]);
  for (let y=0;y<image.height-dpr*12;y++) for (let x=0;x<image.width-dpr*12;x++) {
    if (matches(x,y)&&matches(x+dpr*12-1,y)&&matches(x,y+dpr*12-1)) {
      return {at,origin:[x-18*dpr,y-12*dpr],imageSize:[image.width,image.height]};
    }
  }
  return null;
}

const probes=[['shader color',10,11],['gap',57,10],['first backdrop',offset+11,12],
  ['second backdrop',offset+32,14],['beyond shadow',offset+48,12],['above shadow',offset+10,-3]];
function sample({at,origin,imageSize}) {
  const read=(x,y)=>at(origin[0]+x*dpr,origin[1]+y*dpr);
  const results = modes.map((mode,i)=>{
    const top=44+i*74;
    const points=probes.map(([name,dx,dy])=>{
      const [ordered,direct]=columns.map(x=>read(x+dx,top+dy));
      const delta=Math.max(...ordered.map((byte,c)=>Math.abs(byte-direct[c])));
      if (kind==='candidate' || !name.includes('backdrop')) assert(delta<=2,`${mode} ${name}: ${ordered} vs ${direct}`);
      if (name==='shader color') assert(ordered.every((v,c)=>Math.abs(v-[51,128,85][c])<=1),
        'real source shader recolored the object instead of being skipped');
      return {name,ordered,direct,delta};
    });
    const maxDelta=Math.max(...points.map(p=>p.delta));
    if(kind==='control') assert(maxDelta>=12,`${mode} control must visibly ignore the shadow blend`);
    return {mode,maxDelta,points};
  });
  return {origin,imageSize,results};
}

for(const viewport of [[1298,900],[820,760]]) {
  await withDaemon(bundle,false,async (base,file)=>withChrome(async b=>{
    await b.size(...viewport,dpr);
    const gate=await guardNetwork(b,localBoot(base));
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const wasm=base+'/pkg/op_host_web_bg.wasm';
    await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===wasm
      &&e.params.response.status===200),'served CanvasKit bundle',16000);
    assert.equal(sha(Buffer.from(await (await fetch(wasm)).arrayBuffer())),receipt.wasm);
    assert.equal(await hashFile(file),receipt.fixture);
    const response=await get(base,'/api/mcp/document');
    assert.equal(response.document.pages[0].children[0].id,'paired-ordered-shadows');
    const png=await until(async()=>{
      await b.stable();
      const png=await b.shot();
      return registered(png)&&png;
    },'registered shader stack witness at 100%',15000);
    const path=join(out,`web-${viewport[0]}.png`);
    await writeFile(path,Buffer.from(png,'base64'));
    receipt.web[viewport[0]]={viewport,...sample(registered(png)),image:await hashFile(path)};
    assert(gate.result().delivered.every(([,origin])=>origin===base));
  }),fixture);
}

if(kind==='candidate') {
  const folder=join(out,'native');
  await mkdir(folder,{recursive:true});
  const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
  const args=['--render-shots',fixture,folder,String(dpr)];
  const result=spawnSync(sandbox??desktop,sandbox?['-p','(version 1)(allow default)(deny network*)',desktop,...args]:args,{
    encoding:'utf8',timeout:45000,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:join(out,'native-profile'),
      OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},stdio:['ignore','ignore','pipe'],
  });
  assert(!result.error&&!result.signal&&result.status===0,result.stderr);
  const files=(await readdir(folder)).filter(f=>f.endsWith('.png'));
  assert.equal(files.length,1);
  const path=join(folder,files[0]);
  const image=registered((await readFile(path)).toString('base64'));
  assert(image,'native exact marker at 2x');
  receipt.native={...sample(image),image:await hashFile(path),desktop:await hashFile(desktop)};
}
await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
