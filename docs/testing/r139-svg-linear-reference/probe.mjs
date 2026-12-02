#!/usr/bin/env node
// Measure the exact synthetic R139 fixture in separate disposable profiles.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {basename, join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';
import {center, chooser} from '../r124-gradient-inspector/browser.mjs';
import {compare} from './compare.mjs';

const fixtureSha = 'e2b55d3163b05198ddde1829adf4ced381f2b98e80ab8eb171f6976763bf6c2c';
const [fixtureArg, outArg] = process.argv.slice(2);
assert(fixtureArg && outArg, 'Usage: node probe.mjs EXACT_LINEAR_GEOMETRY_SVG OUT');
const file = await realpath(fixtureArg), out = resolve(outArg);
const bytes = await readFile(file);
const digest = content => createHash('sha256').update(content).digest('hex');
assert.equal(digest(bytes), fixtureSha, 'R139 uses the exact shared synthetic fixture');
await mkdir(out, {recursive:true});

const origin = 'https://app.pen.dev';
const view = [1100, 760, 2];
const dpr = view[2];
const publicStatic = (url, method, type) => publicPenBoot(url, method, type) ||
  (url.origin === origin && method === 'GET' &&
    /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));
const save = (dir, name, data) => writeFile(join(dir, name+'.png'), Buffer.from(data, 'base64'));
async function profile(run) {
  let result;
  await withChrome(async browser=>{result=await run(browser);});
  return result;
}

function oracleGeometry() {
  const box = r => [r.x,r.y,r.width,r.height];
  const matrix = m => [m.a,m.b,m.c,m.d,m.e,m.f];
  const coord = n => n.unitType === SVGLength.SVG_LENGTHTYPE_PERCENTAGE
    ? n.valueInSpecifiedUnits / 100 : n.value;
  const svg = document.querySelector('svg');
  return {
    viewport:box(svg.getBoundingClientRect()), viewBox:box(svg.viewBox.baseVal),
    paths:Object.fromEntries([...svg.querySelectorAll('path[id]')].map(e => [
      e.id, {local:box(e.getBBox()), screen:box(e.getBoundingClientRect()), ctm:matrix(e.getScreenCTM())},
    ])),
    gradients:Object.fromEntries([...svg.querySelectorAll('linearGradient')].filter(e=>e.id!=='stops').map(e=>[
      e.id, {href:e.getAttribute('href'), units:e.getAttribute('gradientUnits')??'objectBoundingBox',
        line:[[coord(e.x1.baseVal),coord(e.y1.baseVal)],[coord(e.x2.baseVal),coord(e.y2.baseVal)]],
        transform:matrix(e.gradientTransform.baseVal.consolidate()?.matrix??new DOMMatrix())},
    ])),
    stops:[...svg.querySelectorAll('#stops stop')].map(e=>{
      const offset=e.getAttribute('offset');
      return [parseFloat(offset)/(offset.endsWith('%')?100:1),e.getAttribute('stop-color')];
    }),
  };
}

async function chromium(svg, dir) {
  return profile(async b => {
    await b.size(260, 164, dpr);
    await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
    const html = `<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>${svg}`;
    assert(!(await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')})).errorText);
    await until(()=>b.js('!!document.querySelector("#transformed-path")').catch(()=>false),'standalone native SVG');
    assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),[260,164,dpr]);
    await b.stable();
    const geometry = await b.js('('+oracleGeometry+')()');
    const {data} = await b.cdp('Page.captureScreenshot',{format:'png',clip:{x:0,y:0,width:230,height:138,scale:1}});
    await save(dir, 'chromium-artwork', data);
    return {browser:(await b.cdp('Browser.getVersion')).product, geometry, screenshot:data};
  });
}

function witness() {
  if (location.origin !== 'https://app.pen.dev') return;
  window.r139 = {copies:[], input:[]};
  Object.defineProperty(navigator, 'clipboard', {configurable:true, value:{
    async write(items) {
      for (const item of items) {
        const types = [...item.types];
        const html = types.includes('text/html') ? await (await item.getType('text/html')).text() : null;
        r139.copies.push({types,html});
      }
    },
    async writeText() { r139.copies.push({types:['text/plain']}); },
  }});
  for (const kind of ['click','contextmenu','keydown']) addEventListener(kind,e=>{
    if(!e.isTrusted) return;
    const control=e.target.closest('button,[role=menuitem]');
    r139.input.push({kind, trusted:e.isTrusted, at:[e.clientX,e.clientY], button:e.button, key:e.key,
      label:control?.ariaLabel??control?.innerText.trim()??null});
  },true);
}

function ui() {
  const box = e => {const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]};
  const visible = e => {
    const [x,y,w,h]=box(e);
    return w>0 && h>0 && x<innerWidth && y<innerHeight && x+w>0 && y+h>0;
  };
  const all = q => [...document.querySelectorAll(q)].filter(visible);
  const label = e => e.ariaLabel || e.innerText.trim();
  const zoom = document.querySelector('button[aria-label="Zoom level"]');
  return {
    controls:all('button,[role=menuitem]').map(e=>[label(e),box(e),e.getAttribute('role')]),
    rows:all('[role=treeitem]').map(e=>[label(e),e.ariaSelected]),
    zoom:zoom?.innerText.trim(),
  };
}

// Teal viewport sentinels are the only flat pixels of this value on the
// synthetic artwork. Recover translation without assuming Pen's pan.
function markerBoxes(image) {
  const points = new Set(), {width,height,pixel} = image;
  for (let y=60*dpr; y<height-10*dpr; y++) {
    for (let x=47*dpr; x<width; x++) {
      const [r,g,b]=pixel(x,y);
      if (Math.abs(r-21)<=1 && Math.abs(g-159)<=1 && Math.abs(b-136)<=1) points.add(y*width+x);
    }
  }
  const boxes=[];
  while(points.size) {
    const first=points.values().next().value;
    const queue=[first];
    points.delete(first);
    let x0=width,y0=height,x1=0,y1=0;
    for (const index of queue) {
      const x=index%width,y=Math.floor(index/width);
      x0=Math.min(x0,x);x1=Math.max(x1,x);y0=Math.min(y0,y);y1=Math.max(y1,y);
      for(const n of [index-1,index+1,index-width,index+width]) if(points.delete(n))queue.push(n);
    }
    if(queue.length>=150) boxes.push([x0,y0,x1+1,y1+1].map(v=>v/dpr));
  }
  return boxes.sort((a,b)=>a[1]-b[1]);
}

function unpack(entry) {
  const carrier=entry.html?.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
  if (!carrier) return null;
  const parsed=JSON.parse(Buffer.from(carrier[1],'base64').toString('utf8'));
  return parsed.remoteData?.nodes??null;
}

async function pen(input, dir, receipt) {
  return profile(async b=>{
    await b.size(...view);
    const gate=await guardNetwork(b, publicStatic);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+witness+')()'});
    const read=()=>b.js('('+ui+')()');
    const control=async(name, timeout=6000)=>until(async()=>(await read()).controls.find(([label])=>label===name)?.[1], name, timeout);
    try {
      assert(!(await b.cdp('Page.navigate',{url:origin+'/'})).errorText);
      receipt.browser=(await b.cdp('Browser.getVersion')).product;
      receipt.freshSignedOut=await until(()=>b.js(`location.origin===${JSON.stringify(origin)} && /Sign In/.test(document.body?.innerText)
        && /untitled[.]pen/i.test(document.body?.innerText) && !!document.querySelector('canvas')`).catch(()=>false),
      'fresh signed-out Pen',25000);
      receipt.initialLayerCount=(await read()).rows.length;
      assert.equal(receipt.initialLayerCount,0,'the fresh guest has no document layers');
      assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
      await control('Primitives');
      await gate.freeze();
      receipt.offlineBeforeChooser=!(await b.js('navigator.onLine'));
      assert(receipt.offlineBeforeChooser);
      const sidebar=await control('Sidebar');
      if (sidebar[0]>40) {await b.click(center(sidebar));await delay(300);}
      receipt.chooser=await chooser(b,async()=>{
        await b.click(center(await control('Primitives')));
        await b.click(center(await control('Import Image or SVG…')));
      },input);
      receipt.expectedRoot=basename(input);
      for(const event of receipt.chooser.events)
        assert.deepEqual(event.files,[[receipt.expectedRoot,'image/svg+xml',bytes.length]]);
      try {
        await until(()=>b.js(`document.body.innerText.includes(${JSON.stringify(basename(input))})`),
          'named import appeared',10000);
        receipt.nameObserved=true;
      } catch(error) {receipt.nameObserved=false;receipt.nameError=error.message;}
      await delay(3800);
      await b.stable();
      receipt.notSyncedVisible=await b.js('document.body.innerText.includes("Not synced")');
      const captured=await b.shot();
      await save(dir,'pen-after-import',captured);
      receipt.importedInspector=await b.js(`(()=>{
        const name=[...document.querySelectorAll('input')].find(e=>e.value===${JSON.stringify(basename(input))});
        const card=name?.closest('[data-slot=card]');
        return card ? [...card.querySelectorAll('input')].filter(e=>e.getBoundingClientRect().width>0)
          .slice(0,8).map(e=>e.value) : null;
      })()`);
      receipt.zoom=(await read()).zoom;
      receipt.selectedMarkers=markerBoxes(screenPng(captured));
      if(receipt.selectedMarkers.length!==2) return null;
      assert.equal(receipt.zoom,'100%','measure the true 100% canvas');
      const [roughX,roughY]=receipt.selectedMarkers[0];
      // The selected frame's handles cover the marker corners.
      await b.click([roughX-32,roughY+60]);
      await delay(350);
      const selectedName=()=>b.js(`[...document.querySelectorAll('input')].some(e=>
        e.value===${JSON.stringify(basename(input))} && e.getBoundingClientRect().width>0)`);
      if(await selectedName()) {await b.key('Escape');await delay(350);}
      receipt.rootSelectionCleared=!(await selectedName());
      await b.stable();
      const full=await b.shot();
      await save(dir,'pen-neutral',full);
      receipt.markers=markerBoxes(screenPng(full));
      assert.equal(receipt.markers.length,2,'both sentinels are visible and unobscured');
      const [x,y]=receipt.markers[0];
      assert.deepEqual(receipt.markers,[[x,y,x+8,y+8],[x+222,y+130,x+230,y+138]],'markers pin one unscaled viewBox');
      receipt.artworkOrigin=[x,y];
      const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x,y,width:230,height:138,scale:1}});
      await save(dir,'pen-artwork',data);
      const copy=async(name,point)=>{
        await b.click([roughX-32,roughY+60]);
        await delay(220);
        const canvasTarget=await b.js(`!!document.elementFromPoint(${point.join(',')})?.closest('[role=application]')`);
        if(!canvasTarget)return {point, error:'Requested point did not hit the canvas surface'};
        const before=await b.js('r139.copies.length');
        await b.click(point,{button:'right'});
        const menu=await until(async()=>(await read()).controls.find(([label,,role])=>
          role==='menuitem' && /^Copy(?:\s+[⌘⌃].+)?$/.test(label)), 'true canvas Copy',4000).catch(()=>null);
        if(!menu) {await b.key('Escape');return {point, error:'Canvas Copy item not found'};}
        await save(dir,'pen-copy-'+name,await b.shot());
        await b.click(center(menu[1]));
        const entry=await until(()=>b.js(`r139.copies.slice(${before}).find(entry=>entry.html)`),
          'isolated HTML clipboard write',4000).catch(()=>b.js(`r139.copies.slice(${before}).at(-1) ?? null`));
        return entry ? {point,canvasTarget,menu:menu[0],types:entry.types,nodes:unpack(entry)}
          : {point,canvasTarget,menu:menu[0],error:'No intercepted Clipboard write'};
      };
      receipt.copies={};
      for(const [name,at] of Object.entries({outside:[57,33],diagonal:[168,37],transformed:[108,104]})) {
        receipt.copies[name]=await copy(name,[x+at[0],y+at[1]]);
      }
      return data;
    } finally {
      receipt.trusted=await b.js('window.r139?.input').catch(()=>[]);
      const {delivered,blocked}=gate.result();
      assert(delivered.every(([method,where,path,type])=>publicStatic(new URL(where+path),method,type)));
      receipt.network={publicGets:delivered.length, applicationOrProviderRequestsDelivered:0,
        pageScripts:delivered.map(([, ,path])=>path).filter(path=>/\/page-[a-f0-9]+\.js$/.test(path)),
        blocked:blocked.length, blockedOrigins:[...new Set(blocked.map(([,where])=>where))]};
    }
  });
}

// Keep short values on one line without discarding pixel or wire precision.
function compact(value, indent='') {
  const s=JSON.stringify(value);
  if(value===null || typeof value!=='object' || s.length<216) return s;
  const inner=indent+'  ', array=Array.isArray(value);
  const lines=Object.entries(value).map(([key,child])=>
    inner+(array?'':JSON.stringify(key)+': ')+compact(child,inner));
  return (array?'[':'{')+'\n'+lines.join(',\n')+'\n'+indent+(array?']':'}');
}

const receipt={fixture:{sha256:fixtureSha,bytes:bytes.length},view, pen:{}};
try {
  const browser=await chromium(bytes.toString('utf8'),out);
  receipt.chromium={browser:browser.browser,...browser.geometry};
  const artwork=await pen(file,out,receipt.pen);
  receipt.comparison=artwork ? compare(browser,receipt.pen,artwork,dpr) : null;
} finally {
  assert.equal(digest(await readFile(file)),fixtureSha,'reference file remained unchanged');
  await writeFile(join(out,'receipt.json'),compact(JSON.parse(JSON.stringify(receipt)))+'\n');
}
