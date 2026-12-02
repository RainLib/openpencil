import {writeFile} from 'node:fs/promises';
import assert from 'node:assert/strict';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {palette} from './matrix.mjs';

const colors=Object.entries(palette).map(([id,hex])=>[id,Buffer.from(hex.slice(1),'hex')]);

// Read opaque interiors only. Near-blue antialiasing from unrelated
// selection handles can otherwise give C a false extremum. Ignore runs
// thinner than two physical pixels, and crop out panel thumbnails.
export function ink(png,view,mask) {
  const {width,height,pixel}=screenPng(png),[w,h,dpr]=view;
  assert.deepEqual([width,height],[w*dpr,h*dpr]);
  const x0=Math.ceil((mask?.left??0)*dpr),x1=Math.floor((mask?.right??w)*dpr);
  const y0=Math.ceil((mask?.top??0)*dpr),y1=Math.floor((mask?.bottom??h)*dpr);
  const boxes=colors.map(()=>[Infinity,Infinity,-1,-1,0]);
  for(let y=y0;y<y1;y++) {
    let previous=-1,start=x0;
    for(let x=x0;x<=x1;x++) {
      const p=x<x1?pixel(x,y):null;
      let current=-1;
      if(p)for(let c=0;c<colors.length;c++) {
        const v=colors[c][1];
        if(p[0]===v[0]&&p[1]===v[1]&&p[2]===v[2]){current=c;break;}
      }
      if(current===previous)continue;
      if(previous>=0&&x-start>=2) {
        const q=boxes[previous];
        q[0]=Math.min(q[0],start);q[1]=Math.min(q[1],y);
        q[2]=Math.max(q[2],x);q[3]=y+1;q[4]+=x-start;
      }
      start=x;previous=current;
    }
  }
  return Object.fromEntries(boxes.flatMap(([x,y,r,b,n],i)=>n>=6*dpr*dpr?
    [[colors[i][0],{bounds:[x,y,r,b].map(v=>v/dpr),area:n/dpr**2}]]:[]));
}

export async function photograph(cdp,view,mask,file) {
  const {data}=await cdp('Page.captureScreenshot',{format:'png',fromSurface:true,captureBeyondViewport:false});
  const bytes=Buffer.from(data,'base64');
  if(file)await writeFile(file,bytes);
  return ink(bytes,view,mask);
}
