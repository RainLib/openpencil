#!/usr/bin/env node
// Trusted editor input with a recorded inline SVG at the provider boundary.
// The real managed daemon, scratch file, and browser profile stay isolated.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {localBoot} from '../r118-model-picker/network.mjs';

const [pkg, output] = process.argv.slice(2);
assert(pkg && output, 'Usage: node browser.mjs PACKAGE OUTPUT');
const out = resolve(output);
const source = fileURLToPath(new URL('../r82-scale-tool/fixture.op', import.meta.url));
const route = '/api/ai/svg/generate';
const prompt = 'Design a sunset over the sea, flat editable vector 线条.';
const art = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 110">
  <circle cx="80" cy="40" r="30" fill="#fc825d"/>
  <path d="M0 81C26 53 58 109 89 81S132 62 160 83L160 110H0Z" fill="#27a9bb"/>
  <path d="M0 89C22 83 38 99 61 101S131 88 160 100L160 110H0Z" fill="#22547e"/>
</svg>`;
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const original = digest(await readFile(source));
const size = [1298, 1029, 2];
await mkdir(out, {recursive: true});
const receipt = {wasmSha256: digest(await readFile(join(pkg, 'op_host_web_bg.wasm'))), size};
const doc = async base => (await get(base, '/api/mcp/document')).document;
const roots = d => d.pages?.[0]?.children ?? d.children;
const group = d => roots(d).find(n => n.name === 'Imported SVG');
const flatten = nodes => nodes.flatMap(n=>[n,...flatten(n.children??[])]);
const active = b => b.js("document.activeElement?.getAttribute('aria-label')");
const nodes = b => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e => ({
  id: Number(e.dataset.opA11yId), label: e.getAttribute('aria-label'), role: e.getAttribute('role'),
  description: e.getAttribute('aria-description'), disabled: e.getAttribute('aria-disabled'),
  value: e.value ?? e.getAttribute('aria-valuetext'), expanded: e.getAttribute('aria-expanded'),
  box: e.dataset.opBounds?.split(',').map(Number)
}))`);
const find = async (b, label, role) => (await nodes(b)).find(n =>
  (n.label === label || n.id === label) && (!role || role === n.role) && n.box?.length === 4);
const named = (b,label,role) => until(() => find(b,label,role), String(label), 12000);
const point = ({box: [l,t,r,b]}) => [(l+r)/2,(t+b)/2];
const hit = async (b,label,role) => b.click(point(await named(b,label,role)));
const rawClick = async (b, at) => { await b.down(at); await b.up(at); };
const shot = async (b, name) => {
  await b.stable();
  const png = await b.shot();
  await writeFile(join(out,name+'.png'), Buffer.from(png,'base64'));
  return png;
};
const sunCentre = image => {
  const {width,height,pixel} = screenPng(image);
  let sumX=0, sumY=0, count=0;
  for(let y=64;y<height-120;y+=4) for(let x=width/4|0;x<width*0.8;x+=4){
    const [r,g,b] = pixel(x,y);
    if(r===252 && g===130 && b===93){sumX+=x;sumY+=y;count++;}
  }
  assert(count>100,'the generated vector is on the canvas');
  return [sumX/count/size[2],sumY/count/size[2]];
};
const saved = join(out, 'saved.op');

async function enter(b, base, {synthetic = false} = {}) {
  const net = {requests: [], fulfill: [], errors: [], unexpected: []};
  await b.size(...size);
  await b.cdp('Network.setBypassServiceWorker', {bypass:true});
  await b.cdp('Network.setBlockedURLs', {urls:['ws://*/*','wss://*/*']});
  const health = await get(base,'/api/mcp/server');
  assert.equal(health.serveMode, 'managed');
  assert(!health.svgQuiver, 'the real test daemon has no generation route enabled');
  const reply = (requestId,code,body) => b.cdp('Fetch.fulfillRequest', {
    requestId,responseCode:code,responseHeaders:[{name:'Content-Type',value:'application/json'}],
    body:Buffer.from(JSON.stringify(body)).toString('base64'),
  });
  b.listen('Fetch.requestPaused', ({requestId,request,resourceType}) => {
    const url = new URL(request.url), method = request.method;
    let result;
    if (synthetic && url.origin === base && url.pathname === '/api/mcp/server' && method === 'GET') {
      result = reply(requestId,200,{...health,svgQuiver:true});
    } else if (synthetic && url.origin === base && url.pathname === route && method === 'POST') {
      net.requests.push(request.postData);
      net.fulfill.push((code,body) => reply(requestId,code,body));
      return;
    } else if (url.origin === base && (localBoot(base)(url,method,resourceType) ||
      method === 'GET' && ['/api/auth/status','/api/settings/credential-policy'].includes(url.pathname) ||
      method === 'POST' && ['/api/mcp/document','/api/file/save'].includes(url.pathname))) {
      result = b.cdp('Fetch.continueRequest',{requestId});
    } else {
      net.unexpected.push(method+' '+url.origin+url.pathname);
      result = b.cdp('Fetch.failRequest',{requestId,errorReason:'BlockedByClient'});
    }
    void result.catch(error => net.errors.push(error.message));
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await named(b,'R82 Rectangle','treeitem');
  return net;
}

const open = async b => {
  await hit(b,'Choose model','button');
  await until(async () => await active(b) === 'Search models...','picker keeps search focus');
};
const sidebar = async (b, visible) => {
  const isOpen = async () => (await named(b,3010)).box[0] > 200;
  if (await isOpen() !== visible) await hit(b,'Sidebar');
  await until(async()=>await isOpen()===visible,'sidebar '+visible);
};
await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  const net = await enter(b,base,{synthetic:true});
  const before = await doc(base);
  assert(!group(before));
  await sidebar(b,false);
  await open(b);
  await b.key('Escape');
  await until(()=>b.js("document.activeElement?.id==='op-ime-input'"),'draft input');
  await b.cdp('Input.insertText',{text:prompt});
  await open(b);
  const trigger = await named(b,'SVG provider','button');
  assert.equal(trigger.description,'QuiverAI');
  assert.notEqual(trigger.disabled,'true');
  await b.move(point(trigger));
  const child = await named(b,'SVG provider','menu');
  assert.equal(child.box[2]-child.box[0],150);
  await b.cdp('Input.insertText',{text:'search only'});
  await until(async()=>(await named(b,'Search models...','combobox')).value==='search only','hover preserves search IME');
  assert.equal(await active(b),'Search models...');
  assert.deepEqual(net.requests,[]);
  await shot(b,'01-quiver-picker');

  await rawClick(b,point(await named(b,'Generate SVG','menuitem')));
  await until(()=>net.fulfill[0],'one SVG request');
  assert.deepEqual(net.requests.map(JSON.parse),[{prompt}]);
  await open(b);
  await b.move(point(await named(b,'SVG provider','button')));
  const busy = await named(b,'Generating SVG…','menuitem');
  assert.equal(busy.disabled,'true');
  await rawClick(b,point(busy));
  assert.equal(net.requests.length,1);
  await b.key('Escape');
  await b.key('Escape');
  await net.fulfill[0](200,{ok:true,svg:art});

  const inserted = await until(async()=>group(await doc(base)), 'SVG group reaches live document', 15000);
  assert.deepEqual(inserted.children.map(n=>n.type),['path','path','ellipse']);
  assert(inserted.children[1].d || inserted.children[1].points || inserted.children[1].anchors,
    'the imported artwork retains path data or anchors');
  const {width,height,pixel} = screenPng(await shot(b,'02-editable-vector'));
  const pixels = new Map(['252,130,93','39,169,187','34,84,126'].map(rgb=>[rgb,0]));
  for(let y=64;y<height-120;y+=2) for(let x=width/4|0;x<width*0.8;x+=2){
    const rgb = pixel(x,y).join(',');
    if (pixels.has(rgb)) pixels.set(rgb,pixels.get(rgb)+1);
  }
  for(const [rgb,count] of pixels) assert(count>100,`authored layer visible at ${rgb}, got ${count} samples`);
  receipt.canvasColorSamples = Object.fromEntries(pixels);

  await sidebar(b,true);
  await b.click(point(await named(b,'Imported SVG','treeitem')));
  const mod = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  await b.key('z','KeyZ', mod);
  await until(async()=>!group(await doc(base)),'one undo removes the complete vector');
  assert.deepEqual(roots(await doc(base)),roots(before));
  await b.key('Z','KeyZ',mod|8);
  await until(async()=>group(await doc(base))?.id===inserted.id,'redo restores same editable IDs');

  // Keyboard runs the same command and the original draft is still present.
  await sidebar(b,false);
  await open(b);
  await b.key('Tab');
  await b.key('Tab');
  await until(async()=>await active(b)==='SVG provider','keyboard SVG row');
  await b.key('Enter');
  await until(async()=>await active(b)==='Generate SVG','keyboard SVG action');
  await b.key('Escape');
  await until(async()=>await active(b)==='SVG provider','Escape restores the SVG row');
  await b.key('Enter');
  await until(async()=>await active(b)==='Generate SVG','keyboard action reacquired after Escape');
  await b.key('Enter');
  await until(()=>net.fulfill[1],'keyboard SVG request').catch(async e=>{
    throw Error(`${e.message}; active=${await active(b)}, requests=${net.requests.length}, `+
      JSON.stringify((await nodes(b)).filter(n=>['Choose model','SVG provider','Generate SVG','Generating SVG…'].includes(n.label))),{cause:e});
  });
  assert.deepEqual(net.requests.map(JSON.parse),[{prompt},{prompt}]);
  const beforeError = await doc(base);
  await net.fulfill[1](502,{ok:false,error:'synthetic private upstream detail'});
  await open(b);
  await b.move(point(await named(b,'SVG provider','button')));
  assert.notEqual((await named(b,'Generate SVG','menuitem')).disabled,'true');
  await b.key('Escape');
  await b.key('Escape');
  await shot(b,'03-provider-failure');
  assert.deepEqual(await doc(base),beforeError);

  // Move the generated artwork with a real canvas drag, not an API write.
  const centre = sunCentre(await b.shot());
  const drag = [16,12];
  await b.drag(centre,[centre[0]+drag[0],centre[1]+drag[1]]);
  const edited = await until(async()=>{
    const current = await doc(base);
    return group(current)?.id===inserted.id && JSON.stringify(group(current))!==JSON.stringify(inserted) && current;
  }, 'real canvas edit reaches the live document');
  const movedCentre = sunCentre(await shot(b,'04-canvas-drag'));
  assert(drag.every((step,i)=>Math.abs(movedCentre[i]-centre[i]-step)<2));
  const ellipse = inserted.children.find(n=>n.type==='ellipse');
  const moved = flatten(roots(edited)).find(n=>n.id===ellipse.id);
  assert.equal(moved?.type,'ellipse');
  // Export the original grouped result, not the scratch layout edit.
  await b.key('z','KeyZ',mod);
  await until(async()=>JSON.stringify(group(await doc(base)))===JSON.stringify(inserted),
    'undo restores the generated child within its group');

  const since = b.events.length;
  await hit(b,'File menu','button');
  await hit(b,'Save','menuitem');
  const response = await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
    new URL(e.params.response.url).pathname==='/api/file/save'),'actual file Save response');
  assert.equal(response.params.response.status,200);
  const bytes = await readFile(file);
  assert.deepEqual(group(JSON.parse(bytes)),inserted);
  await writeFile(saved,bytes);
  assert.deepEqual(net.errors,[]);
  assert(!net.unexpected.some(u=>u.includes('/api/ai/standard')||u.includes('/api/ai/stream')));
  Object.assign(receipt,{hoverKeepsIme:true,explicitRequests:net.requests.length,busyRejectsDuplicate:true,
    keyboardSameDraft:true,failedRequestLeftDocumentUntouched:true,oneUndoAndRedo:true,dragCssPx:drag,
    generated:{id:inserted.id,children:inserted.children.map(n=>({id:n.id,type:n.type}))},
    save:{status:200,sha256:digest(bytes)},blockedExternalOrUnneeded:net.unexpected});
}),source);

await withDaemon(pkg,false,(base)=>withChrome(async b=>{
  const net = await enter(b,base);
  assert.equal(group(await doc(base)).id,receipt.generated.id);
  await named(b,'Imported SVG','treeitem');
  await sidebar(b,false);
  await open(b);
  assert.equal((await named(b,'SVG provider','button')).disabled,'true');
  assert(!await find(b,'Generate SVG','menuitem'));
  assert.deepEqual(net.errors,[]);
  receipt.reopened=true;
  receipt.unconfiguredSvgDisabled=true;
}),saved);
assert.equal(digest(await readFile(source)),original);
await writeFile(join(out,'browser.json'),JSON.stringify(receipt,null,2)+'\n');
console.log(JSON.stringify(receipt));
