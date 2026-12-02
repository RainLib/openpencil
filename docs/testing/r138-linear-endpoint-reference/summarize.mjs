// Verify the actual probe receipts before publishing compact JSON and DPR2 crops.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { deflateSync } from 'node:zlib';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { round, same, segment } from './session.mjs';

const [full,landmarks,out]=process.argv.slice(2);
assert(full&&landmarks&&out,'Usage: node summarize.mjs FULL_RAW LANDMARKS_RAW OUT');
const knownStops=[{color:'#08bb68',position:0},{color:'#d92bfc',position:1}];
const fields=['0%','08BB68','100','100%','D92BFC','100'];
const read=async path=>JSON.parse(await readFile(join(path,'receipt.json'),'utf8'));
const get=(r,tag)=>{
  const t=r.trials.find(t=>t.tag===tag);
  assert(t,`missing trial ${tag}`);
  return t;
};
const moved=t=>t.landed[t.grip==='start'?0:1];
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const checks=s=>Object.fromEntries(s.map(n=>[n.name,n.checked]));
const bothGrips=['start','end'];
const tile={offset:[-32,-35],size:[148,96],dpr:2,gap:3};
const compactFrame=s=>({selected:!!s.path,editor:!!s.gradient,paint:s.paint,pngSha256:s.pngSha256});

function proof(r,viewport) {
  assert.deepEqual(r.view,[viewport==='wide'?1100:760,760,2]);
  assert(r.offlineBeforeImport&&r.network.staticGets>1&&r.network.publicEditorChunk);
  assert.equal(r.network.applicationOrProviderRequestsDelivered,0);
  assert.equal(r.steps.editor.zoom,'100%');
  assert.deepEqual(r.fileChooser.events.map(e=>[e.kind,e.trusted,e.files]),
    ['input','change'].map(kind=>[kind,true,[['r122-editable-import.svg','image/svg+xml',1144]]]));
  assert.deepEqual(segment(r.originalWire),[[0,0],[68,0]]);
  assert.deepEqual(r.originalWire.fill.colors,knownStops);
  const point=e=>r.pathOrigin.map((v,i)=>round(e[i+1]-v));
  for(const t of r.trials) {
    const down=t.trace.find(e=>e[0]==='pointerdown');
    const motion=t.trace.findLast(e=>e[0]==='pointermove');
    const up=t.trace.findLast(e=>e[0]==='pointerup');
    assert.deepEqual(point(down),t.from);
    assert.deepEqual(point(motion),t.went);
    assert.deepEqual(point(up),t.releasedAt);
    assert.deepEqual(t.went,t.releasedAt);
    assert.deepEqual([down[3],motion[3],up[3]],[1,1,0]);
    assert(t.stopsMatch&&t.shapeMatches,`${viewport} ${t.tag}: the authored Path and stop data survived`);
    assert.deepEqual(segment({...r.originalWire,fill:t.rawFill}),t.landed);
    assert.deepEqual(t.rawFill.colors,knownStops);
    if(t.grip==='midpoint') {
      assert.deepEqual(t.rawFill,r.originalWire.fill);
      assert.equal(t.undo,null);
    } else {
      assert(t.otherMatches&&t.released.selectedPath&&t.closed.selectedPath);
      assert.deepEqual(t.undo,{shape:true,fill:true});
      if(t.released.editor)assert.deepEqual(t.released.fields,fields);
    }
  }
}

function edgeProof(r) {
  assert.equal(Object.keys(r.brackets).length,8);
  for(const {bracket} of Object.values(r.brackets)) {
    assert.equal(bracket.length,1);
    const [a,z]=bracket[0].map(tag=>get(r,tag));
    assert.equal(a.landing,'edge');
    assert.equal(z.landing,'free');
    assert.deepEqual([a,z].map(t=>Math.abs(t.went[1]-t.edge)),[4.75,5]);
  }
  const mid=get(r,'white-midpoint');
  assert(!mid.released.selectedPath&&!mid.released.editor);
  const esc=get(r,'escape-and-move');
  const key=esc.trace.findIndex(e=>e[0]==='keydown'&&e[4]==='Escape');
  const before=esc.trace[key-1];
  assert.equal(before?.[0],'pointermove');
  assert.deepEqual(r.pathOrigin.map((v,i)=>before[i+1]-v),[-17,-15]);
  assert.equal(before[3],1);
  assert(esc.trace.slice(key+1).some(e=>e[0]==='pointermove'&&e[3]===1));
  assert.deepEqual(esc.went,[-30,-25]);
  assert.deepEqual(esc.landed,[[-17,-15],[68,0]]);
  assert.deepEqual(esc.rawFill,get(r,'start-r135-free').rawFill);
  const states=['held','escapedHeld','movedAfterEscape','released'].map(k=>r.steps[esc.frames[k]]);
  assert.deepEqual(states.map(s=>[!!s.path,!!s.gradient]),[[true,true],[true,false],[true,false],[true,false]]);
  for(const s of states.slice(1))assert.deepEqual(s.paint,states[0].paint);
  const status=object=>({'Show pixel grid':'true','Snap to pixel grid':'true','Snap to objects':object});
  for(const [key,value] of [['settingsDefault','true'],['settingsOff','false'],['settingsRestored','true']])
    assert.deepEqual(checks(r.controls[key].actual),status(value));
  const off=r.trials.filter(t=>t.mode==='snap-to-objects-off');
  assert.equal(off.length,5);
  for(const t of off)assert.equal(t.landing,'free');
  const shifts=r.trials.filter(t=>t.modifier==='Shift');
  assert.equal(shifts.length,3);
  for(const t of shifts) {
    const plain=r.trials.find(a=>a.grip===t.grip&&a.mode==='default'&&same(a.went,t.went));
    assert.deepEqual(t.rawFill,plain?.rawFill);
    assert(t.trace.some(e=>e[0]==='keydown'&&e[4]==='Shift'));
  }
}

function centerProof(r) {
  assert.equal(r.trials.length,12);
  for(const g of bothGrips)for(const y of [6,6.25,15.75,16]) {
    const t=get(r,`${g}-center-y${y}`);
    assert.equal(moved(t)[0],t.went[0]);
    assert.equal(moved(t)[1],[6,16].includes(y)?y:11);
  }
  for(const [g,y] of [['end',6.25],['start',15.75]]) {
    const t=get(r,`${g}-center-y${y}-objects-off`);
    assert.deepEqual(moved(t),t.went);
  }
  assert.deepEqual(checks(r.controls.settingsOff.actual),{
    'Show pixel grid':'true','Snap to pixel grid':'true','Snap to objects':'false',
  });
  assert.equal(get(r,'end-bottom-above-4p75-from-below').landing,'edge');
  assert.equal(get(r,'end-bottom-above-5-from-below').landing,'free');
}

async function loadTile(root,r,tag) {
  const bytes=await readFile(join(root,tag+'.png'));
  assert.equal(sha(bytes),r.steps[tag].pngSha256,`original settled screenshot ${tag}`);
  const img=screenPng(bytes.toString('base64'));
  assert.deepEqual([img.width,img.height],r.view.slice(0,2).map(v=>v*tile.dpr));
  const p=r.pathOrigin.map((v,i)=>(v+tile.offset[i])*tile.dpr);
  return {tag,img,p};
}

// Open minus closed at the same authored pose excludes the underlying paint.
// Only use tilted samples with isolated entire color interiors.
function coloredGrip(open,closed,rgb) {
  const [w,h]=tile.size.map(v=>v*tile.dpr);
  const coords=[];
  for(let y=0;y<h;y++)for(let x=0;x<w;x++) {
    const a=open.img.pixel(open.p[0]+x,open.p[1]+y);
    const b=closed.img.pixel(closed.p[0]+x,closed.p[1]+y);
    if(rgb.every((v,i)=>a[i]===v)&&rgb.some((v,i)=>Math.abs(b[i]-v)>8))coords.push([x,y]);
  }
  const lo=[0,1].map(i=>Math.min(...coords.map(p=>p[i])));
  const hi=[0,1].map(i=>Math.max(...coords.map(p=>p[i]))+1);
  const css=(n,i)=>n/tile.dpr+tile.offset[i];
  const center=lo.map((v,i)=>css((v+hi[i])/2,i));
  assert(coords.length>=160&&coords.length<=270);
  assert(hi.every((v,i)=>v-lo[i]>=14&&v-lo[i]<=21),'compact isolated stop swatch');
  return {rgb,center,cssBox:[...lo.map(css),...(hi.map((v,i)=>(v-lo[i])/tile.dpr))],devicePixels:coords.length};
}

async function colorProof(root,r,t) {
  const open=await loadTile(root,r,t.frames.released);
  const closed=await loadTile(root,r,t.frames.closed);
  const colors=[[8,187,104],[217,43,252]].map(c=>coloredGrip(open,closed,c));
  const [a,b]=t.landed, [dx,dy]=b.map((v,i)=>v-a[i]);
  const normal=[-dy,dx].map(v=>18*v/Math.hypot(dx,dy));
  const predicted=[a,b].map(p=>p.map((v,i)=>round(v+normal[i])));
  assert(colors.every((c,j)=>c.center.every((v,i)=>Math.abs(v-predicted[j][i])<.35)));
  return {white:t.landed,colors,predicted,frames:[t.frames.released,t.frames.closed]};
}

// RGB PNG writer, using the same unscaled tiling scheme as R135.
function png(width,height,pixel) {
  const int=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n);return b;};
  const chunk=(name,data)=>{
    const tagged=Buffer.concat([Buffer.from(name),data]);
    let crc=0xffffffff;
    for(const byte of tagged) {
      crc^=byte;
      for(let i=0;i<8;i++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return Buffer.concat([int(data.length),tagged,int((~crc)>>>0)]);
  };
  const stride=width*3+1, raw=Buffer.alloc(height*stride);
  for(let y=0;y<height;y++)for(let x=0;x<width;x++) {
    const c=pixel(x,y), i=y*stride+x*3+1;
    raw[i]=c[0];raw[i+1]=c[1];raw[i+2]=c[2];
  }
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),
    chunk('IHDR',Buffer.concat([int(width),int(height),Buffer.from([8,2,0,0,0])])),
    chunk('IDAT',deflateSync(raw,{level:9})),chunk('IEND',Buffer.alloc(0))]);
}

async function sheet(rows,name) {
  const [w,h]=tile.size.map(v=>v*tile.dpr), g=tile.gap;
  const bytes=png(rows[0].length*(w+g)-g,rows.length*(h+g)-g,(x,y)=>{
    const t=rows[Math.floor(y/(h+g))][Math.floor(x/(w+g))];
    const u=x%(w+g),v=y%(h+g);
    return u<w&&v<h?t.img.pixel(t.p[0]+u,t.p[1]+v):[90,90,99];
  });
  await writeFile(join(out,name+'.png'),bytes);
  return {sha256:sha(bytes),tiles:rows.map(r=>r.map(t=>t.tag))};
}

const pack=r=>({
  view:r.view,browser:r.browser,fixture:r.fixture,offlineBeforeImport:r.offlineBeforeImport,
  fileChooser:r.fileChooser,
  network:{staticGets:r.network.staticGets,publicEditorChunk:r.network.publicEditorChunk,
    applicationOrProviderRequestsDelivered:r.network.applicationOrProviderRequestsDelivered,
    blockedRequests:Object.values(r.network.blocked).reduce((a,b)=>a+b,0)},
  pathOrigin:r.pathOrigin,originalWire:r.originalWire,controls:r.controls,brackets:r.brackets,
  frames:Object.fromEntries(Object.entries(r.steps).map(([k,v])=>[k,compactFrame(v)])),
  trials:r.trials,
});
const lanes={}, boundary=[], ownership=[];
for(const viewport of ['wide','narrow']) {
  const root=join(full,viewport);
  const [r,c]=await Promise.all([read(root),read(join(landmarks,viewport))]);
  proof(r,viewport); proof(c,viewport);
  edgeProof(r); centerProof(c);
  const band=viewport==='wide'?'end-bottom-above':'start-top-below';
  const bandTags=[4.75,5].map(d=>`${band}-${String(d).replace('.','p')}-boundary-crop`);
  const esc=get(r,'escape-and-move').frames;
  boundary.push(await Promise.all(['editor',...bandTags.map(t=>get(r,t).frames.released)].map(f=>loadTile(root,r,f))));
  const coloredStops=await Promise.all(['end-bottom-above-3-r135-near','end-bottom-below-9-r135-free']
    .map(tag=>colorProof(root,r,get(r,tag))));
  ownership.push(await Promise.all([
    coloredStops[1].frames[0],esc.held,esc.escapedHeld,esc.movedAfterEscape,get(r,'white-midpoint').frames.released,
  ].map(f=>loadTile(root,r,f))));
  lanes[viewport]={full:pack(r),landmarks:pack(c),coloredStops};
  console.log(`${viewport}: ${r.trials.length+c.trials.length} Copy trials verified, eight 4.75/5 CSS px edge brackets`);
}
await mkdir(out,{recursive:true});
const meta={schema:'r138-linear-endpoint-reference/v1',
  traceColumns:['kind','clientX','clientY','buttons','key','CDP modifier bits'],
  tile,boundary:await sheet(boundary,'boundary'),ownership:await sheet(ownership,'ownership')};
// One line per raw Copy trial. Preserve doubles and trace arrays without
// letting the checked-in receipt balloon into thousands of lines.
const compact=(value,depth=0)=>{
  if(value===null||typeof value!=='object'||Object.keys(value).length===0)return JSON.stringify(value);
  if(Array.isArray(value))return '['+value.map(v=>JSON.stringify(v)).join(',')+']';
  const indent='  '.repeat(depth+1);
  return '{\n'+Object.entries(value).map(([k,v])=>indent+JSON.stringify(k)+': '+(
    k==='trials'?'[\n'+v.map(t=>indent+'  '+JSON.stringify(t)).join(',\n')+'\n'+indent+']':
      ['controls','brackets','frames'].includes(k)?JSON.stringify(v):compact(v,depth+1)
  )).join(',\n')+'\n'+'  '.repeat(depth)+'}';
};
await writeFile(join(out,'reference.json'),compact({meta,...lanes})+'\n');
