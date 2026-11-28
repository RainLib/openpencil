#!/usr/bin/env node
// Real guest import and rich Copy, compared to the native SVG renderer.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {basename, join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';
import {center, chooser} from '../r124-gradient-inspector/browser.mjs';
import {compare} from '../r139-svg-linear-reference/compare.mjs';

const [prior, output] = process.argv.slice(2);
assert(prior && output, 'Usage: node probe.mjs EXACT_R139_SVG OUT');
const out=resolve(output), view=[760,760,2], dpr=view[2], size=[230,138];
const inputs = [
  ['r139',await realpath(prior),['outside','diagonal','transformed'],
    'e2b55d3163b05198ddde1829adf4ced381f2b98e80ab8eb171f6976763bf6c2c'],
  ['isolates',fileURLToPath(new URL('./affine-isolates.svg',import.meta.url)),
    ['box-gradient','box-shape','user-shape'],
    '0dce14bbbe848fe1556b2cad50239c30267e6db6b85e848ef5d85207256ba072'],
];
const origin='https://app.pen.dev';
const publicStatic=(url,method,type)=>publicPenBoot(url,method,type) ||
  (url.origin===origin && method==='GET' &&
    /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const save=(dir,name,data)=>writeFile(join(dir,name+'.png'),Buffer.from(data,'base64'));
async function profile(run) {
  let result;
  await withChrome(async b=>{result=await run(b);});
  return result;
}
async function crop(b,x,y) {
  return (await b.cdp('Page.captureScreenshot',{format:'png',
    clip:{x,y,width:size[0],height:size[1],scale:1}})).data;
}

function svgGeometry(ids) {
  const box=r=>[r.x,r.y,r.width,r.height];
  const matrix=m=>[m.a,m.b,m.c,m.d,m.e,m.f];
  const coord=n=>n.unitType===SVGLength.SVG_LENGTHTYPE_PERCENTAGE ? n.valueInSpecifiedUnits/100 : n.value;
  const transform=grad=>{
    const list=grad.gradientTransform.baseVal;
    let m=new DOMMatrix();
    for(let i=0;i<list.numberOfItems;i++)m=m.multiply(list.getItem(i).matrix);
    return matrix(m);
  };
  const stops=(e,seen=new Set())=>{
    if(!e || seen.has(e))throw Error('Missing or cyclic local paint server');
    seen.add(e);
    const own=[...e.children].filter(el=>el.localName==='stop').map(el=>{
      const offset=el.getAttribute('offset');
      return [parseFloat(offset)/(offset.endsWith('%')?100:1),el.getAttribute('stop-color')];
    });
    if(own.length)return own;
    const href=e.getAttribute('href');
    return stops(href?.startsWith('#')&&document.getElementById(href.slice(1)),seen);
  };
  const svg=document.querySelector('svg');
  const grads=ids.map(id=>document.getElementById(id));
  return {
    viewport:box(svg.getBoundingClientRect()), viewBox:box(svg.viewBox.baseVal),
    paths:Object.fromEntries(ids.map(id=>{
      const e=document.getElementById(id+'-path');
      return [id+'-path',{local:box(e.getBBox()),screen:box(e.getBoundingClientRect()),ctm:matrix(e.getScreenCTM())}];
    })),
    gradients:Object.fromEntries(grads.map(e=>[e.id,{
      href:e.getAttribute('href'), units:e.getAttribute('gradientUnits')??'objectBoundingBox',
      line:[[coord(e.x1.baseVal),coord(e.y1.baseVal)],[coord(e.x2.baseVal),coord(e.y2.baseVal)]],
      transform:transform(e), stops:stops(e),
    }])),
  };
}

async function chromium(bytes,ids,dir) {
  return profile(async b=>{
    await b.size(260,164,dpr);
    await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
    const html='<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+bytes.toString('utf8');
    assert(!(await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')})).errorText);
    await until(()=>b.js('!!document.querySelector("svg")').catch(()=>false),'standalone SVG');
    await b.stable();
    assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),[260,164,dpr]);
    const geometry=await b.js('('+svgGeometry+')('+JSON.stringify(ids)+')');
    assert.deepEqual(geometry.viewport,[0,0,...size]);
    const screenshot=await crop(b,0,0);
    await save(dir,'chromium-artwork',screenshot);
    return {browser:(await b.cdp('Browser.getVersion')).product,geometry,screenshot};
  });
}

function witness() {
  if(location.origin!=='https://app.pen.dev')return;
  window.r140={copies:[],inputs:[]};
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    async write(items) {
      for(const item of items) {
        const types=[...item.types];
        const html=types.includes('text/html') ? await (await item.getType('text/html')).text() : null;
        r140.copies.push({types,html});
      }
    },
    async writeText() {r140.copies.push({types:['text/plain']});},
  }});
  for(const type of ['click','contextmenu','keydown'])addEventListener(type,e=>{
    if(!e.isTrusted)return;
    const c=e.target.closest('button,[role=menuitem]');
    r140.inputs.push({type,trusted:e.isTrusted,at:[e.clientX,e.clientY],button:e.button,
      key:e.key,label:c?.ariaLabel??c?.innerText.trim()??null});
  },true);
}
function ui() {
  const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
  const visible=([x,y,w,h])=>w>0&&h>0&&x+w>0&&y+h>0&&x<innerWidth&&y<innerHeight;
  return {
    controls:[...document.querySelectorAll('button,[role=menuitem]')].map(e=>[
      e.ariaLabel||e.innerText.trim(),box(e),e.getAttribute('role'),
    ]).filter(([,bounds])=>visible(bounds)),
    initialLayerCount:[...document.querySelectorAll('[role=treeitem]')].filter(e=>visible(box(e))).length,
    zoom:document.querySelector('button[aria-label="Zoom level"]')?.innerText.trim(),
  };
}

// Require both exact, unoccluded 8x8 markers, using the unscaled DPR2 pixels.
function markerReader({width,height,pixel}) {
  const m=8*dpr, dx=222*dpr, dy=130*dpr;
  const is=(x,y)=>x>=0&&y>=0&&x<width&&y<height&&
    pixel(x,y).every((v,i)=>Math.abs(v-[21,159,136][i])<=1);
  const filled=(x,y)=>{
    for(let row=0;row<m;row++)for(let col=0;col<m;col++)if(!is(x+col,y+row))return false;
    return true;
  };
  return {size:[width,height],markers:(x,y)=>filled(x,y)&&filled(x+dx,y+dy), locate() {
    for(let y=52*dpr;y<height-dy-m;y++)for(let x=0;x<width-dx-m;x++)
      if(is(x,y)&&!is(x-1,y)&&!is(x,y-1)&&is(x+dx,y+dy)&&filled(x,y)&&filled(x+dx,y+dy))
        return [[x/dpr,y/dpr,8,8],[(x+dx)/dpr,(y+dy)/dpr,8,8]];
    return null;
  }};
}
function clickPoint(path,origin) {
  const [x,y,w,h]=path.local, [a,b,c,d,e,f]=path.ctm, u=x+w/2, v=y+h/2;
  return [a*u+c*v+e+origin[0],b*u+d*v+f+origin[1]].map(Math.round);
}
const carrier=html=>html?.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/)?.[1];
const canvasAt=(b,p)=>b.js(`!!document.elementFromPoint(${p.join(',')})?.closest('[role=application]')`);

async function pen(file,native,dir,receipt,expectedBytes) {
  return profile(async b=>{
    await b.size(...view);
    const gate=await guardNetwork(b,publicStatic);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+witness+')()'});
    const read=()=>b.js('('+ui+')()');
    const control=(test,label)=>until(async()=>(await read()).controls.find(test),label,5500);
    const button=name=>control(([label])=>label===name,name);
    const canvasBlank=[Math.round(view[0]*.57),243];
    try {
      assert(!(await b.cdp('Page.navigate',{url:origin+'/'})).errorText);
      receipt.browser=(await b.cdp('Browser.getVersion')).product;
      receipt.freshSignedOut=await until(()=>b.js(`location.origin===${JSON.stringify(origin)} &&
        /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText) &&
        !!document.querySelector('canvas')`).catch(()=>false),'fresh signed-out Pen',25000);
      receipt.initialLayerCount=(await read()).initialLayerCount;
      assert.equal(receipt.initialLayerCount,0);
      assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
      await button('Primitives');
      await gate.freeze();
      receipt.offlineBeforeChooser=!(await b.js('navigator.onLine'));
      assert(receipt.offlineBeforeChooser);
      const [,sidebar]=await button('Sidebar');
      if(sidebar[0]>40){await b.click(center(sidebar));await delay(350);}
      const name=basename(file);
      receipt.chooser=await chooser(b,async()=>{
        await b.click(center((await button('Primitives'))[1]));
        await b.click(center((await button('Import Image or SVG…'))[1]));
      },file);
      for(const event of receipt.chooser.events)assert.deepEqual(event.files,[[name,'image/svg+xml',expectedBytes]]);
      try {
        receipt.nameObserved=await until(()=>b.js(`document.body.innerText.includes(${JSON.stringify(name)})`),
          'named original import',9500);
      } catch(error) {receipt.nameObserved=false;receipt.nameError=error.message;}
      await delay(3800);
      await save(dir,'pen-after-import',await b.shot());
      receipt.notSyncedVisible=await b.js('document.body.innerText.includes("Not synced")');
      receipt.zoom=(await read()).zoom;
      assert(await canvasAt(b,canvasBlank),'blank deselection point belongs to the canvas');
      await b.click(canvasBlank);
      await delay(300);
      await b.stable();
      let neutral=await b.shot();
      let markers=markerReader(screenPng(neutral)).locate();
      if(!markers) {
        await b.key('Escape');
        await delay(350);
        await b.stable();
        neutral=await b.shot();
        markers=markerReader(screenPng(neutral)).locate();
      }
      await save(dir,'pen-neutral',neutral);
      receipt.markers=markers;
      if(!markers)return null;
      assert.equal(receipt.zoom,'100%');
      const [x,y]=markers[0];
      receipt.artworkOrigin=[x,y];
      receipt.cropOwnership=await Promise.all([1,69,137].flatMap(v=>[1,115,229].map(u=>canvasAt(b,[x+u,y+v]))));
      assert(receipt.cropOwnership.every(Boolean),'the whole crop grid belongs to the canvas');
      const screenshot=await crop(b,x,y);
      const decoded=markerReader(screenPng(screenshot));
      assert.deepEqual(decoded.size,size.map(n=>n*dpr));
      assert(decoded.markers(0,0),'cropping must not shift or occlude the registered device pixels');
      await save(dir,'pen-artwork',screenshot);
      receipt.copies={};
      for(const [id,path] of Object.entries(native.geometry.paths)) {
        const target=clickPoint(path,[x,y]);
        const key=id.replace(/-path$/,'');
        await b.click(canvasBlank);
        await delay(225);
        const readback={target,canvasTarget:await canvasAt(b,target)};
        receipt.copies[key]=readback;
        if(!readback.canvasTarget)continue;
        const before=await b.js('r140.copies.length');
        await b.click(target,{button:'right'});
        const menu=await control(([label,,role])=>role==='menuitem' && /^Copy(?:\s+[⌘⌃].+)?$/.test(label),
          'canvas Copy menu item').catch(()=>null);
        if(!menu){readback.error='No canvas Copy menu item';await b.key('Escape');continue;}
        readback.menu=menu[0];
        await save(dir,'pen-copy-'+key,await b.shot());
        await b.click(center(menu[1]));
        const result=await until(()=>b.js(`r140.copies.slice(${before}).find(e=>e.html)`),'rich clipboard write',4200)
          .catch(()=>b.js(`r140.copies.slice(${before}).at(-1)??null`));
        const encoded=carrier(result?.html);
        if(result)readback.types=result.types;
        if(encoded)readback.nodes=JSON.parse(Buffer.from(encoded,'base64').toString('utf8')).remoteData?.nodes;
        else readback.error='No rich Pen node carrier observed';
      }
      return screenshot;
    } finally {
      receipt.trusted=await b.js('window.r140?.inputs').catch(()=>[]);
      const {delivered,blocked}=gate.result();
      assert(delivered.every(([m,o,p,t])=>publicStatic(new URL(o+p),m,t)));
      receipt.network={publicGets:delivered.length,
        pageScripts:delivered.map(([, ,path])=>path).filter(path=>/\/page-[a-f0-9]+\.js$/.test(path)),
        blocked:blocked.length, applicationOrProviderRequestsDelivered:0};
    }
  });
}

function analyze(ids,oracle,guest,shot) {
  // Use the identical R139 device-pixel grid and two scalar projection models.
  const slots=['outside','diagonal','transformed'];
  const set=producer=>Object.fromEntries(ids.map((source,i)=>producer(source,slots[i])));
  const {paths,gradients}=oracle.geometry, stops=gradients[ids[0]].stops;
  for(const id of ids)assert.deepEqual(gradients[id].stops,stops,'one common authored palette per fixture');
  const geometry={stops, paths:set((id,label)=>[label+'-path',paths[id+'-path']]),
    gradients:set((id,label)=>[label,gradients[id]])};
  const copies=set((id,label)=>{
    const wire=guest.copies[id], node=wire?.nodes?.[0];
    return [label, (node?.rotation??0)===0 ? wire : null];
  });
  const compared=compare({...oracle,geometry},{copies},shot,dpr);
  return set((id,label)=>[id,compared[label]]);
}
function compact(value,indent='') {
  const s=JSON.stringify(value);
  if(value===null || typeof value!=='object' || s.length<216)return s;
  const array=Array.isArray(value), inner=indent+'  ';
  return (array?'[':'{')+'\n'+Object.entries(value).map(([key,child])=>
    inner+(array?'':JSON.stringify(key)+': ')+compact(child,inner)).join(',\n')+'\n'+indent+(array?']':'}');
}

for(const [lane,file,ids,expected] of inputs) {
  const bytes=await readFile(file), sha256=digest(bytes), dir=join(out,lane);
  assert.equal(sha256,expected,'use the exact recorded source for '+lane);
  await mkdir(dir,{recursive:true});
  const receipt={fixture:{name:basename(file),bytes:bytes.length,sha256},view,pen:{}};
  try {
    const oracle=await chromium(bytes,ids,dir);
    receipt.chromium={browser:oracle.browser,...oracle.geometry};
    const shot=await pen(file,oracle,dir,receipt.pen,bytes.length);
    if(!shot)throw Error('Could not register the original import with both unobscured markers');
    receipt.comparison=analyze(ids,oracle,receipt.pen,shot);
  } catch(error) {
    receipt.failure=error.message;
    process.exitCode=1;
    process.stderr.write(lane+': '+error.stack+'\n');
  } finally {
    assert.equal(digest(await readFile(file)),sha256,'the source fixture was not changed');
    await writeFile(join(dir,'receipt.json'),compact(JSON.parse(JSON.stringify(receipt)))+'\n');
  }
}
