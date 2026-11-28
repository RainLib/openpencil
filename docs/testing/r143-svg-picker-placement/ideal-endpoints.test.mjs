// Compare ideal (unrounded) mapped endpoints with the recorded R140 pixels.
import assert from 'node:assert/strict';
import test from 'node:test';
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
