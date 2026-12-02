// Verify guest receipts and publish only the relevant synthetic design states.
import assert from 'node:assert/strict';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { sha } from '../r124-gradient-inspector/browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const [raw,out]=process.argv.slice(2);
assert(raw&&out,'Usage: node summarize.mjs RAW OUT');
const r=JSON.parse(await readFile(join(raw,'pen.json')));
assert(!r.error,'the guest replay must finish');
assert.equal(r.origin,'https://app.pen.dev');
assert(r.offlineBeforeInput&&r.network.editorChunk&&r.network.staticGets>1);
assert.equal(r.network.deliveredServiceRequests,0);
assert.equal(r.states['00-empty'].tree.length,0);
const [w,h,dpr]=r.view;
const load=async tag=>{
  const bytes=await readFile(join(raw,tag+'.png'));
  assert.equal(sha(bytes),r.states[tag].pngSha256);
  const img=screenPng(bytes.toString('base64'));
  assert.deepEqual([img.width,img.height],[w*dpr,h*dpr]);
  return {img,bytes};
};
const fields=s=>s.controls.filter(n=>n.box[0]>1065&&('value' in n||n.label==='Context'))
  .map(({tag,label,box,value,placeholder,expanded})=>({tag,label,box,value,placeholder,expanded}));
const owner=(s,name)=>s.controls.find(n=>n.tag==='INPUT'&&n.value===name&&n.box[1]<90);
const fold=(tag,name)=>{
  const s=r.states[tag];
  assert(owner(s,name));
  const c=fields(s).find(n=>n.label==='Context'), draft=fields(s).find(n=>n.placeholder==='Context information');
  assert.equal(c.expanded,'true');
  assert(draft&&draft.tag==='TEXTAREA','Context really shows an editable description field');
  return {name,nameBox:owner(s,name).box,context:c,description:draft,
    inputs:fields(s).filter(n=>n.value).map(n=>[n.value,n.box]),pngSha256:s.pngSha256};
};
const frame=fold('02-frame-context-expanded','R141 Screen A');
const button=fold('07-button-context-expanded','R141 Button A');
const menu=tag=>r.states[tag].controls.filter(n=>n.role?.startsWith('menuitem'))
  .map(({label,box,disabled,expanded})=>({label,box,disabled,expanded}));
assert(!menu('09-app-menu').some(n=>/^(file|open file|new page|open [.]pen)$/i.test(n.label)));
const layers=r.states['11-layers'].tree.map(({label,level,box})=>({name:label,level:+level,box}));
assert.deepEqual(layers.map(n=>[n.name,n.level]),[
  ['R141 Screen B',1],['R141 Button B',2],['R141 Screen A',1],['R141 Button A',2],
]);
const paletteSource='R141 Button A';
assert(owner(r.states['10-palette-source-selected'],paletteSource));
const queries=Object.fromEntries(Object.entries(r.queries).map(([q,entry])=>{
  assert.equal(entry.value,q);
  assert(r.events.some(e=>e.type==='beforeinput'&&e.data===q));
  return [q,{text:entry.text,options:entry.options.map(n=>[n.label,!n.disabled])}];
}));
for(const key of ['prototype','hotspot','interaction','connector','transition','duration','new page','add page','switch page'])
  assert.equal(queries[key].options.length,0,`no exposed palette row for ${key}`);

const badgePoint=r.badge.point;
const start=r.events.findLastIndex(e=>e.type==='pointerdown'&&e.at?.every((v,i)=>v===badgePoint[i]));
const end=r.events.findIndex((e,i)=>i>start&&e.type==='pointerup');
const drag=r.events.slice(start,end+1);
assert(start>=0&&end>start&&drag.filter(e=>e.type==='pointermove'&&e.buttons===1).length===6);
assert(owner(r.states['05-frame-badge-release'],'R141 Screen A'));
assert.deepEqual(r.states['03-frame-badge-click'].paint,r.states['04-frame-badge-held-over-b'].paint);
assert.deepEqual(r.states['04-frame-badge-held-over-b'].paint,r.states['05-frame-badge-release'].paint);
const left=await load('03-frame-badge-click'), held=await load('04-frame-badge-held-over-b');
const gap=[badgePoint[0]+18,235,r.states['04-frame-badge-held-over-b'].paint[1].bounds[0]-4,360];
let changed=0;
for(let x=gap[0]*dpr;x<gap[2]*dpr;x++)for(let y=gap[1]*dpr;y<gap[3]*dpr;y++){
  const a=left.img.pixel(x,y), z=held.img.pixel(x,y);
  if(a.some((n,i)=>z[i]!==n))changed++;
}
assert.equal(changed,0,'the measured badge-drag gap did not acquire a canvas line');

const slides=r.states['12-slides'].tree.map(({label,text,box})=>({name:label,index:text,box}));
assert.deepEqual(slides.map(x=>x.name),['R141 Screen A','R141 Screen B']);
const present=tag=>{
  const s=r.states[tag];
  return {controls:s.controls.filter(n=>/slide|present|previous|next/i.test(n.label))
    .map(n=>({label:n.label,box:n.box,disabled:n.disabled})),paint:s.paint,pngSha256:s.pngSha256};
};
const presentation={...r.presentation,slides,
  selectionBeforePresent:r.states['12-selected-slide-row'].tree.map(n=>[n.label,n.selected==='true']),
  start:present('13-present-start'),afterButtonClick:present('14-present-button-click'),
  afterNextControl:present('15-present-next'),exit:present('16-exited-presentation')};
if(r.states['13-present-previous'])presentation.previousControl=present('13-present-previous');
await mkdir(out,{recursive:true});
const screenshots={
  'pen-context':'02-frame-context-expanded','pen-badge-held':'04-frame-badge-held-over-b',
  'pen-slides':'12-slides','pen-next-slide':'15-present-next',
};
for(const [file,tag] of Object.entries(screenshots))await writeFile(join(out,file+'.png'),(await load(tag)).bytes);
const result={view:r.view,browser:r.browser,capturedAt:r.capturedAt,origin:r.origin,
  offlineBeforeInput:r.offlineBeforeInput,network:r.network,trustedEventCount:r.events.length,frame,button,
  layers,badge:{...r.badge,drag,gapCss:gap,gapChangedDevicePixels:changed},
  sourceContextMenu:menu('08-button-context-menu'),appMenu:menu('09-app-menu'),paletteSource,queries,presentation,
  screenshotSha256:Object.fromEntries(Object.entries(screenshots).map(([file,tag])=>[file+'.png',r.states[tag].pngSha256])),
};
const compact=(value,depth=0)=>{
  if(!value||typeof value!=='object'||depth>=3)return JSON.stringify(value);
  const pad='  '.repeat(depth+1);
  const rows=Array.isArray(value)?value.map(v=>pad+compact(v,depth+1)):
    Object.entries(value).map(([k,v])=>pad+JSON.stringify(k)+': '+compact(v,depth+1));
  return (Array.isArray(value)?'[':'{')+'\n'+rows.join(',\n')+'\n'+'  '.repeat(depth)+(Array.isArray(value)?']':'}');
};
await writeFile(join(out,'pen.json'),compact(result)+'\n');
console.log('Verified public guest Layers, Context, palette, held canvas probe and Slides readback.');
