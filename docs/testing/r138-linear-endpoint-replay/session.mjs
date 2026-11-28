// Reuse trusted Chromium, chooser and isolated daemon from the R136/R137 lanes.
import assert from 'node:assert/strict';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { center, chooser, delta, sha } from '../r124-gradient-inspector/browser.mjs';
import { get } from '../r60-slides-rail/harness.mjs';
import { guardNetwork } from '../r118-model-picker/network.mjs';
import { baseline, board, markers, witness } from './model.mjs';

const fileSave='/api/file/save';
const docRoutes=['/api/mcp/server','/api/mcp/document','/api/mcp/version',
  '/api/mcp/selection','/api/mcp/indicators','/api/mcp/events'];
const syncRoutes=['/api/mcp/document','/api/mcp/selection','/api/mcp/sync-reset'];
const viewportPin=[72,322];

function semantics() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return r>x&&b>y?[{id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),
      role:e.getAttribute('role'),checked:e.getAttribute('aria-checked'),box:[x,y,r-x,b-y]}]:[];
  });
}

function installTrace() {
  window.r138Input=[];
  for(const type of ['pointerdown','pointermove','pointerup','keydown','keyup'])
    addEventListener(type,e=>{
      if(!e.isTrusted || (type==='pointermove'&&!(e.buttons&1)))return;
      window.r138Input.push({type,tag:e.target.tagName,at:'clientX' in e?[e.clientX,e.clientY]:null,
        offset:'offsetX' in e?[e.offsetX,e.offsetY]:null,buttons:e.buttons??null,key:e.key??null,
        modifiers:Number(e.altKey)+2*Number(e.ctrlKey)+4*Number(e.metaKey)+8*Number(e.shiftKey)});
    },true);
}

function markerBox(image,color,region=[0,0,image.width,image.height]) {
  let [l,t,r,b]=[image.width,image.height,-1,-1];
  for(let y=region[1];y<region[3];y++)for(let x=region[0];x<region[2];x++){
    const p=image.pixel(x,y);
    if(p[0]!==color[0]||p[1]!==color[1]||p[2]!==color[2])continue;
    l=Math.min(l,x);t=Math.min(t,y);r=Math.max(r,x);b=Math.max(b,y);
  }
  return r>=0?[l,t,r,b]:null;
}

function markerOrigin(image,[x,y,x1,y1],color,dpr) {
  const {pixel}=image, span=6*dpr;
  function coverage(at,edge,background) {
    const rgb=pixel(...at), bg=pixel(...background);
    const contrast=color.map((n,i)=>Math.abs(n-bg[i]));
    const i=contrast.indexOf(Math.max(...contrast));
    assert(contrast[i]>0,'marker contrast');
    return edge-(rgb[i]-bg[i])/(color[i]-bg[i]);
  }
  assert([span-1,span].includes(x1-x+1)&&[span-1,span].includes(y1-y+1),'6 CSS px at the real 100% phase');
  return [x1-x+1===span?x:coverage([x-1,y+3],x,[x-2,y+3]),
    y1-y+1===span?y:coverage([x+3,y-1],y,[x+3,y-2])];
}

function register(image,dpr,near) {
  const origins=markers.map(m=>{
    const start=near?.map((v,i)=>Math.round(v+m.at[i]*dpr));
    const roi=start&&[start[0]-3,start[1]-3,start[0]+6*dpr+3,start[1]+6*dpr+3];
    const box=markerBox(image,m.rgb,roi);
    assert(box,`visible registration mark ${m.id}`);
    return markerOrigin(image,box,m.rgb,dpr);
  });
  assert(origins[1].every((v,i)=>Math.abs(v-origins[0][i]-markers[1].at[i]*dpr)<.08),
    'independent far mark confirms both axes at 100%');
  return origins[0];
}

// Identify the live Inspector thumbnail by all three authored ramp colors,
// rather than assuming the vertical offset for the R122 fixture also applies.
function entryFromPaint(image,pane,dpr) {
  const x=pane[0]+28;
  const dialect=[[22,[37,167,124]],[28,[115,113,180]],[34,[194,59,236]]];
  const rows=[];
  for(let y=Math.round((pane[1]+90)*dpr);y<(pane[1]+pane[3]-10)*dpr;y++){
    if(dialect.every(([dx,rgb])=>delta([...image.pixel(Math.round((pane[0]+dx)*dpr),y)].slice(0,3),rgb)<10))
      rows.push(y);
  }
  assert(rows.length>=4*dpr && rows.at(-1)-rows[0]+1===rows.length,`unique live gradient thumbnail, rows ${rows}`);
  return [x,(rows[0]+rows.at(-1)+1)/(2*dpr)];
}

export function whiteGrips(closed,open,origin,dpr,segment=baseline) {
  const [a,z]=segment, d=z.map((v,i)=>v-a[i]), length=Math.hypot(...d);
  const tangent=d.map(v=>v/length), normal=[-tangent[1],tangent[0]];
  return segment.map(point=>{
    const changed=new Set();
    // Above the guide, in screen-normal space, excludes the thin guide and
    // the colored connectors. Compare to the real closed Path, not a theme.
    for(let n=-5*dpr;n<=-2*dpr;n++)for(let t=-5*dpr;t<=5*dpr;t++){
      const p=origin.map((v,i)=>Math.round(v+point[i]*dpr+t*tangent[i]+n*normal[i]));
      const rgb=[...open.pixel(...p)].slice(0,3), before=[...closed.pixel(...p)].slice(0,3);
      if(Math.min(...rgb)>=204&&Math.max(...rgb)-Math.min(...rgb)<=30&&delta(rgb,before)>45)changed.add(p.join(','));
    }
    return changed.size;
  });
}

export async function session(b,base,view,dir,artifacts,receipt,bound) {
  const url=new URL(base), [w,h,dpr]=view;
  assert(url.protocol==='http:'&&url.hostname==='127.0.0.1'&&url.port&&!/^431[0-8]$/.test(url.port),'private new loopback only');
  await mkdir(dir,{recursive:true});
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  const wasmUrl=base+'/pkg/op_host_web_bg.wasm';
  const served=await fetch(wasmUrl,{cache:'no-store',redirect:'error'});
  assert(served.ok&&sha(Buffer.from(await served.arrayBuffer()))===artifacts.wasm,'exact supplied Wasm served');
  let saving=false;
  const gate=await guardNetwork(b,(url,method)=>url.origin===base&&(
    method==='GET'&&(docRoutes.includes(url.pathname)||['/','/favicon.ico'].includes(url.pathname)
      ||['/pkg/','/canvaskit/','/assets/'].some(d=>url.pathname.startsWith(d)))||
    method==='POST'&&(bound?(syncRoutes.includes(url.pathname)||saving&&url.pathname===fileSave):
      ['/api/mcp/selection','/api/file/unbind'].includes(url.pathname))));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${installTrace})()`});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  const mod=await until(()=>b.js('document.readyState!=="loading" && (navigator.platform.includes("Mac")?4:2)'), 'browser modifier');
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),view);
  const appWasm=await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
    &&e.params.response.url===wasmUrl&&e.params.response.status===200),'browser loaded supplied Wasm',15000);
  Object.assign(receipt,{origin:base,browser:(await b.cdp('Browser.getVersion')).product,view,appWasm,frames:{}});
  const nodes=()=>b.js(`(${semantics})()`);
  const lookup=async(id,role)=>(await nodes()).find(n=>(n.id===id||n.name===id)&&(!role||n.role===role));
  const find=(id,role)=>until(()=>lookup(id,role),`visible ${id}`,10000);
  const click=async(id,role)=>b.click(center((await find(id,role)).box));
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const isPath=async()=>{
    const ids=await selected();
    return ids.length===1&&ids[0]===witness.id;
  };
  const pathSelected=()=>until(isPath,'selected editable Path',8000);
  const openRows=()=>lookup('Stop 1 color','button');
  const isOpen=async()=>Boolean(await openRows());
  const settle=async()=>{await delay(180);await b.stable();};
  const dirtyCount=()=>b.js('r138Input.length');
  const trace=(since=0)=>b.js(`r138Input.slice(${since})`);
  const escape=()=>b.key('Escape');
  const undo=()=>b.key('z','KeyZ',mod);
  const redo=()=>b.key('Z','KeyZ',mod|8);
  const close=async()=>{
    if(await isOpen()) {
      await escape();
      await until(async()=>!(await isOpen()),'Linear popup closed');
    }
  };
  const menu=async pattern=>{
    await click('File menu','button');
    const item=await until(async()=>(await nodes()).find(n=>n.role==='menuitem'&&pattern.test(n.name)),String(pattern));
    await b.click(center(item.box));
  };
  const fileOpen=path=>chooser(b,()=>menu(/^Open File/i),path);
  const capture=async tag=>{
    await settle();
    const png=await b.shot(), bytes=Buffer.from(png,'base64'), image=screenPng(png);
    assert.deepEqual([image.width,image.height],[w*dpr,h*dpr]);
    if(tag) {
      await writeFile(join(dir,tag+'.png'),bytes);
      receipt.frames[tag]={pngSha256:sha(bytes),popup:await isOpen(),selection:await selected()};
    }
    return image;
  };
  let origin, pathOrigin, entry, actualPane;
  const at=point=>point.map((v,i)=>pathOrigin[i]/dpr+v);
  const local=point=>point.map((v,i)=>v-pathOrigin[i]/dpr);
  const stableOrigin=image=>{
    const next=register(image,dpr,origin);
    assert(next.every((v,i)=>Math.abs(v-origin[i])<.08),'gesture did not move the camera');
    return next.map((v,i)=>v+[witness.x,witness.y][i]*dpr);
  };
  const pick=async()=>{
    await b.click(at([34,11]),{modifiers:mod});
    await pathSelected();
    if(!(await lookup(2000)))await click(2010);
    actualPane=await find(2000);
    assert.equal(actualPane.name,'Path');
    return actualPane;
  };
  const layer=async(name)=>{
    await find(4000);
    if(!(await lookup(1000))) {
      if(!(await lookup(1011)))await click(3010);
      await click(1011);
    }
    return find(name,'treeitem');
  };
  const prepare=async()=>{
    await layer(board.name);
    if((await find(4000)).box[0]>0)await click(3010);
    await until(async()=>(await lookup(4000))?.box[0]===0,'canvas left sidebar folded');
    async function actualSize() {
      await b.key('0','Digit0',mod);
      await until(async()=>(await lookup(43510))?.name==='100%','actual 100% zoom');
    }
    await actualSize();
    const m=markers[0];
    let image=await capture('00-before-pan'), box=markerBox(image,m.rgb);
    if(!box) {
      // Cold Open can retain the previous document camera. Reframe using
      // the real Zoom to fit shortcut, then return to 100% before sampling.
      await b.key('!','Digit1',8);
      await settle();
      await actualSize();
      image=await capture('00-recentered-before-pan');
      box=markerBox(image,m.rgb);
    }
    assert(box,'origin mark visible before panning');
    const initial=markerOrigin(image,box,m.rgb,dpr).map(v=>v/dpr);
    const p=[Math.min(400,w-300),240];
    const q=p.map((v,i)=>v+viewportPin[i]-Math.round(initial[i]));
    // Start the real middle pan on empty canvas. Negative deltas stay on canvas.
    const down=p.map((v,i)=>v+Math.max(0,60-q[i]));
    const up=q.map((v,i)=>v+Math.max(0,60-q[i]));
    await b.move(down);
    await b.down(down,{button:'middle',buttons:4});
    await b.move(up,{button:'middle',buttons:4});
    await b.up(up,{button:'middle'});
    origin=register(await capture('01-at-100'),dpr);
    pathOrigin=origin.map((v,i)=>v+[witness.x,witness.y][i]*dpr);
    assert(origin.every((v,i)=>Math.abs(v/dpr-viewportPin[i])<.04),
      `real 100% camera phase must align to integral CSS for exact quarter-pixel input, board at ${origin.map(v=>v/dpr)}`);
    receipt.boardOriginDevice=origin;
    receipt.pathOriginDevice=pathOrigin;
    await pick();
    await b.move(at([-34,-38]));
    const closed=await capture('02-selected');
    stableOrigin(closed);
    entry=entryFromPaint(closed,actualPane.box,dpr);
    receipt.entry=entry;
    return closed;
  };
  const open=async()=>{
    if(!(await isPath()))await pick();
    if(!(await isOpen()))await b.click(entry);
    const r=await find('Stop 1 color','button');
    await find('Stop 2 color','button');
    // The popup swatch is 77 px from its left edge. Keep even the
    // furthest right-side target away from both the popup and Inspector.
    const left=r.box[0]-77;
    assert(at([97,0])[0]<left&&left<actualPane.box[0]&&at([-40,-40])[0]>56,
      `gesture and paint clear of actual popup and toolbar, popup begins at ${left}`);
    receipt.popupLeft=left;
  };
  const settings=async(value,suffix)=>{
    await close();
    await b.click(at([120,-108]),{button:'right'});
    await b.move(center((await find('Settings','menuitem')).box));
    const names=['Show pixel grid','Snap to pixel grid','Snap to objects'];
    const rows=()=>Promise.all(names.map(n=>find(n,'menuitemcheckbox')));
    const before=(await rows()).map(r=>r.checked);
    if(before[2]!==String(value))await click(names[2],'menuitemcheckbox');
    await until(async()=>(await lookup(names[2],'menuitemcheckbox'))?.checked===String(value),`Snap to objects ${value}`);
    const after=(await rows()).map(r=>r.checked);
    assert.deepEqual(after,['true','true',String(value)],'only the actual object setting changes');
    await capture('settings-'+suffix);
    for(let i=0;i<2&&(await lookup('Settings','menuitem'));i++)await escape();
    await until(async()=>!(await lookup('Settings','menuitem')),'settings menu dismissed');
    return {before,after};
  };
  const save=async(file)=>{
    assert(bound,'bound File Save needs the disposable managed file');
    const first=b.events.length;
    saving=true;
    try {
      await menu(/^Save$/);
      const response=await until(()=>b.events.slice(first).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+fileSave),'real File > Save response',10000);
      const requestId=response.params.requestId;
      const request=b.events.slice(first).find(e=>e.method==='Network.requestWillBeSent'&&e.params.requestId===requestId);
      assert.equal(request?.params.request.method,'POST');
      assert.equal(response.params.response.status,200);
      await until(()=>b.events.slice(first).some(e=>e.method==='Network.loadingFinished'&&e.params.requestId===requestId),
        'File Save request completed');
      const posted=JSON.parse(request.params.request.postData??
        (await b.cdp('Network.getRequestPostData',{requestId})).postData).document;
      assert(posted,'real File Save posted the browser document');
      const bytes=await readFile(file);
      await writeFile(join(dir,'saved.op'),bytes);
      assert(await isPath(),'File Save preserves Path selection');
      return {status:200,sha256:sha(bytes),document:JSON.parse(bytes),posted};
    } finally { saving=false; }
  };
  const saveAs=async()=>{
    const download=join(dir,'download');
    await mkdir(download);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:download});
    await menu(/^Save As\b(?!.*Template)/i);
    const name=await until(async()=>(await readdir(download)).find(n=>/\.(?:op|pen)$/i.test(n)),'actual Save As download',10000);
    const bytes=await readFile(join(download,name));
    await writeFile(join(dir,'reopened.op'),bytes);
    assert(await isPath(),'Save As preserves Path selection');
    return {name,sha256:sha(bytes),document:JSON.parse(bytes)};
  };
  const done=async()=>{
    const {delivered,blocked}=gate.result();
    assert(delivered.every(([,origin])=>origin===base),'no remote requests delivered');
    receipt.network={delivered:[...new Set(delivered.map(([method,,p])=>`${method} ${p}`))],blocked:blocked.length};
    await writeFile(join(dir,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
  };
  return {b,at,local,open,close,isOpen,isPath,pathSelected,pick,doc,selected,layer,capture,stableOrigin,
    settings,settle,undo,redo,escape,trace,dirtyCount,prepare,fileOpen,save,saveAs,done};
}
