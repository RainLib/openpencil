// Compare a locally saved editor import and a registered 2x crop with real Pen.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const RGB_TOLERANCE=2, BOX_TOLERANCE=0.001, END_TOLERANCE=0.02;
const deviation=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
const visit=nodes=>nodes.flatMap(node=>[node,...visit(node.children??[])]);
const hex=value=>value.toLowerCase().replace(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/,'#$1$1$2$2$3$3');

export async function reference(lane) {
  assert(['r139','isolates'].includes(lane),'select r139 or isolates');
  return JSON.parse(await readFile(new URL(lane+'/receipt.json',import.meta.url)));
}

export function checkImport(receipt, doc, crop) {
  const image=screenPng(crop.toString('base64')), dpr=receipt.view[2];
  assert.deepEqual([image.width,image.height],[230*dpr,138*dpr],'use a registered 100% DPR2 artwork crop');
  for(const [x,y] of [[0,0],[222*dpr,130*dpr]]) {
    for(let dy=0;dy<8*dpr;dy++)for(let dx=0;dx<8*dpr;dx++)
      assert(deviation([...image.pixel(x+dx,y+dy)],[21,159,136])<=1,'crop markers must be unobscured');
  }
  const all=visit(doc.pages?.flatMap(p=>p.children??[])??doc.children??[]);
  const frames=all.filter(n=>n.name===receipt.fixture.name&&n.type==='frame');
  assert.equal(frames.length,1,'find the one editable imported frame by its filename');
  const [frame]=frames;
  assert.deepEqual([frame.width,frame.height],[230,138]);
  const paths=visit(frame.children??[]);
  const results={};
  for(const [id, expected] of Object.entries(receipt.comparison)) {
    const matching=paths.filter(p=>p.name===id+'-path'&&p.type==='path');
    assert.equal(matching.length,1,'find one editable '+id+'-path');
    const [node]=matching, box=[node.x??0,node.y??0,node.width,node.height];
    assert(deviation(box,expected.penBox)<=BOX_TOLERANCE,id+' Path box');
    assert.equal(node.rotation??0,0,id+' geometry should be baked into the Path');
    assert.equal(node.fill?.length,1,id+' one authored fill');
    const [fill]=node.fill;
    assert.equal(fill.type,'linear_gradient',id+' editable Linear rather than an image or flat fill');
    const {center,length}=fill.boxGeometry??{};
    assert(center?.length===2&&center.every(Number.isFinite)&&Number.isFinite(length)&&length>0
      &&Number.isFinite(fill.angle),id+' valid explicit geometry');
    const theta=fill.angle*Math.PI/180;
    const d=[Math.sin(theta)*length,-Math.cos(theta)*length];
    const ends=[-0.5,0.5].map(k=>center.map((v,i)=>box[i]+(v+k*d[i])*box[i+2]));
    const endpointError=deviation(ends.flat(),expected.penEndsCss.flat());
    assert(endpointError<=END_TOLERANCE,id+' Pen endpoint mismatch: '+endpointError);
    const authored=receipt.chromium.gradients[id].stops;
    assert.equal(fill.stops?.length,authored.length,id+' authored stop count');
    for(const [i,[offset,color]] of authored.entries()) {
      assert(Math.abs(fill.stops[i].offset-offset)<=1e-7,id+' source stop fraction');
      assert.equal(hex(fill.stops[i].color),hex(color),id+' source stop RGB');
    }
    const pixelError=Math.max(...expected.samples.map(({css,pen})=>
      deviation([...image.pixel(...css.map(v=>Math.floor(v*dpr)))],pen)));
    assert(pixelError<=RGB_TOLERANCE,id+' Pen pixel mismatch: '+pixelError);
    results[id]={endpointError,pixelError};
  }
  return results;
}

if(process.argv[1] && import.meta.url===pathToFileURL(resolve(process.argv[1])).href) {
  const [lane,file,png]=process.argv.slice(2);
  assert(file&&png,'Usage: node check-pen-import.mjs r139|isolates SAVED.op REGISTERED-DPR2.png');
  const receipt=await reference(lane);
  console.log(JSON.stringify(checkImport(receipt,JSON.parse(await readFile(file,'utf8')),await readFile(png))));
}
