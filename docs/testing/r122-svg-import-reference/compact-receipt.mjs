// Preserve the measured facts, not the raw disposable browser transcript.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {publicPenBoot} from '../r118-model-picker/network.mjs';

const [penPath,oraclePath]=process.argv.slice(2);
assert(penPath&&oraclePath,'Usage: node compact-receipt.mjs PEN_JSON ORACLE_JSON');
const pen=JSON.parse(await readFile(penPath,'utf8'));
const oracle=JSON.parse(await readFile(oraclePath,'utf8'));
assert(pen.imported&&!pen.error);
assert.equal(pen.sha256,oracle.sha256);
assert(pen.input.every(event=>event.trusted));
assert(pen.network.delivered.every(([method,origin,path,kind])=>
  publicPenBoot(new URL(origin+path),method,kind) || (method==='GET'&&origin==='https://app.pen.dev'&&
    /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(path))));

const {stage,paint}=pen;
const fields=s=>Object.fromEntries(s.inputs.filter(row=>/^[XYWH]$/.test(row.context)).map(row=>[row.context,Number(row.value)]));
const selected=name=>{
  const s=stage[name], index=s.layers.findIndex(row=>row.selected==='true');
  assert(index>=0,name);
  return {layerIndex:index,name:s.layers[index].label,box:fields(s),
    rotation:s.inputs.find(x=>x.value.endsWith('°'))?.value??null,
    paintValues:s.inputs.filter(x=>/^[A-Fa-f0-9]{6}$/.test(x.value)).map(x=>x.value)};
};
const points=(...keys)=>Object.fromEntries(keys.map(key=>[key,{
  at:paint.pixels[key].at,pen:paint.pixels[key].rgb,nativeSvg:oracle.pixels[key].rgb,
}]));
const stops=stage['gradient-stops'];
assert(stops.lines.includes('Stops'));
const values=stops.inputs.map(row=>row.value);
const firstStop=values.indexOf('0%');
assert(firstStop>=0);
const editableStops=[values.slice(firstStop,firstStop+3),values.slice(firstStop+3,firstStop+6)];

const cases={
  overlap:{lower:selected('under-selected'),upper:selected('overlap-selected'),moveUndo:pen.edit,
    pixels:points('under','overlap','over')},
  viewBox:{source:oracle.geometry.viewBox,standaloneRootMatrix:oracle.geometry.rootMatrix,
    penFrameXYWH:fields(stage.import),originMarker:selected('origin-selected'),endMarker:selected('end-selected'),
    combinedMarkerPaintBounds:paint.bounds.teal,pixels:points('origin','end')},
  group:{standaloneScreenMatrix:oracle.geometry.objects['rotated-group'].matrix,
    penPurple:selected('group-purple-selected'),penLime:selected('group-lime-selected'),
    sourceGroupLayerPresent:stage.expanded.layers.some(row=>row.label==='rotated-group'||Number(row.level)>2),
    pixels:points('groupPurple','groupLime')},
  gradient:{model:stops.lines.find(line=>line==='Linear'),target:selected('gradient-selected'),
    editableStops,pixels:points('gradientLeft','gradientMid','gradientRight')},
  clipPath:{outsidePointPenSelection:selected('clip-outside-selected'),
    targetPaintBoundsPen:paint.bounds.pink,expectedClippedBounds:[139,101,30,20],pixels:points('clipInside','clipOutside')},
};
const result={fixtureSha256:pen.sha256,viewport:pen.view,penImport:{
  signedOut:stage.blank.signIn,untitled:stage.blank.untitled,controls:['Primitives','Import Image or SVG…'],
  chooser:pen.chooser,fileEvents:pen.input.filter(e=>e.files.length),
  observedPublicEntry:pen.network.delivered.find(x=>/\/page-\w+\.js$/.test(x[2]))?.[2],
  docNotSynced:stage['gradient-stops'].lines.includes('Not synced'),
  trustedEvents:pen.input.length,publicStaticGets:pen.network.delivered.length,
  blockedAtRequestStage:pen.network.blocked.length,applicationOrProviderRequestsDelivered:0,
  frameTree:stage.expanded.layers.map(r=>[r.label,Number(r.level),r.expanded]),
  artworkScreenOrigin:paint.origin,zoom:stage.canvas.controls.find(r=>r.label==='Zoom level')?.text,
},cases};
process.stdout.write(JSON.stringify(result,null,2)+'\n');
