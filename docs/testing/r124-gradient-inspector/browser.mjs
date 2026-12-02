// R124 observes trusted public UI input and settled pixels. No editor API or model reads.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const r122 = name => fileURLToPath(new URL(`../r122-svg-import-reference/${name}`, import.meta.url));
export const svg = r122('r122-editable-import.svg');
export const op = r122('editable.op');
export const reference = JSON.parse(await readFile(r122('receipts.json')));
export const verifiedWasm = JSON.parse(await readFile(r122('evidence.json'))).artifact.wasmSha256;
export const sha = bytes => createHash('sha256').update(bytes).digest('hex');
export const digest = async file => sha(await readFile(file));
export const center = ([x,y,w,h]) => [x+w/2,y+h/2];
export const pathPoint = (origin, at) => at.map((v,i) => v+origin[i]);
export const delta = (a,b) => Math.max(...a.flat().map((v,i) => Math.abs(v-b.flat()[i])));
export const initialPenStops = reference.cases.gradient.editableStops;
// All three lie inside the fill and miss the stop handles and their guide
// lines on the canvas, including Pen's newly selected 50% stop.
export const editWitness = [[32,106],[52,106],[80,106]];

// One line per step/input keeps the committed receipts short while preserving
// the full geometry, values and provenance for inspection with jq.
export function formatReceipt({steps,input,...meta}) {
  const header = JSON.stringify(meta,null,2).slice(0,-2);
  const stages = Object.entries(steps).map(([key,value])=>`    ${JSON.stringify(key)}: ${JSON.stringify(value)}`);
  const events = input.map(event=>`    ${JSON.stringify(event)}`);
  return `${header},\n  "steps": {\n${stages.join(',\n')}\n  },\n  "input": [\n${events.join(',\n')}\n  ]\n}\n`;
}

export async function validateFixtures() {
  assert.equal(await digest(svg), reference.fixtureSha256);
  const doc = JSON.parse(await readFile(op));
  const frame = doc.pages[0].children.find(n => n.name === 'r122-editable-import.svg');
  const path = frame.children.find(n => n.name === 'gradient-target');
  assert.deepEqual([path.x,path.y,path.width,path.height], Object.values(reference.cases.gradient.target.box));
  assert.deepEqual(path.fill, [{type:'linear_gradient',angle:90,stops:initialPenStops.map(([pos,hex])=>({
    offset:parseFloat(pos)/100,color:'#'+hex.toLowerCase(),
  }))}]);
  return {svgSha256:await digest(svg), opSha256:await digest(op), targetBox:[path.x,path.y,path.width,path.height]};
}

export async function chooser(b, invoke, file) {
  await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  let opened;
  const stop = b.listen('Page.fileChooserOpened', p=>{ opened=p; });
  try {
    await invoke();
    await until(()=>opened, 'trusted UI opened the real file chooser', 8000);
    assert(opened.backendNodeId, 'chooser has a real file input');
    const {object} = await b.cdp('DOM.resolveNode',{backendNodeId:opened.backendNodeId});
    await b.cdp('Runtime.callFunctionOn',{objectId:object.objectId,functionDeclaration:`function(){
      window.r124FileEvents=[];
      for(const kind of ['input','change'])this.addEventListener(kind,e=>r124FileEvents.push({
        kind,trusted:e.isTrusted,files:[...this.files].map(f=>[f.name,f.type,f.size])
      }));
    }`});
    await b.cdp('DOM.setFileInputFiles',{backendNodeId:opened.backendNodeId,files:[file]});
    await b.cdp('Runtime.releaseObject',{objectId:object.objectId});
    const events = await until(()=>b.js('r124FileEvents.length===2 && r124FileEvents'), 'both real file-input events');
    assert.deepEqual(events.map(e=>[e.kind,e.trusted]), [['input',true],['change',true]]);
    for(const event of events)assert.equal(event.files[0][2], (await readFile(file)).length);
    return {mode:opened.mode,events};
  } finally {
    stop();
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:false});
  }
}

function recordInput() {
  window.r124Input = [];
  for (const kind of ['pointerdown','keydown','input']) addEventListener(kind,e=>{
    if(!e.isTrusted)return;
    window.r124Input.push({ kind, tag:e.target.tagName, key:e.key??null, data:e.data??null,
      at:typeof e.clientX==='number'?[e.clientX,e.clientY]:undefined });
  },true);
}

export async function browserRun(b, out, lane, view, gate, url) {
  await mkdir(out,{recursive:true});
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${recordInput})()`});
  assert(!(await b.cdp('Page.navigate',{url})).errorText, 'editor navigation succeeded');
  const browser = await b.cdp('Browser.getVersion');
  const mod = await until(()=>b.js('document.readyState!=="loading" && (navigator.platform.includes("Mac")?4:2)'), 'browser platform');
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'), view);
  const receipt = {lane,view,browser:browser.product,fixture:await validateFixtures(),steps:{}};
  let origin;
  const settled = async () => { await delay(240); await b.stable(); };
  const step = async (name, ui = async () => ({}), opts = {}) => {
    await settled();
    const state = await ui();
    const bytes = Buffer.from(await b.shot(),'base64');
    const pixels = screenPng(bytes.toString('base64'));
    assert.deepEqual([pixels.width,pixels.height], view.slice(0,2).map(v=>v*view[2]));
    if (opts.locate) {
      origin = locate(pixels,view[2]);
      receipt.artworkOrigin = origin;
      const witnesses = Object.values(reference.cases.gradient.pixels);
      const actual = sample(pixels,view[2],origin,witnesses.map(w=>w.at));
      assert(delta(actual,witnesses.map(w=>w.pen))<=2, `unchanged artwork at 1:1: ${JSON.stringify(actual)}`);
      receipt.initialR122Witness = actual;
    }
    const {paint=true,points=[]} = opts;
    const entry = {pngSha256:sha(bytes),...state,
      paint:origin&&paint ? sample(pixels,view[2],origin,editWitness) : undefined,
      probes:points.length ? sample(pixels,view[2],[0,0],points) : undefined};
    receipt.steps[name] = entry;
    await writeFile(join(out,name+'.png'),bytes);
    return entry;
  };
  const replace = async (point,text) => {
    await b.click(point);
    // The CanvasKit host transfers its draft to a hidden native input on paint.
    await b.stable();
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text});
  };
  const done = async () => {
    receipt.input = await b.js('window.r124Input');
    const {delivered,blocked} = gate.result();
    const admitted = new URL(url).origin;
    const appRoute = /^\/(?:api|mcp|ws)(?:\/|$)/;
    assert(delivered.every(([method,where,path])=>method==='GET'&&where===admitted&&!appRoute.test(path)));
    const routes = Object.fromEntries([...new Set(blocked.map(r=>`${r[0]} ${r[1]}${r[2]}`))].sort()
      .map(key=>[key,blocked.filter(r=>`${r[0]} ${r[1]}${r[2]}`===key).length]));
    receipt.network = {staticGets:delivered.length, applicationOrProviderRequestsDelivered:0, blocked:routes,
      publicEditorChunk:lane==='pen'?delivered.find(r=>r[2].includes('/app/(editor)/page-'))?.[2]:undefined};
    await writeFile(join(out,'receipt.json'),formatReceipt(receipt));
  };
  return {step,receipt,replace,mod,settled,undo:()=>b.key('z','KeyZ',mod),done,
    pickPath:()=>b.click(pathPoint(origin,[55,106]),{modifiers:mod})};
}

// The R122 viewport mark is followed by a blue painted path 17 CSS px in
// both axes. This rejects an origin accidentally taken from rail pixels.
function locate(pixels,dpr) {
  const {width,height,pixel} = pixels;
  const rgb = (x,y,c) => [...pixel(x,y)].every((v,i)=>v===c[i]);
  for(let y=104*dpr;y<height-130*dpr;y++)for(let x=52*dpr;x<width-90*dpr;x++) {
    if(rgb(x,y,[21,159,136])&&rgb(x+20*dpr,y+20*dpr,[32,96,224])&&
      rgb(x+7*dpr,y+7*dpr,[21,159,136])&&!rgb(x+8*dpr,y+7*dpr,[21,159,136])) {
      return [x/dpr,y/dpr];
    }
  }
  throw Error('Could not locate unobscured 100% R122 origin marker and blue artwork');
}

function sample(pixels,dpr,origin,points) {
  return points.map(at => [...pixels.pixel(...pathPoint(origin,at).map(v=>Math.round(v*dpr)))]);
}
