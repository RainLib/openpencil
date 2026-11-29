// Real CanvasKit pointer/menu edits and browser-rasterized vector exports.
import assert from 'node:assert/strict';
import {copyFile, mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {digest, withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';
import {bootStatus, byId, byLabel, point, nodes} from '../web-bundled-library/browser.mjs';

const [pkgArg, serverArg, nativeArg, outArg] = process.argv.slice(2);
assert(pkgArg && serverArg && nativeArg && outArg,
  'node replay-product.mjs BUNDLE SERVER NATIVE_CAPTURE OUTPUT');
const [pkg, server, native, out] = [pkgArg, serverArg, nativeArg, outArg].map(path=>resolve(path));
const [width, height, dpr] = [1440, 960, 2];
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
const pen = fileURLToPath(new URL('reference', import.meta.url));
const fixture = fileURLToPath(new URL('../../../crates/op-pen-loader/fixtures/pen-dev-2.26-side-fit.pen', import.meta.url));
const rectangleReference = JSON.parse(await readFile(join(pen,'rectangle.json'),'utf8')).poses;
const receipts = {editorHash, viewport:[width,height], dpr, closed:{}, boxes:{}, svg:{}};
const purple = [100,25,230], orange = [242,73,25];
const match = (rgb, color, tolerance=3) => color.every((c,i)=>Math.abs(c-rgb[i])<=tolerance);
const roots = doc => doc.pages?.[0]?.children ?? doc.children;
const node = (doc,id) => roots(doc).find(n=>n.id===id);
const shapes = [
  ['137x91','r263-rect-137',20,20,137,91],
  ['154x103','r263-rect-154',20,140,154,103],
  ['rounded-154x103','r263-rect-rounded',20,270,154,103],
];
const pathKeys = [
  'none-center','none-inside','none-outside',
  'square-outside','square-inside','square-center',
  'round-center','round-inside','round-outside',
];
const pathLimit = {
  'none-center':8,'none-inside':8,'none-outside':8,
  'square-center':8,'square-inside':8,'square-outside':72,
  'round-center':75,'round-inside':8,'round-outside':24,
};
await mkdir(out,{recursive:true});

async function pull(base, route) {
  const res = await fetch(base+'/api/mcp/'+route,{signal:AbortSignal.timeout(6000)});
  assert.equal(res.status, 200);
  return res.json();
}

function marked(source, suffix, landmarks) {
  return async project => {
    const file = join(project, 'stroke-witness'+suffix);
    const doc = JSON.parse(await readFile(source,'utf8'));
    const top = roots(doc);
    for (const l of landmarks) top.push({
      type:'rectangle',id:l.id,x:l.at[0],y:l.at[1],width:8,height:8,fill:l.hex,
    });
    // Keep the measured edges clear of the editor's floating left tool rail.
    // The landmark-derived origin below undoes this witness-only translation.
    for (const shape of top) shape.x = (shape.x ?? 0) + 125;
    await writeFile(file,JSON.stringify(doc));
    return {file};
  };
}
const landmarks = (a,z) => [
  {id:'geometry-start',at:a,hex:'#07937f',rgb:[7,147,127]},
  {id:'geometry-end',at:z,hex:'#6f33bc',rgb:[111,51,188]},
];
const boxAnchors = landmarks([8,9],[198,385]);
const pathAnchors = landmarks([0,0],[140,80]);
const boundCopy = path => async project => {
  const file = join(project, path.endsWith('.pen')?'reopened.pen':'reopened.op');
  await copyFile(path,file);
  return {file};
};

async function mount(b,base) {
  const res = await fetch(base+'/pkg/op_host_web_bg.wasm',{signal:AbortSignal.timeout(7000)});
  assert.equal(res.status,200);
  assert.equal(digest(Buffer.from(await res.arrayBuffer())),editorHash);
  const gate = await guardNetwork(b,url=>url.origin===base);
  await b.size(width,height,dpr);
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await until(()=>bootStatus(b).then(status=>status==='ok'),'actual CanvasKit editor',22000);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
    && e.params.response.url.startsWith(base+'/api/mcp/document') && e.params.response.status===200),
  'mounted editor loaded the real bound file',12000);
  return gate;
}

function colorAt(image,rgb) {
  let l=Infinity, t=Infinity, count=0;
  for(let y=52*dpr;y<image.height-40*dpr;y++) for(let x=8*dpr;x<image.width-16*dpr;x++) {
    if(!match(image.pixel(x,y),rgb,1)) continue;
    l=Math.min(l,x);t=Math.min(t,y);count++;
  }
  return count>=100 ? [l,t] : null;
}

async function canvas(b, anchors, file) {
  const encoded = await b.shot();
  if (file) await writeFile(join(out,file+'.png'),Buffer.from(encoded,'base64'));
  const image=screenPng(encoded);
  const placed=anchors.map(l=>colorAt(image,l.rgb));
  if (!placed.every(Boolean)) return null;
  const delta=placed[1].map((v,i)=>v-placed[0][i]);
  assert.deepEqual(delta,anchors[1].at.map((v,i)=>(v-anchors[0].at[i])*dpr),'real canvas at 100%');
  return {image,origin:placed[0].map((v,i)=>v-anchors[0].at[i]*dpr)};
}

function at({image,origin:[ox,oy]},x,y) {return image.pixel(ox+x,oy+y);}
function boxPaint(canvas,[pose,,x,y,w,h]) {
  const ref=rectangleReference[pose], margin=Math.max(7,ref.radius)*dpr;
  const [left,top,right,bottom]=[x,y,x+w,y+h].map(n=>n*dpr);
  let mismatched=0,samples=0;
  for(const [axis,key,span] of [[0,'top',w*dpr],[1,'right',h*dpr]]) {
    const runs=ref[key].fullEdgeRuns;
    for(let p=margin;p<span-margin;p++) {
      const position=ref.geometry[axis]+p/dpr;
      const expected=runs.some(([a,b])=>a<=position && position<b);
      const both=axis===0?[[left+p,top],[left+p,bottom]]:[[left,top+p],[right,top+p]];
      for(const xy of both) {
        mismatched+=Number(match(at(canvas,...xy),orange)!==expected);
        samples++;
      }
    }
  }
  assert(mismatched<=24,pose+' box difference '+mismatched+'/'+samples);
  return {mismatched,samples};
}

async function pathPaint(canvas,key) {
  const ref=screenPng((await readFile(join(pen,'path','canvas-'+key+'.png'))).toString('base64'));
  const report={missing:0,added:0,pen:0};
  for(let y=0;y<ref.height;y++) for(let x=0;x<ref.width;x++) {
    const expected=match(ref.pixel(x,y),purple), actual=match(at(canvas,x,y),purple);
    report.missing+=Number(expected&&!actual);report.added+=Number(!expected&&actual);
    report.pen+=Number(expected);
  }
  assert(report.missing+report.added<=pathLimit[key],key+' paint '+JSON.stringify(report));
  return report;
}

async function save(b,base,file,outName) {
  const events = b.events.length;
  await b.click(point(await byId(b,43540)));
  await b.click(point(await byLabel(b,'Save','menuitem')));
  const saved = await until(()=>b.events.slice(events).find(e=>e.method==='Network.responseReceived'
    && e.params.response.url.startsWith(base+'/api/file/save')), 'trusted File Save');
  assert.equal(saved.params.response.status,200);
  const path=join(out,outName);
  await copyFile(file,path);
  return path;
}
const selected = async (base,id) => until(async()=>JSON.stringify(await pull(base,'selection')).includes(JSON.stringify(id)),
  'real canvas click selects '+id,6500);
function networkCount(gate) {
  const {delivered,blocked}=gate.result();
  return {delivered:delivered.length,blocked:blocked.length};
}
const xy=(origin,x,y)=>[origin[0]/dpr+x,origin[1]/dpr+y];
async function control(b,matches,label) {
  for(let n=0;n<4;n++) {
    await b.stable();
    const values=await nodes(b);
    const item=values.find(v=>v.box && v.box[1]>=58 && v.box[3]<=height-9 && matches(v));
    if(item) return item;
    if(n===3) {
      await writeFile(join(out,'controls-'+label.replace(/[^a-z0-9]/gi,'-')+'.json'),JSON.stringify(values));
      assert.fail('missing visible '+label);
    }
    await b.cdp('Input.dispatchMouseEvent',{
      type:'mouseWheel',x:width-86,y:height-110,deltaX:0,deltaY:310,
    });
  }
}
async function choose(b,label,value) {
  const row=await control(b,n=>n.label===label || n.label?.startsWith(label+',') || n.label?.startsWith(label+':'),label);
  await b.click(point(row));
  await b.click(point(await control(b,n=>['option','menuitem','button'].includes(n.role)
    && (n.label===value || n.label?.split(/[, :]+/).at(-1)===value),value)));
}

const boxesSaved=await withManagedProject(server,pkg,({base,file})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const document=async()=>(await pull(base,'document')).document;
  const first=await document();
  for(const [,id] of shapes) assert.equal(node(first,id).stroke.dashPlacement,'boxSideFit');
  const start=await until(()=>canvas(b,boxAnchors,'boxes-editor'),'both box anchors');
  receipts.boxes.initial=Object.fromEntries(shapes.map(p=>[p[0],boxPaint(start,p)]));
  assert(match(at(start,368*dpr,54*dpr),[51,170,34]));
  assert(!match(at(start,380*dpr,54*dpr),[51,170,34]));
  await b.click(xy(start.origin,50,49));
  await selected(base,'r263-rect-137');
  await b.drag(xy(start.origin,157,111),xy(start.origin,174,123));
  await until(async()=>{
    const n=node(await document(),'r263-rect-137');
    return n.width===154 && n.height===103;
  },'trusted corner resize from 137 by 91 to 154 by 103');
  await b.click(xy(start.origin,430,410));
  await b.stable();
  const resized=await until(()=>canvas(b,boxAnchors,'boxes-resized'),'anchors after resize');
  receipts.boxes.resized=boxPaint(resized,['154x103','r263-rect-137',20,20,154,103]);
  const path=await save(b,base,file,'box-saved.pen');
  assert.equal(node(JSON.parse(await readFile(path,'utf8')),'r263-rect-137').stroke.dashPlacement,'boxSideFit');
  receipts.boxes.network=networkCount(gate);
  return path;
}),marked(fixture,'.pen',boxAnchors));

await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const reopened=node((await pull(base,'document')).document,'r263-rect-137');
  assert.deepEqual([reopened.width,reopened.height,reopened.stroke.dashPlacement],[154,103,'boxSideFit']);
  const cold=await until(()=>canvas(b,boxAnchors,'boxes-cold'),'native box loaded in a new browser');
  receipts.boxes.cold=boxPaint(cold,['154x103','r263-rect-137',20,20,154,103]);
  gate.result();
}),boundCopy(boxesSaved));

const pathSaved=await withManagedProject(server,pkg,({base,file})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const id='r262-path', readPath=async()=>node((await pull(base,'document')).document,id);
  const start=await until(()=>canvas(b,pathAnchors,'path-mounted'),'both path anchors');
  const clickPath=async align=>{
    const offset=align==='inside'?2:align==='outside'?-2:0;
    await b.click(xy(start.origin,17,10+offset));
    await selected(base,id);
  };
  let currentCap='none', currentAlign='center';
  for(const key of pathKeys) {
    const [cap,align]=key.split('-');
    if (cap!==currentCap || align!==currentAlign) {
      await clickPath(currentAlign);
      if(cap!==currentCap) await choose(b,'Cap',cap[0].toUpperCase()+cap.slice(1));
      if(align!==currentAlign) await choose(b,'Position',align[0].toUpperCase()+align.slice(1));
      await until(async()=>{
        const {stroke}=await readPath();
        return stroke.align===align && stroke.cap===cap;
      },'true Inspector commit '+key);
      currentCap=cap;currentAlign=align;
      await b.click(xy(start.origin,105,68));
    }
    await b.stable();
    const snapshot=await until(()=>canvas(b,pathAnchors,'path-'+key),'closed pose '+key);
    receipts.closed[key]=await pathPaint(snapshot,key);
  }
  await clickPath(currentAlign);
  await choose(b,'Position','Inside');
  await until(async()=>(await readPath()).stroke.align==='inside','Inside commit before Undo test');
  await b.key('Escape');
  await b.key('z','KeyZ',2);
  await until(async()=>(await readPath()).stroke.align==='outside','Undo restores previous Position');
  await b.key('z','KeyZ',10);
  await until(async()=>(await readPath()).stroke.align==='inside','Redo restores Inside');
  const path=await save(b,base,file,'path-saved.op');
  const saved=node(JSON.parse(await readFile(path,'utf8')),id);
  assert.deepEqual([saved.stroke.align,saved.stroke.cap,saved.stroke.dashPattern],['inside','round',[13,8]]);
  receipts.closed.undoRedoSave=true;
  receipts.closed.network=networkCount(gate);
  return path;
}),marked(join(native,'none-center.op'),'.op',pathAnchors));

await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
  const gate=await mount(b,base);
  const reopened=node((await pull(base,'document')).document,'r262-path');
  assert.deepEqual([reopened.stroke.align,reopened.stroke.cap,reopened.stroke.dashPattern],
    ['inside','round',[13,8]]);
  const cold=await until(()=>canvas(b,pathAnchors,'path-cold'),'closed Path loaded in a new browser');
  receipts.closed.cold=await pathPaint(cold,'round-inside');
  gate.result();
}),boundCopy(pathSaved));

await withChrome(async b=>{
  for(const key of ['boxes',...pathKeys]) {
    const source=await readFile(join(native,key+'.svg'),'utf8');
    assert(!source.includes('<image'));
    const view=source.match(/viewBox="([^"]+)"/)[1].split(' ').map(Number);
    await b.size(Math.ceil(view[2]),Math.ceil(view[3]),dpr);
    const html='<meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+source;
    await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
    await until(()=>b.js('Boolean(document.querySelector("svg"))'),'exported vector '+key);
    await b.stable();
    const encoded=await b.shot(), shot={image:screenPng(encoded),origin:view.slice(0,2).map(v=>-v*dpr)};
    await writeFile(join(out,'svg-'+key+'.png'),Buffer.from(encoded,'base64'));
    if(key==='boxes') receipts.svg.boxes=Object.fromEntries(shapes.map(p=>[p[0],boxPaint(shot,p)]));
    else receipts.svg[key]=await pathPaint(shot,key);
  }
});
await writeFile(join(out,'receipt.json'),JSON.stringify(receipts,null,2)+'\n');
console.log(JSON.stringify(receipts));
