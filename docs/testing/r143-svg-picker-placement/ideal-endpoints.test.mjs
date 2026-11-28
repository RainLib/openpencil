// Compare ideal (unrounded) mapped endpoints with the recorded R140 pixels.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import test from 'node:test';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {reference} from '../r140-affine-svg-reference/check-pen-import.mjs';

const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16));
function paint(stops,t) {
  const upper=stops.findIndex(([p])=>p>=t);
  if(upper<=0)return rgb(stops[upper===-1?stops.length-1:0][1]);
  const [[a,lo],[b,hi]]=stops.slice(upper-1,upper+1);
  const u=(t-a)/(b-a), right=rgb(hi);
  return rgb(lo).map((from,i)=>Math.round(from+(right[i]-from)*u));
}

for(const lane of ['r139','isolates'])test('ideal endpoint paint meets the existing R140 tolerance for '+lane,async t=>{
  const r=await reference(lane);
  for(const [id,c] of Object.entries(r.comparison)) {
    const [x,y,w,h]=c.chromiumBox;
    const uv=([u,v])=>[(u-x)/w,(v-y)/h];
    const [a,b]=c.svgGeometricEndsCss.map(uv);
    const [dx,dy]=b.map((v,i)=>v-a[i]);
    const stops=r.chromium.gradients[id].stops;
    const error=Math.max(...c.samples.map(({css,pen})=>{
      const [u,v]=uv(css);
      const scalar=((u-a[0])*dx+(v-a[1])*dy)/(dx*dx+dy*dy);
      return Math.max(...paint(stops,scalar).map((n,i)=>Math.abs(n-pen[i])));
    }));
    t.diagnostic(id+' max RGB channel delta '+error);
    assert(error<=2,id+' exceeds the existing Pen pixel tolerance');
  }
});

test('the first integrated picker crop reproduces Taffy rounding rather than Pen endpoint drift',async()=>{
  const ref=await reference('r139'), c=ref.comparison.transformed;
  const png=await readFile(new URL('rounded-pre-fix.png',import.meta.url));
  const {width,height,pixel}=screenPng(png.toString('base64'));
  assert.deepEqual([width,height],[460,276]);
  assert.deepEqual([...pixel(4,4)],[21,159,136]);
  const local=([u,v],[x,y,w,h])=>[(u-x)/w,(v-y)/h];
  const [a,b]=c.svgGeometricEndsCss.map(p=>local(p,c.chromiumBox));
  const [dx,dy]=b.map((v,i)=>v-a[i]);
  const stops=ref.chromium.gradients.transformed.stops;
  const fit=(p,box)=>{
    const [x,y]=local(p,box);
    return paint(stops,((x-a[0])*dx+(y-a[1])*dy)/(dx*dx+dy*dy));
  };
  let max=0;
  for(const {css,pen} of c.samples) {
    const actual=[...pixel(...css.map(n=>Math.floor(n*2)))];
    assert.deepEqual(actual,fit(css,[56,77,104,53]),'old crop is the rounded Path box');
    assert(fit(css,c.chromiumBox).every((v,i)=>Math.abs(v-pen[i])<=1),'fractional box matches Pen');
    max=Math.max(max,...actual.map((v,i)=>Math.abs(v-pen[i])));
  }
  assert.equal(max,3,'the first integrated capture had a real three-level residual');
});
