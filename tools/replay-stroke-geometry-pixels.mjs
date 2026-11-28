// Measure viewport-space coverage from untouched captures on a white board.
import {screenPng} from './replay-editor-pixels.mjs';

export function strokePixels(data, dpr, box, points, paper=255) {
  const {width,height,pixel}=typeof data==='string'?screenPng(data):data;
  const [x,y,w,h]=box.map(v=>Math.round(v*dpr));
  if(x<0||y<0||x+w>width||y+h>height)throw Error('stroke sample is offscreen');
  // For black over white this is effective alpha coverage, not the PNG's
  // alpha channel (the browser screenshot flattened the artboard).
  const coverage=(sx,sy)=>Math.max(0,Math.round((paper-pixel(sx,sy)[0])*255/paper));
  const rows=[];
  let full=0,partial=0,sum=0,x0=w,y0=h,x1=-1,y1=-1;
  for(let j=0;j<h;j++){
    const row=[];
    for(let i=0;i<w;i++){
      const alpha=coverage(x+i,y+j);
      row.push(alpha);
      sum+=alpha;
      if(alpha>0){
        x0=Math.min(x0,i);y0=Math.min(y0,j);x1=Math.max(x1,i);y1=Math.max(y1,j);
        if(alpha===255)full++; else partial++;
      }
    }
    rows.push(row);
  }
  const probes=Object.fromEntries(Object.entries(points).map(([name,[sx,sy]])=>[
    name,coverage(Math.floor(sx*dpr),Math.floor(sy*dpr)),
  ]));
  return {box,dpr,paper,extent:x1<0?null:[x+x0,y+y0,x+x1+1,y+y1+1],full,partial,sum,probes,rows};
}

export function corners(x,y,zoom=1) {
  return {
    box:[x-14*zoom,y-14*zoom,14*zoom,14*zoom],
    points:{white:[x-13.5*zoom,y-13.5*zoom],miterOnly:[x-11.5*zoom,y-11.5*zoom],roundNotBevel:[x-7.5*zoom,y-7.5*zoom],band:[x-2*zoom,y-2*zoom]},
  };
}

export function capEnd(x,y,direction) {
  return {
    box:[direction<0?x-14:x,y-14,14,28],
    points:{white:[x+direction*13.5,y-13.5],extension:[x+direction*8,y-.5],corner:[x+direction*10,y-10]},
  };
}
