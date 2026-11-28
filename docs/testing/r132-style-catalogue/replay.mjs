// Observe the published package through real pointer, text and file input.
// Only loopback document/static GETs may leave the disposable browser.
import assert from 'node:assert/strict';
import { mkdir, readFile, realpath, readdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { repo, withDaemon } from '../r60-slides-rail/harness.mjs';
import { center, chooser, digest, op, sha, verifiedWasm } from '../r124-gradient-inspector/browser.mjs';

const [outArg, bundleArg, binaryArg, mode = 'candidate'] = process.argv.slice(2);
assert(outArg && bundleArg && binaryArg && ['candidate','embedded-control'].includes(mode),
  'Usage: node replay.mjs OUT PACKAGE WEB_SERVER [candidate|embedded-control]');
const out = resolve(outArg), bundle = await realpath(bundleArg), binary = await realpath(binaryArg);
process.env.OPENPENCIL_REPLAY_DAEMON = binary;
const artifacts = { wasm:await digest(join(bundle,'op_host_web_bg.wasm')), server:await digest(binary) };
const route = '/pkg/assets/style-guides-v1.json';
const view = [1100,760,2];
const firstPage = { id:'arcade-neon-dark', swatch:[250,97,142] };
const builtIn = { id:'developer-terminal-dark', swatch:[86,156,214] };
const local = { id:'r132-swatch-fixture', swatch:[225,127,60] };
const markdown = `---
name: R132 Swatch Fixture
---

## Overview

A distinctive sunset orange on blue ink.

## Tokens — Colors

| Name | Value | Token | Role |
| --- | --- | --- | --- |
| Ink | #15243D | --color-ink | Primary page background |
| Sunset | #E17F3C | --color-sunset | Primary accent |
`;

if (mode === 'candidate') {
  assert.notEqual(artifacts.wasm,verifiedWasm,'use the R132 integration build');
  const bytes = await readFile(join(bundle,route.slice('/pkg/'.length)));
  const [version,count,guides] = JSON.parse(bytes);
  const source = join(repo,'crates/op-ai-skills/skills/style-guides');
  const names = (await readdir(source)).filter(n=>n.endsWith('.md')).sort();
  assert.equal(version,1);
  assert.equal(count,names.length);
  assert.deepEqual(guides.map(([name])=>name),names);
  for (const [name,body] of guides) assert.deepEqual(Buffer.from(body),await readFile(join(source,name)),name);
  artifacts.catalogue = { version,count,bytes:bytes.length,sha256:sha(bytes) };
} else {
  assert.equal(artifacts.wasm,verifiedWasm,'use the verified R122 embedded control');
}

function ui() {
  const nodes = [...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b] = e.dataset.opBounds?.split(',').map(Number) ?? [];
    return {id:Number(e.dataset.opA11yId), role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
      selected:e.getAttribute('aria-selected')==='true', box:x===undefined?null:[x,y,r-x,b-y]};
  });
  const get = id=>nodes.find(n=>n.id===id)?.box??null;
  return { canvas:get(4000), chat:get(7000), trigger:get(42100), dialog:get(42101), gallery:get(42103),
    tabs:nodes.filter(n=>n.role==='tab'), close:get(42104),
    fileMenu:!!get(43540),
    ready:!!get(43540)&&nodes.some(n=>n.role==='treeitem'&&n.label==='gradient-target'),
    focus:document.activeElement.tagName };
}

// Read a contiguous run, not a single color sample. The same guide's
// grid/receipt/detail bands have different shapes and different regions.
function swatch(base64,rgb,[x,y,w,h],minW,minH) {
  const {width,height,pixel} = screenPng(base64), dpr = view[2];
  const left=Math.max(0,Math.ceil(x)), right=Math.min(width/dpr,Math.floor(x+w));
  const top=Math.max(0,Math.ceil(y)), bottom=Math.min(height/dpr,Math.floor(y+h));
  let rows=0, first, span;
  for (let cy=top;cy<bottom;cy++) {
    let start=left, run;
    for (let cx=left;cx<=right;cx++) {
      const good=cx<right&&pixel(cx*dpr,cy*dpr).every((v,i)=>Math.abs(v-rgb[i])<=1);
      if (!good) {
        if (cx-start>=minW) {run=[start,cx];break;}
        start=cx+1;
      }
    }
    if (!run) {rows=0;continue;}
    if (!rows || run[0]>=span[1] || run[1]<=span[0]) {first=cy;span=run;rows=0;}
    else span=[Math.max(span[0],run[0]),Math.min(span[1],run[1])];
    rows++;
    if (rows>=minH&&span[1]-span[0]>=minW) return [span[0],first,span[1]-span[0],rows];
  }
  return null;
}

async function network(b,base) {
  const requests=[], blocked=[], errors=[], responses=new Map(), loaded=new Set();
  let staticGets=0;
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Network.responseReceived',({requestId,response})=>responses.set(requestId,response.status));
  b.listen('Network.loadingFinished',({requestId})=>loaded.add(requestId));
  b.listen('Fetch.requestPaused',({requestId,networkId,request,resourceType})=>{
    const url=new URL(request.url);
    const allowed=url.origin===base&&request.method==='GET'&&(
      url.pathname==='/'&&resourceType==='Document'||url.pathname==='/favicon.ico'||
      ['/pkg/','/canvaskit/','/assets/'].some(p=>url.pathname.startsWith(p)));
    if (allowed&&url.pathname===route) {
      requests.push({requestId,networkId,url:url.href,resourceType});
      return; // Each network fault or release is decided by an explicit test step.
    }
    if (allowed) staticGets++;
    else blocked.push([request.method,url.origin,url.pathname]);
    void b.cdp(allowed?'Fetch.continueRequest':'Fetch.failRequest',
      allowed?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(e=>errors.push(e.message));
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  const release=async(index,unavailable=false)=>{
    const {requestId,networkId,url,resourceType}=requests[index];
    assert.equal(url,base+route,'same-origin route with no credentials or tenant parameters');
    assert.equal(resourceType,'XHR');
    if (unavailable) {
      await b.cdp('Fetch.fulfillRequest',{requestId,responseCode:503,
        responseHeaders:[{name:'Cache-Control',value:'no-store'}],body:Buffer.from('test outage').toString('base64')});
    } else await b.cdp('Fetch.continueRequest',{requestId});
    await until(()=>loaded.has(networkId),'catalogue response completed');
    assert.equal(responses.get(networkId),unavailable?503:200);
    requests[index].status=responses.get(networkId);
    if (!unavailable) {
      const r=await b.cdp('Network.getResponseBody',{requestId:networkId});
      const body=Buffer.from(r.body,r.base64Encoded?'base64':'utf8');
      assert.equal(sha(body),artifacts.catalogue.sha256,'browser received the exact staged bytes');
      requests[index].sha256=sha(body);
    }
  };
  return {requests,release,receipt:()=>{
    assert.deepEqual(errors,[]);
    return {catalogue:requests.map(({url,resourceType,status,sha256})=>({url,resourceType,status,sha256})),
      staticGets,applicationOrProviderRequestsDelivered:0,blockedRoutes:[...new Set(blocked.map(r=>r.join(' ')))].sort()};
  }};
}

async function exercise(b,kind,base,file,scratch,dir) {
  await mkdir(dir,{recursive:true});
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const gate=await network(b,base);
  const read=()=>b.js(`(${ui})()`);
  const wait=(fn,name)=>until(async()=>fn(await read()),name,15000);
  const settled=async()=>{await delay(200);await b.stable();};
  const steps={};
  const capture=async(name,extra={})=>{
    await settled();
    const shot=await b.shot(), bytes=Buffer.from(shot,'base64');
    steps[name]={ui:await read(),requests:gate.requests.length,pngSha256:sha(bytes),...extra};
    assert.deepEqual([bytes.readUInt32BE(16),bytes.readUInt32BE(20)],view.slice(0,2).map(v=>v*view[2]));
    await writeFile(join(dir,name+'.png'),bytes);
    return shot;
  };
  const showGoodies=async()=>{
    await b.click(center(await wait(s=>s.trigger,'Goodies trigger')));
    await wait(s=>s.dialog,'Goodies dialog');
    await settled();
  };
  const tab=async label=>{
    const s=await read(), target=s.tabs.find(n=>n.label===label);
    assert(target?.box,'visible tab '+label);
    await b.click(center(target.box));
    await wait(s=>s.tabs.some(n=>n.label===label&&n.selected),label+' selected');
  };
  const closeGoodies=async()=>{
    await b.click(center((await read()).close));
    await wait(s=>s.fileMenu&&!s.dialog,'editor back after closing Goodies');
  };
  const search=async text=>{
    const [x,y,w]=(await read()).dialog;
    // Full-width search below the inline header (desktop viewport).
    assert(w>=680);
    await b.click([x+90,y+82]);
    await wait(s=>s.focus==='INPUT'||s.focus==='TEXTAREA','Styles search receives real text input');
    const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
    await b.key('a','KeyA',mod);
    if (text) await b.cdp('Input.insertText',{text});
    else await b.key('Backspace');
    await settled();
  };
  const findBand=(s,png,guide)=>swatch(png,guide.swatch,s.gallery,28,8);
  const band=async guide=>until(async()=>{
    const s=await read();
    return s.gallery&&findBand(s,await b.shot(),guide);
  },guide.id+' grid palette painted',6000);
  const pinAndInspect=async (guide,tag,autoPinned=false)=>{
    const [x,y,w,h]=await band(guide);
    if (!autoPinned) await b.click([x+w/2,y+h/2]); // Card hit, not the delete affordance.
    await b.move(center((await read()).close));
    await capture(tag+'-pinned-grid',{band:[x,y,w,h]});
    await closeGoodies();
    // Observe the receipt in the visible Agent tab. The gallery capture
    // above records the card's name, palette and summary in one view.
    if ((await read()).chat?.[3]<300) await b.click([68,78]);
    const chat=await wait(s=>s.chat?.[3]>=300&&s.chat,'full Agent composer is visible after pin');
    await capture(tag+'-composer',{chat});
    const chipBounds=await until(async()=>swatch(await b.shot(),guide.swatch,chat,6,5),guide.id+' composer receipt');
    await capture(tag+'-receipt',{chipBounds});
    const point=center(chipBounds);
    await b.move([point[0]-1,point[1]]);
    await b.stable();
    await b.move(point);
    await delay(520); // Product's 450 ms hover dwell.
    const [cx,cy,cw]=chat;
    const top=Math.max(0,cy-260);
    const detail=swatch(await b.shot(),guide.swatch,[cx,top,cw,Math.max(0,chipBounds[1]-top)],15,13);
    // The embedded browser control can show the receipt without an expanded
    // hover card in this dock. A null witness is recorded, never a pass for
    // tooltip parity. The gallery card details remain visible in both lanes.
    await capture(tag+'-hover',{chipBounds,point,expandedPalette:detail});
  };

  const fileHash=await digest(file), port=new URL(base).port;
  assert.equal(fileHash,await digest(op),'isolated copy of the fixture');
  assert(!/^431[0-6]$/.test(port),'not a shared preview port');
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  await wait(s=>s.canvas,'Home mounts');
  await capture('home');
  assert.equal(gate.requests.length,0,'no initial catalogue download');
  const opened=await chooser(b,()=>b.click([view[0]-292,28]),file);
  await wait(s=>s.ready,'local specimen opened in the editor');
  await capture('editor');
  await showGoodies();
  assert((await read()).tabs.some(n=>n.selected&&/^(Featured|Templates)$/.test(n.label)));
  await capture('templates-cold');
  assert.equal(gate.requests.length,0,'Templates and the editor do not need the style corpus');
  await tab('Styles');

  if (kind!=='embedded-control') {
    await until(()=>gate.requests.length===1,'the first real Styles action requests the archive');
    const pendingShot=await capture('styles-awaiting-response');
    assert(!findBand(await read(),pendingShot,firstPage),'built-ins wait for the actual catalogue');
    // Trusted tabs and frames work with the one XHR held. Returning to
    // Styles while Pending must not issue a second GET.
    const starter=(await read()).tabs.find(n=>/^(Featured|Templates)$/.test(n.label)).label;
    await tab(starter);
    await tab('Styles');
    assert.equal(gate.requests.length,1);
  }
  if (kind==='first-use') await gate.release(0);
  if (kind!=='failure-and-retry') {
    await capture('styles-first-page',{band:await band(firstPage)});
  }
  if (kind==='failure-and-retry'||kind==='embedded-control') {
    const fixture=join(scratch,'DESIGN.md');
    await writeFile(fixture,markdown);
    const [x,y,w,h]=(await read()).dialog;
    assert(w>=680);
    await b.click([x+w-53,y+56]); // Import style, aligned to the right control column.
    await settled();
    const boxW=Math.min(660,w-96), boxH=Math.min(480,h-96);
    const [ix,iy]=[x+(w-boxW)/2,y+(h-boxH)/2];
    steps.import={chooser:await chooser(b,()=>b.click([ix+22+74,iy+boxH-22-16]),fixture)};
    await band(local);
    await capture('import-visible');
    if (kind==='failure-and-retry') {
      await gate.release(0,true);
      const unavailable=await capture('failed-catalogue-local-still-visible');
      assert(!findBand(await read(),unavailable,firstPage),'no built-ins during the outage');
      assert.equal(gate.requests.length,1,'failure never spins on paint');
    }
    await pinAndInspect(local,'local',true); // Import pins at the moment it succeeds.
    assert.equal(gate.requests.length,kind==='embedded-control'?0:1,'local pin and details need no built-ins');
    await showGoodies();
    await tab('Styles');
    if (kind==='failure-and-retry') {
      await until(()=>gate.requests.length===2,'explicit Styles re-entry retries exactly once');
      await gate.release(1);
      await capture('recovered-with-local-and-built-in',{imported:await band(local),builtIn:await band(firstPage)});
    }
  }
  await search(builtIn.id);
  await band(builtIn);
  await capture('built-in-search-result');
  await pinAndInspect(builtIn,'built-in');
  await showGoodies();
  await tab('Styles');
  await band(builtIn);
  await capture('catalogue-reopened');
  assert.equal(gate.requests.length,{'first-use':1,'failure-and-retry':2,'embedded-control':0}[kind]);
  assert.equal(await digest(file),fileHash,'no save to even the disposable author file');
  await writeFile(join(dir,'receipt.json'),JSON.stringify({
    kind,view,port,artifacts,fileHash,opened,steps,network:gate.receipt(),
  },null,2)+'\n');
}

for (const kind of mode==='candidate'?['first-use','failure-and-retry']:[mode]) {
  await withDaemon(bundle,false,(base,file,scratch)=>
    withChrome(b=>exercise(b,kind,base,file,scratch,join(out,kind))),op);
  console.log('PASS: '+kind);
}
