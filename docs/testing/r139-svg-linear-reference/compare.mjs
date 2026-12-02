// Independent SVG scalar projection and reconstruction of the observed Pen wire.
import assert from 'node:assert/strict';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const mul = ([a,b,c,d,e,f],[u,v,w,x,y,z]) =>
  [a*u+c*v,b*u+d*v,a*w+c*x,b*w+d*x,a*y+c*z+e,b*y+d*z+f];
const point = ([a,b,c,d,e,f],[x,y]) => [a*x+c*y+e,b*x+d*y+f];
const inverse = ([a,b,c,d,e,f]) => {
  const det=a*d-b*c;
  return [d/det,-b/det,-c/det,a/det,(c*f-d*e)/det,(b*e-a*f)/det];
};
const boxMatrix = ([x,y,w,h]) => [w,0,0,h,x,y];
const vector = (a,b) => a.map((n,i)=>n-b[i]);
const dot = (a,b) => a.reduce((sum,n,i)=>sum+n*b[i],0);
const mid = ([a,b]) => a.map((n,i)=>(n+b[i])/2);
const pair = (c,d) => [-0.5,0.5].map(s=>c.map((n,i)=>n+s*d[i]));
const between = ([a,b],p) => {
  const d=vector(b,a);
  return dot(vector(p,a),d)/dot(d,d);
};
const rgb = hex => {
  const chars=hex.slice(1);
  const full=chars.length===3?[...chars].map(s=>s+s).join(''):chars;
  return [0,2,4].map(i=>parseInt(full.slice(i,i+2),16));
};
const error = (a,b) => Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
const maxError = (rows, a, b) =>
  rows.every(row=>row[a] && row[b]) ? Math.max(...rows.map(row=>error(row[a],row[b]))) : null;
function paint(stops,t) {
  const i=stops.findIndex(([position])=>position>=t);
  if(i===0)return rgb(stops[0][1]);
  if(i===-1)return rgb(stops.at(-1)[1]);
  const [[a,ca],[b,cb]]=stops.slice(i-1,i+1);
  const frac=(t-a)/(b-a), from=rgb(ca), to=rgb(cb);
  return from.map((n,j)=>Math.round(n+(to[j]-n)*frac));
}

const FRACTIONS = [[0.06,0.5],[0.23,0.2],[0.23,0.8],[0.5,0.5],[0.73,0.2],[0.73,0.8],[0.9,0.58]];

function comparePath(name, reference, copy, svgShot, penShot, dpr) {
  const path=reference.paths[name+'-path'], svg=reference.gradients[name];
  const localBox=boxMatrix(path.local), screenBox=boxMatrix(path.screen);
  const geometryToScreen=mul(path.ctm, svg.units==='objectBoundingBox'
    ? mul(localBox,svg.transform) : svg.transform);
  const geometricEnds=svg.line.map(p=>point(geometryToScreen,p));
  const screenToGeometry=inverse(geometryToScreen);
  const sourceT=p=>between(svg.line,point(screenToGeometry,p));

  // Preserve the native SVG scalar field in the AABB, not just its endpoint images.
  const uvT=p=>sourceT(point(screenBox,p)), intercept=uvT([0,0]);
  const boxCovector=[uvT([1,0])-intercept,uvT([0,1])-intercept];
  const normalizedCenter=point(inverse(screenBox),mid(geometricEnds));
  const equivalentBoxVector=boxCovector.map(v=>v/dot(boxCovector,boxCovector));
  const svgBoxLine=pair(normalizedCenter,equivalentBoxVector);

  const node=copy?.nodes?.length===1 ? copy.nodes[0] : null;
  const fill=node && [node.fill].flat().find(f=>f?.type==='gradient' && (f.gradientType??'linear')==='linear');
  const stops=fill?.colors?.map(s=>[s.position,s.color]);
  const penBox=node?.type==='path'?[node.x??0,node.y??0,node.width,node.height]:null;
  let penLine, penT, penEnds;
  if(penBox && fill && stops?.length) {
    const center=[fill.center?.x??0.5,fill.center?.y??0.5], length=fill.size?.height??1;
    const angle=(fill.rotation??0)*Math.PI/180;
    penLine=pair(center,[-Math.sin(angle)*length,-Math.cos(angle)*length]);
    const penToUv=inverse(boxMatrix(penBox));
    penT=p=>between(penLine,point(penToUv,p));
    penEnds=penLine.map(p=>point(boxMatrix(penBox),p));
  }

  const samples=FRACTIONS.map(fraction=>{
    const p=point(path.ctm,point(localBox,fraction)), pixel=p.map(n=>Math.floor(n*dpr));
    const sampledAt=pixel.map(n=>(n+0.5)/dpr); // Center of the actual device pixel.
    return {
      css:sampledAt, chromium:[...svgShot.pixel(...pixel)], pen:[...penShot.pixel(...pixel)],
      svgT:sourceT(sampledAt), penT:penT?.(sampledAt),
      svgPrediction:paint(reference.stops,sourceT(sampledAt)),
      penPrediction:penT&&paint(stops,penT(sampledAt)),
    };
  });
  return {
    chromiumBox:path.screen, penBox, boxError:penBox?error(penBox,path.screen):null,
    stopsMatch:!!stops && stops.length===reference.stops.length &&
      stops.every(([pos,color],i)=>pos===reference.stops[i][0] && error(rgb(color),rgb(reference.stops[i][1]))===0),
    svgGeometricEndsCss:geometricEnds, svgPaintEquivalentBoxLine:svgBoxLine,
    penBoxLine:penLine, penEndsCss:penEnds,
    geometricEndError:penEnds?Math.max(...penEnds.map((p,i)=>error(p,geometricEnds[i]))):null,
    samples,
    maxChannelError:{
      penVsChromium:maxError(samples,'pen','chromium'),
      chromiumVsSvgPrediction:maxError(samples,'chromium','svgPrediction'),
      penVsCopiedGeometry:maxError(samples,'pen','penPrediction'),
    },
  };
}

export function compare(chromium, pen, penShot, dpr) {
  const a=screenPng(chromium.screenshot), b=screenPng(penShot);
  for(const shot of [a,b])assert.deepEqual([shot.width,shot.height],[230*dpr,138*dpr]);
  return Object.fromEntries(['outside','diagonal','transformed'].map(name=>[
    name,comparePath(name,chromium.geometry,pen.copies[name],a,b,dpr),
  ]));
}
