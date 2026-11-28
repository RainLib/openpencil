// Only the compositor PNG is decoded. No application runtime or camera
// fields are consulted. Bounds encode visible pixels, never hidden edges.
import { writeFile } from 'node:fs/promises';
import { evaluate } from '../r27-presentation/capture.mjs';
import { palette } from './matrix.mjs';

function channels(hex) { return hex.slice(1).match(/../g).map(x=>parseInt(x,16)); }
const colors=Object.fromEntries(Object.entries(palette).map(([k,v])=>[k,channels(v)]));

async function decode(data, colors, mask) {
  const pic=await createImageBitmap(new Blob([Uint8Array.from(atob(data),x=>x.charCodeAt(0))]));
  const canvas=new OffscreenCanvas(pic.width,pic.height);
  const ctx=canvas.getContext('2d',{willReadFrequently:true});
  ctx.drawImage(pic,0,0);
  const {width:w,height:h,data:bytes}=ctx.getImageData(0,0,pic.width,pic.height);
  pic.close();
  const keys=Object.keys(colors), rows=keys.map(()=>({x:w,y:h,r:0,b:0,n:0}));
  const colorsRgb=keys.map(key=>colors[key]);
  const sx=innerWidth/w,sy=innerHeight/h;
  for (let y=0;y<h;y++) {
    if(mask?.strict&&(y*sy<mask.top||y*sy>=mask.bottom))continue;
    const panelBand=mask && (mask.strict||y*sy>=mask.top);
    const min=panelBand ? Math.ceil(mask.left/sx):0;
    const max=panelBand ? Math.min(w,Math.floor(mask.right/sx)):w;
    for(let x=min,i=(y*w+x)*4;x<max;x++,i+=4) {
      for (let j=0;j<rows.length;j++) {
        const [r,g,b]=colorsRgb[j];
        if(Math.abs(bytes[i]-r)>3 || Math.abs(bytes[i+1]-g)>3 || Math.abs(bytes[i+2]-b)>3) continue;
        const q=rows[j];
        q.x=Math.min(q.x,x); q.y=Math.min(q.y,y); q.r=Math.max(q.r,x+1); q.b=Math.max(q.b,y+1);q.n++;
      }
    }
  }
  return Object.fromEntries(rows.map(({x,y,r,b,n},j)=>[keys[j],{
    bounds:[x*sx,y*sy,r*sx,b*sy],area:n*sx*sy
  }]).filter(([,v])=>v.area>=6));
}

export async function photograph(browser, file, mask=null) {
  const {data}=await browser.call('Page.captureScreenshot',{format:'png',fromSurface:true,captureBeyondViewport:false});
  if (file) await writeFile(file,Buffer.from(data,'base64'));
  return evaluate(browser,`(${decode})(${JSON.stringify(data)},${JSON.stringify(colors)},${JSON.stringify(mask)})`);
}

// Use only clean open-canvas anchor pictures to infer camera translation.
// Two expected-size edges certify a full axis. For viewport clips, the
// opposite non-viewport edge can still certify the underlying translation.
export function translation(plates, boards, zoom, [w,h]) {
  const candidates=[[],[]];
  for(const [id,{bounds:[x,y,r,b]}] of Object.entries(plates)) {
    const rect=boards[id];
    for(const [axis,a,c,limit] of [[0,x,r,w],[1,y,b,h]]) {
      const dim=rect[axis+2]*zoom;
      if(Math.abs(c-a-dim)<=1.6) candidates[axis].push(a-rect[axis]*zoom);
      else if(a<=1 && c<limit-1) candidates[axis].push(c-dim-rect[axis]*zoom);
      else if(c>=limit-1 && a>1) candidates[axis].push(a-rect[axis]*zoom);
    }
  }
  if(candidates.some(c=>!c.length || Math.max(...c)-Math.min(...c)>2.5)) return null;
  return candidates.map(c=>c.reduce((a,b)=>a+b,0)/c.length);
}

const nearestOrder=(values,rev=false)=>Object.entries(values).sort((a,b)=>rev?b[1]-a[1]:a[1]-b[1]).map(e=>e[0]);

export function rank(boards, pan, zoom, view, visible, order) {
  const [w,h]=view;
  const mid=[w/2,h/2];
  const full={},centres={},edges={},covers={},exposed={},contains=[];
  for(const [id,[bx,by,bw,bh]] of Object.entries(boards)) {
    const x=bx*zoom+pan[0], y=by*zoom+pan[1], r=x+bw*zoom, b=y+bh*zoom;
    full[id]=[x,y,r,b];
    centres[id]=Math.hypot((x+r)/2-mid[0],(y+b)/2-mid[1]);
    edges[id]=Math.hypot(Math.max(x-mid[0],0,mid[0]-r),Math.max(y-mid[1],0,mid[1]-b));
    covers[id]=Math.max(0,Math.min(r,w)-Math.max(x,0))*Math.max(0,Math.min(b,h)-Math.max(y,0));
    exposed[id]=visible[id]?.area??0;
    if(edges[id]===0) contains.push(id);
  }
  const raw=nearestOrder(covers,true).filter(k=>covers[k]>0);
  const ink=nearestOrder(exposed,true).filter(k=>exposed[k]>0);
  return {projected:full, rawArea:covers, exposedArea:exposed, distanceToCenter:centres,distanceToRect:edges,
    center:nearestOrder(centres),edge:nearestOrder(edges),raw,ink,contains,
    firstVisibleRaw:order.find(k=>covers[k]>0)??null,firstVisibleExposed:order.find(k=>exposed[k]>0)??null};
}

export function rimDestination(projected, [w,h]) {
  return Object.values(projected).map(([l,t,r,b])=>[
    r<48?48-r:l>w-48?w-48-l:0,
    b<48?48-b:t>h-48?h-48-t:0,
  ]).sort((a,b)=>Math.hypot(...a)-Math.hypot(...b))[0];
}
