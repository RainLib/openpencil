// Compare two different closed-dash constructions with the same Pen pixels.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const root=resolve(process.argv[2]??fileURLToPath(new URL('reference',import.meta.url)));
const out=resolve(process.argv[3]??'target/pen-alignment-workspace/r262-oracle');
await mkdir(out,{recursive:true});
const live=JSON.parse(await readFile(join(root,'path','receipt.json'),'utf8'));
const {geometry:[left,top,w,h],crop:[cx,cy,viewW,viewH]}=live.paint['none-center'];
assert.equal(live.dpr,2);
const dpr=live.dpr, x=left-cx, y=top-cy;
const dash=13, gap=8, weight=4, period=dash+gap, length=2*(w+h);
const corners=[[x,y],[x+w,y],[x+w,y+h],[x,y+h]];
const breaks=[0,w,w+h,2*w+h,length];
const directions=[[1,0],[0,1],[-1,0],[0,-1]];
const normals=directions.map(([u,v])=>[-v,u]);
const round=v=>Number(v.toFixed(7));
const emit=points=>points.map((p,i)=>(i===0?'M':'L')+p.map(round).join(' ')).join('');
const base=emit(corners)+'Z';

function segmentation() {
  const pieces=[];
  for(let at=0;at<length;at+=period) pieces.push([at,Math.min(at+dash,length)]);
  if(pieces.length>1&&pieces.at(-1)[1]===length) {
    const wrap=pieces.pop();
    wrap[1]+=pieces.shift()[1];
    pieces.push(wrap);
  }
  return pieces;
}

// Cut the original contour first. Parallel-translate each resulting side
// and join offset supporting lines at a vertex within the same dash.
function shifted(amount) {
  const point=(s,e,k)=>corners[e].map((v,i)=>v+(s-breaks[e])*directions[e][i]+k*normals[e][i]);
  return segmentation().map(([begin,end])=>{
    const segments=[];
    for(let cycle=0;cycle<=1;cycle++) for(let e=0;e<4;e++){
      const a=Math.max(begin,cycle*length+breaks[e]);
      const b=Math.min(end,cycle*length+breaks[e+1]);
      if(a<b) segments.push({cycle,e,a,b});
    }
    const first=segments[0], last=segments.at(-1);
    const points=[point(first.a-first.cycle*length,first.e,amount)];
    for(let k=1;k<segments.length;k++){
      const e=segments[k].e, prev=(e+3)%4;
      points.push(corners[e].map((v,i)=>v+amount*(normals[e][i]+normals[prev][i])));
    }
    points.push(point(last.b-last.cycle*length,last.e,amount));
    return emit(points);
  }).join('');
}

function capCenters(amount) {
  const point=(s,first)=>{
    const d=s%length || (first?0:length);
    const e=directions.findIndex((_,i)=>first?d<breaks[i+1]:d<=breaks[i+1]);
    assert(e>=0);
    return corners[e].map((v,i)=>round(v+(d-breaks[e])*directions[e][i]+amount*normals[e][i]));
  };
  return segmentation().flatMap(([begin,end])=>[point(begin,true),point(end,false)]);
}

function model(cap,pos,kind) {
  const attrs=`fill="none" stroke="#6419e6" stroke-linecap="${cap}" stroke-linejoin="miter"`;
  if(kind==='offset') {
    return `<path d="${shifted(pos==='inside'?2:pos==='outside'?-2:0)}" ${attrs} stroke-width="${weight}"/>`;
  }
  const exclude=pos==='outside';
  const clip=exclude?`M0 0H${viewW}V${viewH}H0Z${base}`:base;
  const defs=pos==='center'?'':`<defs><clipPath id="clip"><path d="${clip}" clip-rule="evenodd"/></clipPath></defs>`;
  const part=pos==='center'?'':' clip-path="url(#clip)"';
  const stem=kind==='stem-caps';
  const centerWidth=pos==='center'?weight:2*weight;
  const lead=stem?attrs.replace('stroke-linecap="round"','stroke-linecap="butt"'):attrs;
  const path=`<path d="${base}" ${lead} stroke-width="${centerWidth}" stroke-dasharray="${dash} ${gap}"/>`;
  const caps=stem?capCenters(pos==='inside'?2:pos==='outside'?-2:0)
    .map(([u,v])=>`<circle cx="${u}" cy="${v}" r="2" fill="#6419e6"/>`).join(''):'';
  return defs+`<g${part}>${path}${caps}</g>`;
}

function mask(image) {
  assert.deepEqual([image.width,image.height],[viewW*dpr,viewH*dpr]);
  const result=[];
  for(let i=0;i<image.height;i++) for(let j=0;j<image.width;j++){
    const k=image.pixel(j,i);
    result.push([100,25,230].every((v,n)=>Math.abs(v-k[n])<=3));
  }
  return result;
}
function compare(actual,expected) {
  const width=viewW*dpr, sum={added:0,missing:0,straight:0,corner:0};
  for(let i=0;i<actual.length;i++) {
    if(actual[i]===expected[i]) continue;
    if(actual[i]) sum.added++; else sum.missing++;
    const xy=[i%width/dpr,Math.floor(i/width)/dpr];
    if(corners.some(([u,v])=>Math.abs(xy[0]-u)<weight+2&&Math.abs(xy[1]-v)<weight+2)) sum.corner++;
    else sum.straight++;
  }
  return sum;
}

const results={dpr,geometry:live.paint['none-center'].geometry,crop:[cx,cy,viewW,viewH],checks:{}};
await withChrome(async b=>{
  await b.size(viewW,viewH,dpr);
  await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
  for(const cap of ['butt','round']) for(const pos of ['center','inside','outside']) {
    const key=(cap==='butt'?'none':cap)+'-'+pos;
    const ref=screenPng((await readFile(join(root,'path',`canvas-${key}.png`))).toString('base64'));
    const expected=mask(ref);
    results.checks[key]={pen:expected.filter(Boolean).length};
    const kinds=pos==='center'?['offset']:['offset','clip'];
    if(cap==='round')kinds.push('stem-caps');
    for(const kind of kinds) {
      const svg=`<svg width="${viewW}" height="${viewH}">${model(cap,pos,kind)}</svg>`;
      const html='<meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+svg;
      await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
      await until(()=>b.js('Boolean(document.querySelector("svg"))'),'vector oracle');
      await b.stable();
      const data=await b.shot();
      const actual=mask(screenPng(data));
      results.checks[key][kind]={paint:actual.filter(Boolean).length,...compare(actual,expected)};
      await writeFile(join(out,`oracle-${key}-${kind}.png`),Buffer.from(data,'base64'));
    }
  }
});
await writeFile(join(out,'oracle-receipt.json'),JSON.stringify(results,null,2)+'\n');
console.log(JSON.stringify(results));
