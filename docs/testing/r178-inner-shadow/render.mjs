// Compare the real CanvasKit editor and native Skia on one authored rectangle.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir, readFile, readdir, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [output, bundleArg, serverArg, desktopArg, mode, dprArg] = process.argv.slice(2);
assert(output && bundleArg && serverArg && desktopArg && ['baseline','candidate','scale-aware','blend'].includes(mode),
  'Usage: node render.mjs OUTPUT WEB_PACKAGE DAEMON DESKTOP baseline|candidate|scale-aware|blend [1|2]');
const out = resolve(output);
const [bundle, server, desktop] = await Promise.all([bundleArg,serverArg,desktopArg].map(path=>realpath(path)));
process.env.OPENPENCIL_REPLAY_DAEMON = server;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out, {recursive:true});
const dpr = Number(dprArg ?? 2), width = 232, height = 200;
assert([1, 2].includes(dpr), 'device pixel ratio must be 1 or 2');
const shadow = {type:'shadow', inner:true, offsetX:0, offsetY:4, blur:4, spread:0, color:'#00000040'};
const blendStages = {normal:'normal',multiply:'multiply',screen:'screen','linear-burn':'linear_burn','linear-dodge':'linear_dodge'};
const stages = mode==='blend' ? [['before',null],...Object.entries(blendStages)] : [['before',false],['inset',true]];
const title = 'Inner shadow rectangle';
const target = (stage) => ({type:'rectangle', id:'inset', name:title,
  x:32,y:24,width,height, fill:[{type:'solid',color:'#CCCCCC'}],
  ...(stage ? {effects:[mode==='blend' ? {...shadow,offsetX:6,offsetY:13,blur:8,color:'#E23F74A6',blendMode:stage} : shadow]} : {})});
const fixture = (hasShadow) => ({version:'1.0.0',pages:[{id:'page',name:'Inner Shadow',children:[{
  type:'frame',id:'inset-witness',name:'Inset witness',x:0,y:0,width:296,height:248,
  layout:'none',children:[target(hasShadow)],
}]}]});
const paths = {};
for (const [label,value] of stages) {
  paths[label] = join(out,label+'.op');
  await writeFile(paths[label], JSON.stringify(fixture(value), null, 2)+'\n');
}
const report = {mode, dpr, wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),
  desktop:await hashFile(desktop), fixtures:Object.fromEntries(await Promise.all(
    stages.map(async ([n]) => [n,await hashFile(paths[n])]))), web:{}, native:null};
const reference = JSON.parse(await readFile(new URL(dpr===1?'reference-dpr1.json':'reference.json',import.meta.url),'utf8'));
const referencePng = await readFile(new URL(dpr===1?'pen-after-dpr1.png':'pen-after.png',import.meta.url));
assert.equal(reference.view[2],dpr);
assert.equal(sha(referencePng),reference.screenshot);
const referenceImage = screenPng(referencePng.toString('base64'));
const rows = [2,3,4,5,6,8,10,14];
report.pen = {zoom:'100%', profile:rows.map(y => ({
  y, color:rgb(referenceImage,(reference.rect[0][0]+80)*dpr,(reference.rect[0][1]+y)*dpr),
}))};
const blendDepth = [1,3,6,9,12,15,20,25,40,100,198];
if (mode==='blend') {
  assert.equal(dpr,2,'blend reference was sampled at 2x');
  const {steps,ok} = JSON.parse(await readFile(new URL('pen-linear-blends.json',import.meta.url),'utf8'));
  assert(ok,'passing actual Pen blend reference');
  report.pen.blends = Object.fromEntries(Object.keys(blendStages).map(name => {
    const receipt = steps.find(s=>s.name===(name==='normal'?'custom-normal':`set-${name}`));
    assert(receipt, name);
    return [name,receipt.ramp.slice(0,blendDepth.length)];
  }));
}

function rgb(image,x,y) {
  return [...image.pixel(Math.round(x),Math.round(y))].slice(0,3);
}
function rgba(image,x,y) {
  return [...rgb(image,x,y),image.alpha(x,y)];
}

// Find the unselected flat #CCC rectangle rather than a UI overlay or a
// DOM bounding box. Register only against the no-effect scene.
function bounds(image, ratioTolerance=0.03) {
  const grey = (x,y) => {
    const p = image.pixel(x,y);
    return p[0] === 204 && p[1] === 204 && p[2] === 204 && image.alpha(x,y)===255;
  };
  let best;
  for (let y=0;y<image.height;y+=3) {
    let left = -1;
    for (let x=0;x<=image.width;x++) {
      const yes = x<image.width && grey(x,y);
      if (yes && left<0) left=x;
      if (!yes && left>=0) {
        if (!best || (x-left)>best.w) best = {x:left,y,w:x-left};
        left=-1;
      }
    }
  }
  if (!best || best.w < 90) return null;
  const x = best.x+Math.floor(best.w/2);
  let top=best.y, bottom=best.y;
  while(top>0 && grey(x,top-1)) top--;
  while(bottom+1<image.height && grey(x,bottom+1)) bottom++;
  const h = bottom+1-top;
  if (h<90 || Math.abs(best.w/h - width/height)>ratioTolerance) return null;
  return {x:best.x,y:top,w:best.w,h};
}

function sample(image, b, x, y) {
  return rgb(image,b.x+x*b.w/width,b.y+y*b.h/height);
}
function compareFootprint(before,effect,b) {
  assert.equal(effect.width,before.width);
  assert.equal(effect.height,before.height);
  assert.deepEqual([b.w,b.h],[width*dpr,height*dpr],'register at the reference 100% zoom');
  for (const [x,y] of [[80,60],[80,-6],[-6,80],[width+6,80],[80,height+6]]) {
    assert.deepEqual(sample(effect,b,x,y),sample(before,b,x,y),
      `center and all exterior probes unchanged (${x},${y})`);
  }
  const pad=12;
  assert(b.x>=pad && b.y>=pad && b.x+b.w+pad<before.width && b.y+b.h+pad<before.height,
    'leave a measurable exterior witness around all sides');
  let exteriorPixels=0;
  for (let y=b.y-pad;y<b.y+b.h+pad;y++) {
    for (let x=b.x-pad;x<b.x+b.w+pad;x++) {
      if (x>=b.x-1 && x<=b.x+b.w && y>=b.y-1 && y<=b.y+b.h) continue;
      assert.deepEqual(rgba(effect,x,y),rgba(before,x,y),`unaltered exterior ${x},${y}`);
      exteriorPixels++;
    }
  }
  assert.deepEqual(sample(effect,b,80,60),[204,204,204]);
  return exteriorPixels;
}

function compare(before,effect,b) {
  const exteriorPixels = compareFootprint(before,effect,b);
  const scan = [0,1,2,3,4,5,6,8,10,14].map(y => ({y, before:sample(before,b,80,y)[0],
    after:sample(effect,b,80,y)[0]}));
  assert.equal(scan.find(s=>s.y===3).before,204);
  const change = scan.find(s=>s.y===3).before-scan.find(s=>s.y===3).after;
  if (mode!=='baseline') {
    assert(change>=15,`visible inset shading, got change=${change}`);
    assert.equal(scan.at(-1).before,scan.at(-1).after,'far interior remains unchanged');
  } else assert.equal(change,0,'the known pre-fix missing rectangle effect');
  const penEdgeMaxDelta = Math.max(...report.pen.profile.map(({y,color}) =>
    Math.abs(sample(effect,b,80,y)[0]-color[0])));
  if (mode!=='baseline') {
    const tolerance=mode==='scale-aware'?2:10;
    assert(penEdgeMaxDelta<=tolerance,`reference edge delta ${penEdgeMaxDelta} exceeds ${tolerance}`);
  }
  return {bounds:b, effectiveZoom:b.w/(width*dpr), edgeChange:change, profile:scan,
    exteriorPixels, penEdgeMaxDelta};
}

function rgbDelta(left,right) {
  return Math.max(...left.flatMap((pixel,i)=>pixel.map((byte,c)=>Math.abs(byte-right[i][c]))));
}

function compareBlends(images,b) {
  const modes = Object.fromEntries(Object.keys(blendStages).map(name=>{
    const image = images[name];
    const exteriorPixels = compareFootprint(images.before,image,b);
    const pixels = blendDepth.map(y=>sample(image,b,80,y));
    const penMaxDelta = rgbDelta(pixels,report.pen.blends[name]);
    assert(penMaxDelta<=6,`${name} max Pen delta ${penMaxDelta}: ${JSON.stringify(pixels)}`);
    return [name,{pixels,edgeRgb:pixels[1],exteriorPixels,penMaxDelta}];
  }));
  assert.deepEqual(modes['linear-burn'].pixels,modes.multiply.pixels,'Pen shadow burn uses the Multiply output');
  assert(modes['linear-dodge'].edgeRgb[1]>modes.screen.edgeRgb[1]+15,'additive light differs from Screen');
  return {bounds:b,depthCssPx:blendDepth,modes};
}

async function web(file,view,dest,ratioTolerance) {
  let painted;
  await withDaemon(bundle,false,async (base,copy) => {
    await withChrome(async b => {
      await b.size(...view,dpr);
      await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
      const gate = await guardNetwork(b,localBoot(base));
      await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
      const path = base+'/pkg/op_host_web_bg.wasm';
      await until(() => b.events.some(e=>e.method==='Network.responseReceived' &&
        e.params.response.url===path && e.params.response.status===200),'actual CanvasKit package',15000);
      assert.equal(sha(Buffer.from(await (await fetch(path)).arrayBuffer())),report.wasm);
      const d = await get(base,'/api/mcp/document');
      assert.equal(d.document.pages[0].children[0].children[0].id,'inset');
      assert.equal(await hashFile(copy),await hashFile(file));
      await until(() => b.js('document.querySelectorAll("[data-op-a11y-id]").length > 8'),'mounted editor',15000);
      const shot = await until(async () => {
        await b.stable();
        const data = await b.shot();
        if (bounds(screenPng(data),ratioTolerance)) return data;
      },'painted authored rectangle',12000);
      painted = screenPng(shot);
      assert.deepEqual([painted.width,painted.height],view.map(v=>v*dpr));
      await writeFile(dest,Buffer.from(shot,'base64'));
      assert(gate.result().delivered.every(([,origin])=>origin===base));
    });
  },file);
  assert(painted,'painted output from the completed browser callback');
  return painted;
}

for (const view of [[1280,900],[820,760]]) {
  const lane = join(out,String(view[0]));
  await mkdir(lane,{recursive:true});
  const images = {};
  for (const [label] of stages) {
    images[label] = await web(paths[label],view,join(lane,label+'.png'),label==='before'?0.03:0.15);
  }
  const baseline = bounds(images.before);
  report.web[view[0]] = mode==='blend' ? compareBlends(images,baseline) : compare(images.before,images.inset,baseline);
}

const profile = join(out,'native-profile');
await mkdir(profile,{recursive:true});
const sandbox = process.platform==='darwin' && existsSync('/usr/bin/sandbox-exec')
  ? '/usr/bin/sandbox-exec' : null;
const native = {};
for (const [label] of stages) {
  const dir = join(out,'native-'+label);
  await mkdir(dir,{recursive:true});
  const args = ['--render-shots',paths[label],dir,String(dpr)];
  const result = spawnSync(sandbox??desktop,sandbox?[
    '-p','(version 1)(allow default)(deny network*)',desktop,...args,
  ]:args,{encoding:'utf8',timeout:45000,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,
    OPENPENCIL_RENDER_MARGIN:'32',OPENPENCIL_RENDER_NO_FETCH:'1'},stdio:['ignore','ignore','pipe']});
  assert(!result.error && !result.signal && result.status===0,result.stderr);
  const files = (await readdir(dir)).filter(f=>f.endsWith('.png'));
  assert.equal(files.length,1,`one actual frame PNG in ${dir}`);
  native[label] = screenPng((await readFile(join(dir,files[0]))).toString('base64'));
}
const n = bounds(native.before);
assert(n && n.w===width*dpr && n.h===height*dpr,'register exact native rectangle');
report.native = mode==='blend' ? compareBlends(native,n) : compare(native.before,native.inset,n);
for (const lane of Object.values(report.web)) {
  if (mode==='blend') {
    for (const [name,rendered] of Object.entries(lane.modes)) {
      rendered.nativeMaxDelta = rgbDelta(rendered.pixels,report.native.modes[name].pixels);
      assert(rendered.nativeMaxDelta<=2,`${name} Web/native RGB delta ${rendered.nativeMaxDelta}`);
    }
    continue;
  }
  const maxDelta = Math.max(...lane.profile.map(({after}, index) =>
    Math.abs(after-report.native.profile[index].after)));
  // Scaled Skia masks can round their final 8-bit coverage a level apart
  // on Chrome's GPU surface and a native software snapshot.
  assert(maxDelta <= (mode==='scale-aware'?1:0),`Web/native edge delta ${maxDelta}`);
  lane.edgeMaxDeltaFromNative = maxDelta;
}
await writeFile(join(out,'render-receipt.json'),JSON.stringify(report,null,2)+'\n');
