#!/usr/bin/env node
// Replay the same real file picker and sample the production CanvasKit output.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {basename, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle, output, mode='candidate'] = process.argv.slice(2);
assert(bundle && output && ['baseline','candidate'].includes(mode),
  'Usage: node openpencil.mjs PACKAGE OUTPUT [baseline|candidate]');
const out = resolve(output), size = [1100,760,2];
await mkdir(out,{recursive:true});
const source = fileURLToPath(new URL('./r122-editable-import.svg',import.meta.url));
const starter = join(out,'blank.op');
const boundFixture = fileURLToPath(new URL('../r82-scale-tool/fixture.op',import.meta.url));
const name = basename(source);
const reference = JSON.parse(await readFile(new URL('./receipts.json',import.meta.url)));
const digest = data => createHash('sha256').update(data).digest('hex');
const fixture = await readFile(source);
const fixtureHash = digest(fixture);
assert.equal(fixtureHash,reference.fixtureSha256);
const receipt = {mode,size,fixtureHash,wasmSha256:digest(await readFile(join(bundle,'op_host_web_bg.wasm')))};
const empty = JSON.parse(await readFile(boundFixture));
const witness = {...empty.pages[0].children[0], visible:false};
empty.pages[0].children = [witness];
await writeFile(starter,JSON.stringify(empty));

const read = async base => (await get(base,'/api/mcp/document')).document;
const roots = d => d.pages?.[0]?.children ?? d.children;
const art = d => roots(d).find(n=>n.name===name||n.name===name.slice(0,-4));
const flat = arr => arr.flatMap(n=>[n,...flat(n.children??[])]);
const geometry = n => ['x','y','width','height'].map(k=>n[k]??0);
const about = (a,b,d=0.011) => a.length===b.length && a.every((v,i)=>Math.abs(v-b[i])<=d);
const select = (base,ids) => until(async()=>JSON.stringify((await get(base,'/api/mcp/selection')).selectedIds)===JSON.stringify(ids),'real selected layer(s) '+ids,9000);

const a11y = b => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
  id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
  box:e.dataset.opBounds?.split(',').map(Number)
}))`);
const control = async (b, label, role) => until(async()=> (await a11y(b)).find(e=>
  (e.name===label||e.id===String(label)) && (!role||e.role===role) && e.box?.length===4),String(label),14000);
const middle = ({box:[l,t,r,b]})=>[(l+r)/2,(t+b)/2];
const hit = async (b,label,role)=>b.click(middle(await control(b,label,role)));
const saveShot = async (b,tag,clip)=>{
  await b.stable();
  const {data} = await b.cdp('Page.captureScreenshot',{format:'png',...(clip?{clip}: {})});
  await writeFile(join(out,tag+'.png'),Buffer.from(data,'base64'));
  return data;
};

async function enter(b,base) {
  await b.size(...size);
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','ws://*/*','wss://*/*','*/api/ai/*']});
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.opR122=[];
    for(const type of ['keydown','pointerdown','input','change']) addEventListener(type,e=>{
      if(e.isTrusted)opR122.push({type,key:e.key??null,files:[...(e.target?.files??[])].map(f=>[f.name,f.type,f.size])});
    },true);`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  // The hidden row witnesses bound-file adoption without overlapping Pen's artwork.
  await control(b,witness.name,'treeitem');
}

async function trustedEvents(b) {
  const events = await b.js('opR122');
  for (const type of ['input','change']) {
    assert(events.some(e=>e.type===type&&e.files.some(f=>
      f[0]===name&&f[1]==='image/svg+xml'&&f[2]===fixture.length)),
    `trusted ${type} carried the exact fixture`);
  }
  return events;
}

async function compareCrop(data) {
  const expected = screenPng((await readFile(new URL('./pen-artwork.png',import.meta.url))).toString('base64'));
  const actual = screenPng(data);
  assert.deepEqual([actual.width,actual.height],[expected.width,expected.height]);
  const levels = [0,0,0,0];
  for(let y=0;y<actual.height;y++) for(let x=0;x<actual.width;x++) {
    const a = actual.pixel(x,y), b = expected.pixel(x,y);
    const d = Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1]),Math.abs(a[2]-b[2]));
    levels[Math.min(d,3)]++;
  }
  const total = actual.width*actual.height;
  assert(levels[3]/total<0.01,`artwork has more than 1% pixels over two RGB levels: ${levels}`);
  return {size:[actual.width,actual.height],total,maxChannelDelta0:levels[0],
    maxChannelDelta1:levels[1],maxChannelDelta2:levels[2],maxChannelDeltaOver2:levels[3]};
}

function markerBounds(png) {
  const {width,height,pixel} = screenPng(png);
  const edges = [width,height,0,0];
  for(let y=12;y<height-10;y++) for(let x=12;x<width-10;x++) {
    const p = pixel(x,y);
    if(p[0]===21 && p[1]===159 && p[2]===136) {
      edges[0]=Math.min(edges[0],x); edges[1]=Math.min(edges[1],y);
      edges[2]=Math.max(edges[2],x+1); edges[3]=Math.max(edges[3],y+1);
    }
  }
  return edges;
}

const saved = join(out,'saved.op');
await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
  await enter(b,base);
  await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  const from = b.events.length;
  await hit(b,71000);
  await hit(b,71105);
  const chooser = await until(()=>b.events.slice(from).find(e=>e.method==='Page.fileChooserOpened'),'real SVG file chooser');
  assert(chooser.params.backendNodeId);
  await b.cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[source]});
  const imported = await until(async()=>art(await read(base)),'imported frame or baseline group',16000);
  await select(base,[imported.id]);
  const children = flat(imported.children??[]);
  const named = (label)=>children.find(n=>n.name===label);
  receipt.imported = {name:imported.name,type:imported.type,box:geometry(imported),clipContent:imported.clipContent??null,
    children:children.map(n=>({id:n.id,type:n.type,name:n.name,box:geometry(n),fill:n.fill??null}))};
  await saveShot(b,'01-imported-selection');
  if(mode==='baseline') {
    assert.equal(imported.type,'group');
    assert(children.some(n=>n.name==='rotated-group'));
    assert.equal(named('gradient-target').fill[0].type,'solid');
    assert.equal(named('gradient-target').fill[0].color,'#000000');
    receipt.trusted = await trustedEvents(b);
    return;
  }

  assert.equal(imported.type,'frame');
  assert.equal(imported.name,name);
  assert.equal(imported.clipContent,true);
  assert.deepEqual(geometry(imported).slice(2),[260,150]);
  assert(children.length===8 && children.every(n=>n.type==='path'));
  assert(about(geometry(named('group-hook')),[101,22,47.64,30.52]));
  assert(about(geometry(named('group-inset')),[108.46,29.2,12.06,13.89]));
  assert.deepEqual(geometry(named('overlap-over')),[39,33,41,34]);
  const [fill] = named('gradient-target').fill;
  assert.equal(fill.type,'linear_gradient');
  assert.equal(fill.angle,90);
  assert.deepEqual(fill.stops, [{offset:0,color:'#08bb68'},{offset:1,color:'#d92bfc'}]);

  // Clear selection and parked pointer before measuring colour samples.
  await b.click([805,105]);
  await select(base,[]);
  await b.move([4,72]);
  const paint = await saveShot(b,'02-artwork');
  const edges = markerBounds(paint);
  assert(about([edges[2]-edges[0],edges[3]-edges[1]],[520,300],2),`2x artwork edges: ${edges}`);
  const x=edges[0]/2,y=edges[1]/2;
  const rgb = screenPng(paint).pixel;
  const samples = Object.values(reference.cases).flatMap(c=>Object.entries(c.pixels));
  receipt.samples = Object.fromEntries(samples.map(([key,sample])=>{
    const p = Array.from(rgb(edges[0]+2*sample.at[0],edges[1]+2*sample.at[1]));
    assert(about(p,sample.pen,2),`${key}: ${p} vs Pen ${sample.pen}`);
    return [key,{at:sample.at,actual:p,pen:sample.pen,standaloneSvg:sample.nativeSvg}];
  }));
  receipt.cropDiff = await compareCrop(await saveShot(b,'03-cropped-artwork',{x,y,width:260,height:150,scale:1}));

  const mod = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const top = named('overlap-over');
  await b.click([x+45,y+40],{modifiers:mod});
  await select(base,[top.id]);
  await b.key('ArrowRight');
  const findTop = d => flat(art(d).children).find(n=>n.id===top.id);
  await until(async()=>findTop(await read(base)).x===40,'move the actual upper vector');
  await b.key('z','KeyZ',mod);
  await until(async()=>findTop(await read(base)).x===39,'undo upper vector move');
  receipt.layerEdit = {id:top.id,property:'x',before:39,after:40,undo:39};

  const since = b.events.length;
  await hit(b,'File menu','button');
  await hit(b,'Save','menuitem');
  const res = await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
    new URL(e.params.response.url).pathname==='/api/file/save'),'File > Save response');
  assert.equal(res.params.response.status,200);
  const bytes = await readFile(file);
  assert.deepEqual(art(JSON.parse(bytes)),imported);
  await writeFile(saved,bytes);
  receipt.saved = {status:200,sha256:digest(bytes)};
  receipt.trusted = await trustedEvents(b);
  assert(receipt.trusted.some(e=>e.type==='keydown'&&e.key==='ArrowRight'));
  assert(receipt.trusted.some(e=>e.type==='keydown'&&e.key==='z'));
}),starter);

if(mode==='candidate') await withDaemon(bundle,false,base=>withChrome(async b=>{
  await enter(b,base);
  const reopened = art(await read(base));
  assert.equal(reopened.type,'frame');
  assert.deepEqual(flat(reopened.children).map(n=>n.id),receipt.imported.children.map(n=>n.id));
  assert.equal(flat(reopened.children).find(n=>n.name==='gradient-target').fill[0].type,'linear_gradient');
  await control(b,name,'treeitem');
  receipt.coldReopen = true;
}),saved);
assert.equal(digest(await readFile(source)),fixtureHash);
await writeFile(join(out,'browser.json'),JSON.stringify(receipt,null,2)+'\n');
console.log(JSON.stringify({mode,wasm:receipt.wasmSha256,layerType:receipt.imported.type,
  samples:Object.keys(receipt.samples??{}).length,cropDiff:receipt.cropDiff,
  edit:receipt.layerEdit,save:receipt.saved,reopened:receipt.coldReopen}));
