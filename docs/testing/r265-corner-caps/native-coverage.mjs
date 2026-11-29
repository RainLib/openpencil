// Estimate the stroke coverage independently of the reference SVG's fill.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

assert.equal(process.argv.length, 3, 'node native-coverage.mjs NATIVE_CAPTURE');
const here=fileURLToPath(new URL('.',import.meta.url));
const native=resolve(process.argv[2]);
const spec=JSON.parse(readFileSync(join(here,'reference.json'),'utf8'));
const load=file=>screenPng(readFileSync(file).toString('base64'));
const ink=[100,25,230];
const delta=(a,b)=>ink.map((_,i)=>a[i]-b[i]);
const dot=(a,b)=>a.reduce((sum,x,i)=>sum+x*b[i],0);
const fit=bg=>{
  const direction=delta(ink,bg), length=dot(direction,direction);
  return p=>Math.max(0,Math.min(1,dot(delta(p,bg),direction)/length));
};
const pixels=n=>n*spec.dpr;
const [width,height]=spec.shapeSize;
const isInside=(shape,x,y)=>{
  const u=x/spec.dpr-10, v=y/spec.dpr-10;
  return u>=0&&u<width&&v>=0&&v<height&&(shape==='rectangle'||u<27||v<12);
};

const summary={cases:spec.cases.length,compared:0,aboveTwoPercent:0,
  aboveHalf:0,peakGap:0,meanGap:0};
for(const {id,shape} of spec.cases){
  const pen=load(join(here,'reference',id+'.png'));
  const skia=load(join(native,id+'-native.png'));
  assert.deepEqual([pen.width,pen.height],spec.crop.map(pixels),id);
  assert.deepEqual([skia.width,skia.height],[pen.width,pen.height],id);
  // The fixtures have integer boundaries and use flat backgrounds. The
  // reference rectangle is filled, while the native harness isolates stroke.
  const outside=fit(pen.pixel(0,0)), inside=fit(pen.pixel(pixels(17),pixels(17)));
  const isolate=fit(skia.pixel(0,0));
  for(let y=0;y<pen.height;y++)for(let x=0;x<pen.width;x++){
    const sample=isInside(shape,x,y)?inside:outside;
    const gap=Math.abs(sample(pen.pixel(x,y))-isolate(skia.pixel(x,y)));
    summary.compared++;
    summary.aboveTwoPercent+=Number(gap>0.02);
    summary.aboveHalf+=Number(gap>=0.5);
    summary.peakGap=Math.max(summary.peakGap,gap);
    summary.meanGap+=gap;
  }
}
summary.meanGap/=summary.compared;
console.log(JSON.stringify(summary,null,2));
