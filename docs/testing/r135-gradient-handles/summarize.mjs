#!/usr/bin/env node
// Verify the raw probe receipts and assemble small, unannotated pixel crops.
import assert from 'node:assert/strict';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { deflateSync } from 'node:zlib';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const [raw,out]=process.argv.slice(2);
assert(raw&&out,'Usage: node summarize.mjs RAW OUT');
const cases=['lifecycle','start','end','endFree','center','fillCenter','firstStop','heldEscape','openUndo'];
const dpr=2;
const grips=['start','end','firstStop','lastStop'];
const originalFill={
  type:'gradient', gradientType:'linear', enabled:true, rotation:-90,
  size:{height:1},
  colors:[{color:'#08bb68',position:0},{color:'#d92bfc',position:1}],
  center:{y:0},
};
const firstTap=[0.375,-15/44];
const stripes=[[10,8],[30,4],[30,17],[32,8],[58,8]];
const scale=p=>p.map(n=>n*dpr);
const round=n=>+n.toFixed(10);
const near=(a,b)=>assert(Math.abs(a-b)<1e-9,a+' vs '+b);
const fill=node=>node?.fill??null;
const nodeGeom=n=>[n.type,n.x,n.y,n.width,n.height,n.geometry];

function endpoints(wire,norm=false) {
  const {fill:{rotation=0,center:{x=.5,y=.5}={},size:{height=1}={}},width,height:h}=wire;
  const r=rotation*Math.PI/180;
  const half=[-Math.sin(r)*height/2,-Math.cos(r)*height/2];
  return [-1,1].map(sign=>[x+sign*half[0],y+sign*half[1]]).map(
    p=>norm?p:[p[0]*width,p[1]*h]);
}

function rgbFor(p,[a,b],colors) {
  const d=b.map((v,i)=>v-a[i]);
  const t=Math.max(0,Math.min(1,d.reduce((s,v,i)=>s+v*(p[i]-a[i]),0)/d.reduce((s,v)=>s+v*v,0)));
  return colors[0].map((v,i)=>Math.round(v+t*(colors[1][i]-v)));
}

const read=(root,name)=>readFile(join(root,name+'.json'),'utf8').then(JSON.parse);
const image=(root,name)=>readFile(join(root,name+'.png')).then(b=>screenPng(b.toString('base64')));
const rgb=(img,[x,y])=>[...img.pixel(x,y)];
const light=p=>Math.min(...p)>220 && Math.max(...p)-Math.min(...p)<30;
const vacated=stage=>stage.paint.every(p=>p.join(',')==='24,24,27');
const covers=([x,y],[l,t,w,h])=>x>=l&&x<=l+w&&y>=t&&y<=t+h;

function barProbe(img,r) {
  const [x,y]=scale(r.points.center);
  const band=[-3,-2,-1,0,1,2,3].map(d=>rgb(img,[x,y+d]));
  const line=band.filter(light).length>0;
  const tips=grips.map(key=>rgb(img,scale(r.points[key])));
  return {line,centerBand:band,gripCenters:tips};
}

async function lifecycle(root,r) {
  assert.deepEqual(r.escapedWire,r.originalWire);
  const wanted={
    artwork:false,selected:false,editor:true,'hover-guide-midpoint':true,'hover-fill-midpoint':true,
    'hover-exit':true,'nested-escape':true,escape:false,
    'empty-canvas':false,'inspector-name':false,'inspector-folded':false,'inspector-reopened':false,
    deselected:false,
  };
  const states={};
  for(const [tag,stage] of Object.entries(r.steps)) {
    const img=await image(root,tag);
    const probe=barProbe(img,r);
    if(tag in wanted)assert.equal(probe.line,wanted[tag],'neutral guide at '+tag);
    const covered=!!stage.nested && covers(r.points.center,stage.nested);
    if(tag==='nested' && !covered)assert(probe.line,'unoccluded nested picker kept the line');
    const previewPixel=rgb(img,scale([r.points.center[0],r.points.firstStop[1]+5]));
    if(tag==='hover-fill-midpoint')assert.deepEqual(previewPixel,[163,163,164]);
    else if(['editor','hover-guide-midpoint','hover-exit'].includes(tag))
      assert.deepEqual(previewPixel,[24,24,27],'no colored midpoint preview at '+tag);
    states[tag]={
      guide:covered?'occluded':probe.line,centerBand:probe.centerBand,gripCenters:probe.gripCenters,
      previewPixel,
      selectedPath:!!stage.name,gradientEditor:stage.gradient?.box??null,
      nestedPicker:stage.nested??null,fields:stage.gradient?.fields??null,
      inspectorDisclosure:stage.inspectorControl??null,
      focus:stage.active,
      inputs:stage.inputs.map(([,value])=>value),pixels:stage.paint??null,pngSha256:stage.pngSha256,
    };
  }
  for(const tag of ['selected','inspector-name','inspector-folded','inspector-reopened'])
    assert(states[tag].selectedPath && !states[tag].gradientEditor,tag);
  assert(!states['empty-canvas'].selectedPath && !states['empty-canvas'].gradientEditor);
  return states;
}

function geometryModel(img,r) {
  const n=r.dragWire;
  const colors=n.fill.colors.map(stop=>[...Buffer.from(stop.color.slice(1),'hex')]);
  const [left,top]=r.artworkOrigin.map((v,i)=>v+[n.x,n.y][i]);
  const samples=stripes.map(([x,y])=>{
    const physical=[x+.25,y+.25]; // Center of the chosen device pixel at DPR2.
    return {
      local:[x,y],observed:rgb(img,scale([left+x,top+y])),
      normalized:rgbFor([physical[0]/n.width,physical[1]/n.height],endpoints(n,true),colors),
      physical:rgbFor(physical,endpoints(n),colors),
    };
  });
  const maxError=key=>Math.max(...samples.flatMap(s=>s.observed.map((c,i)=>Math.abs(c-s[key][i]))));
  const normalizedMaxError=maxError('normalized'), physicalMaxError=maxError('physical');
  assert(normalizedMaxError<=4 && physicalMaxError>25,{normalizedMaxError,physicalMaxError});
  return {samples,normalizedMaxError,physicalMaxError};
}

function geometryCase(r) {
  const {originalWire:o,dragWire:a,undoWire:u,redoWire:v,exercise:k,steps:s}=r;
  const before=o.fill;
  assert.deepEqual(nodeGeom(o),['path',22,98,68,22,'M0 0l68 0 0 22-68 0 0-22z']);
  assert.deepEqual(before,originalFill);
  assert.equal(r.cursors.start[1],'grab');
  assert.equal(r.cursors.end[1],'grab');
  assert.equal(r.cursors.center[1],'default');
  assert.equal(r.cursors.fillCenter[1],'copy');
  const route=r.trace.slice(r.drag.traceFrom,r.drag.traceTo);
  assert.deepEqual(route.find(e=>e[0]==='pointerdown')?.slice(1,3),r.drag.from);
  assert.deepEqual(route.find(e=>e[0]==='pointerup')?.slice(1,3),r.drag.to);
  if(a) {
    assert.equal(a.id,o.id,'copy after the gesture retained the actual layer ID');
    assert.deepEqual(nodeGeom(o),nodeGeom(a),'did not author a node transform');
  }
  if(['start','end','endFree'].includes(k)) {
    assert.deepEqual(a.fill.colors,before.colors,'geometry drag did not move or recolor a stop');
    assert.deepEqual(s['drag-released'].inputs,s.editor.inputs,'inspector node fields stay intact');
    assert.deepEqual(s['drag-released'].gradient.fields,s.editor.gradient.fields);
    assert(s['drag-escape'].name && !s['drag-escape'].gradient,'Escape dismissed the editor without deselection');
    for(const [i,p] of endpoints(a).entries()){
      const expect={start:[[-17,-15],[68,0]],end:[[0,0],[86,22]],endFree:[[0,0],[86,31]]}[k][i];
      p.forEach((x,j)=>near(x,expect[j]));
    }
  }
  if(k==='start'){
    near(a.fill.center.x,firstTap[0]);near(a.fill.center.y,firstTap[1]);
  }
  if(k==='center'){
    assert.deepEqual(a.fill,before,'midpoint drag was not a fill edit');
    assert(!s['drag-released'].name && !s['drag-released'].gradient,'midpoint press dismissed and deselected');
    assert(vacated(s.undo) && !u,'Undo removes the import only when the midpoint did not edit');
  }
  if(k==='fillCenter'){
    const {colors,...geom}=a.fill;
    const {colors:originals,...initial}=before;
    assert.deepEqual(geom,initial);
    assert.deepEqual(colors.slice(0,2),originals);
    assert.deepEqual(colors[2],{color:'#7173b2',position:47/68});
  }
  if(k==='firstStop') {
    assert.deepEqual(a.fill,{...before,colors:[{...before.colors[0],position:.25},before.colors[1]]});
    assert.equal(s['drag-released'].gradient.fields[0],'25%');
  }
  if(k==='heldEscape') {
    assert(s['drag-held'].gradient && !s['held-escape'].gradient && s['held-escape'].name);
    assert.deepEqual(s['held-escape'].paint,s['drag-released'].paint);
    near(a.fill.center.x,firstTap[0]);near(a.fill.center.y,firstTap[1]);
  }
  if(k==='openUndo') {
    assert(s['undo-open'].gradient && s['undo-open'].name);
    assert(u,'one Undo in the editor leaves the imported Path');
  }
  if(u)assert.deepEqual(u.fill,before,'Undo restores the exact authored fill');
  if(v&&a)assert.deepEqual(v.fill,a.fill,'Redo restores the gesture wire');
  return {
    from:r.drag.from,to:r.drag.to,route,copyContextClicks:r.trace.filter(e=>e[0]==='contextmenu').map(e=>e.slice(1,3)),
    after:fill(a),undo:u?'matches baseline rich Copy':null,redo:(v&&a)?'matches edited rich Copy':null,
    segmentInPath:a&&endpoints(a).map(p=>p.map(round)),
    undoRemovedImport:vacated(s.undo??s['undo-open']),
    frames:Object.fromEntries(Object.entries(s).filter(([tag])=>tag.startsWith('drag-')||tag.includes('undo')||
      tag==='redo'||tag==='held-escape').map(([tag,stage])=>[tag,{
        selectedPath:!!stage.name,gradientEditor:!!stage.gradient,fields:stage.gradient?.fields??null,
        inspectorValues:stage.inputs.map(([,value])=>value),pixels:stage.paint??null,pngSha256:stage.pngSha256,
      }])),
  };
}

// RGB PNG writer. Crops are unscaled device pixels with three-pixel dividers.
function png(width,height,readPixel) {
  const int=n=>{const out=Buffer.alloc(4);out.writeUInt32BE(n);return out;};
  const chunk=(name,data)=>{
    const tagged=Buffer.concat([Buffer.from(name),data]);
    let crc=0xffffffff;
    for(const byte of tagged) {
      crc^=byte;
      for(let i=0;i<8;i++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return Buffer.concat([int(data.length),tagged,int((~crc)>>>0)]);
  };
  const stride=width*3+1, data=Buffer.alloc(height*stride);
  for(let y=0;y<height;y++)for(let x=0;x<width;x++) {
    const loc=y*stride+x*3+1;
    const p=readPixel(x,y);
    data[loc]=p[0];data[loc+1]=p[1];data[loc+2]=p[2];
  }
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),
    chunk('IHDR',Buffer.concat([int(width),int(height),Buffer.from([8,2,0,0,0])])),
    chunk('IDAT',deflateSync(data,{level:9})),chunk('IEND',Buffer.alloc(0))]);
}

async function sheet(rows,name) {
  const [w,h]=scale([130,83]), sep=3;
  const imageBytes=png(rows[0].length*(w+sep)-sep,rows.length*(h+sep)-sep,(x,y)=>{
    const tile=rows[Math.floor(y/(h+sep))][Math.floor(x/(w+sep))];
    const col=x%(w+sep),row=y%(h+sep);
    return col<w&&row<h ? tile.img.pixel(tile.x+col,tile.y+row) : [90,90,99];
  });
  await writeFile(join(out,name+'.png'),imageBytes);
}

const result={}, lifeTiles=[], dragTiles=[];
await mkdir(out,{recursive:true});
for(const name of ['wide','narrow']) {
  const root=join(raw,name);
  const receipts=Object.fromEntries(await Promise.all(cases.map(async k=>[k,await read(join(root,k),'receipt')])));
  const life=receipts.lifecycle;
  assert.deepEqual(life.view,[name==='wide'?1100:760,760,2]);
  for(const r of Object.values(receipts)) {
    const net=r.network;
    assert.equal(net.applicationOrProviderRequestsDelivered,0);
    assert(net.staticGets>1 && net.publicEditorChunk);
    assert(r.offlineBeforeImport);
    assert.equal(r.steps.editor.zoom,'100%');
    assert.deepEqual(r.fileChooser.events.map(e=>[e.kind,e.trusted]),[['input',true],['change',true]]);
  }
  const stages=await lifecycle(join(root,'lifecycle'),life);
  const edits=Object.fromEntries(cases.slice(1).map(k=>[k,geometryCase(receipts[k])]));
  for(const k of ['start','end','endFree']) {
    const img=await image(join(root,k),'drag-released');
    const tipPixels=edits[k].segmentInPath.map(p=>
      rgb(img,scale(p.map((v,i)=>v+receipts[k].points.start[i]))));
    assert.deepEqual(tipPixels,[[255,255,255],[255,255,255]],'wire reconstructs both white grip centers');
    edits[k].tipPixels=tipPixels;
  }
  edits.start.paintModel=geometryModel(await image(join(root,'start'),'drag-escape'),receipts.start);
  result[name]={
    view:life.view,browser:life.browser,fixture:life.fixture,importInput:life.fileChooser.events,
    offlineBeforeImport:true,
    publicEditorChunk:life.network.publicEditorChunk,
    staticGets:Object.fromEntries(cases.map(k=>[k,receipts[k].network.staticGets])),
    applicationOrProviderRequestsDelivered:0,
    origin:life.artworkOrigin,points:life.points,cursors:life.cursors,cursorSweep:life.cursorSweep,
    sidebar:life.steps.editor.sidebar,visibleLayerRows:life.steps.editor.rows.length,
    states:stages,edits,
  };
  const tile=async(k,tag)=>{
    const [x,y]=scale(receipts[k].points.start);
    return {x:x-58,y:y-54,img:await image(join(root,k),tag)};
  };
  lifeTiles.push(await Promise.all(['selected','editor','hover-fill-midpoint','nested-escape','escape','empty-canvas']
    .map(tag=>tile('lifecycle',tag))));
  dragTiles.push(await Promise.all(['start','end','endFree','center','fillCenter','firstStop'].map(k=>tile(k,'drag-released'))));
}
await sheet(lifeTiles,'lifecycle');
await sheet(dragTiles,'gestures');

function compact({states,edits,...meta}) {
  const rows=obj=>Object.entries(obj).map(([key,v])=>'      '+JSON.stringify(key)+': '+JSON.stringify(v)).join(',\n');
  return '{\n'+Object.entries(meta).map(([k,v])=>'    '+JSON.stringify(k)+': '+JSON.stringify(v)).join(',\n')+
    ',\n    "states": {\n'+rows(states)+'\n    },\n    "edits": {\n'+rows(edits)+'\n    }\n  }';
}
await writeFile(join(out,'evidence.json'),'{\n  "initialFill": '+JSON.stringify(originalFill)+
  ',\n  "wide": '+compact(result.wide)+',\n  "narrow": '+compact(result.narrow)+'\n}\n');
