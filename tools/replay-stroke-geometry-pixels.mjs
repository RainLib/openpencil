// Measure viewport-space coverage from untouched captures on a white board.
import {screenPng} from './replay-editor-pixels.mjs';
import {until} from './replay-layer-tree-browser.mjs';

// The mirrored controls can be ready before CanvasKit presents the first
// frame after waking, exiting a modal, or opening a file. Require the actual
// visible calibrated marker and keep that same capture for analysis.
export async function captureCalibrated(stable,shot,calibrate){
  let last;
  try {
    return await until(async()=>{
      await stable();const data=await shot(),img=screenPng(data);
      try{return {data,img,cal:calibrate(img)};}catch(error){last=error;return null;}
    },'painted calibration marker');
  }catch(error){throw Error(last?.message??error.message,{cause:error});}
}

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

// Segment-local probes, including when both screen axes change. Coverage in
// this sample is read from the capture, never derived from an ideal mask.
export function directedCapEnd(end,other,zoom=1) {
  const [x,y]=end, dx=x-other[0], dy=y-other[1], l=Math.hypot(dx,dy);
  const u=dx/l,v=dy/l;
  const at=(t,n=0)=>[x+zoom*(u*t-v*n),y+zoom*(v*t+u*n)];
  return {
    box:[x-18*zoom,y-18*zoom,36*zoom,36*zoom],
    points:{white:at(14),extension:at(8),corner:at(10,10),body:at(-6),normal:at(-6,14)},
  };
}
