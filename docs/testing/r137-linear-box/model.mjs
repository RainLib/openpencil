// Independent fixture and raster oracle derived from public R135 receipts.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

export const here = (name) => fileURLToPath(new URL(name, import.meta.url));
export const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
export const hashFile = async (path) => sha(await readFile(path));
export const json = async (file) => JSON.parse(await readFile(file, 'utf8'));
export const r135 = await json(here('../r135-gradient-handles/evidence.json'));
export const viewports = [[1100,760,2],[760,760,2]];
export const frozenR134 = '345f66950289bea83d715aa9042338d870381c15a7ebd353f91c27bff69a1369';
export const frame = {id:'r137-board',name:'R137 Linear Geometry',x:64,y:96,width:216,height:170};
export const markers = [
  {id:'r137-origin',at:[0,0],rgb:[21,159,136],color:'#159f88'},
  {id:'r137-corner',at:[210,164],rgb:[255,196,78],color:'#ffc44e'},
];
export const stops = r135.initialFill.colors.map(({color,position})=>({color,offset:position}));
const stripePoints = r135.wide.edits.start.paintModel.samples.map(({local})=>local);
const rgb = (hex) => [...Buffer.from(hex.slice(1),'hex')];
const outline = (w,h) => `M 0 0 L ${w} 0 L ${w} ${h} L 0 ${h} Z`;
const near = (a,b,tol) => Number.isFinite(a) && Math.abs(a-b)<=tol;
const vectorNear = (a,b,tol) => a?.length===b.length && a.every((n,i)=>near(n,b[i],tol));

export const specs = [
  ['baseline',22,28,68,22,'baseline'],
  ['start',113,28,68,22,'start'],
  ['end',22,70,68,22,'end'],
  ['endFree',113,70,68,22,'endFree'],
  ['resized',22,112,92,44,'start'],
].map(([key,x,y,width,height,pose])=>{
  const wire = pose==='baseline'?r135.initialFill:r135.wide.edits[pose].after;
  const {x:cx=.5,y:cy=.5}=wire.center, length=wire.size.height;
  return {key,id:`r137-${key}`,name:`R137 ${key} Path`,x,y,width,height,pose,wire,
    angle:-wire.rotation,boxGeometry:{center:[cx,cy],length},
    samples:key==='resized'?[[14,16],[41,8],[41,34],[44,16],[79,16]]:stripePoints};
});

function path(s, pen) {
  const node={type:'path',id:s.id,name:s.name,x:s.x,y:s.y,width:s.width,height:s.height};
  const d=outline(s.width,s.height);
  const fill={type:'linear_gradient',angle:s.angle,stops};
  return pen ? {...node,geometry:d,fill:s.wire} : {...node,d,closed:true,fill:[fill]};
}

export function makeFixture(pen) {
  const registration=markers.map(({id,at:[x,y],color})=>({
    type:'rectangle',id,name:id,x,y,width:6,height:6,
    fill:pen?color:[{type:'solid',color}],
  }));
  const board={type:'frame',...frame,layout:'none',children:[...registration,...specs.map(s=>path(s,pen))]};
  return pen?{version:'2.26',children:[board]}:
    {version:'1.0.0',pages:[{id:'r137-page',name:'Linear geometry proof',children:[board]}]};
}

export function endpoints(s, geometry='box') {
  const radians=s.angle*Math.PI/180;
  const [cx,cy]=geometry==='legacy'?[.5,.5]:s.boxGeometry.center;
  const half=(geometry==='legacy'?1:s.boxGeometry.length)/2;
  const segment=[-1,1].map(sign=>[
    cx+sign*half*Math.sin(radians),
    cy-sign*half*Math.cos(radians),
  ]);
  return geometry==='box'?segment:segment.map(([x,y])=>[x*s.width,y*s.height]);
}

export function predict(s,local,dpr,mode='box') {
  const [a,b]=endpoints(s,mode);
  const d=b.map((v,i)=>v-a[i]);
  const p=local.map(v=>v+0.5/dpr); // The selected device pixel's centre.
  if(mode==='box') {p[0]/=s.width;p[1]/=s.height;}
  const t=Math.max(0,Math.min(1,d.reduce((acc,n,i)=>acc+n*(p[i]-a[i]),0)/d.reduce((acc,n)=>acc+n*n,0)));
  const [from,to]=stops.map(({color})=>rgb(color));
  return from.map((v,i)=>Math.round(v+t*(to[i]-v)));
}

export const delta = (a,b) => Math.max(...a.map((n,i)=>Math.abs(n-b[i])));

export function validateReference() {
  const byPose=Object.fromEntries(specs.slice(0,4).map(s=>[s.pose,s]));
  for(const lane of ['wide','narrow']) {
    const record=r135[lane];
    for(const pose of ['start','end','endFree']) {
      const s=byPose[pose], edit=record.edits[pose];
      assert.deepEqual(s.wire,edit.after);
      assert(s.wire.enabled);
      assert.deepEqual(s.wire.colors,r135.initialFill.colors);
      endpoints(s,'physical').forEach((p,i)=>
        assert(vectorNear(p,edit.segmentInPath[i],1e-10),`${lane} ${pose} recovers the measured grips`));
    }
    for(const {local,observed,normalized,physical} of record.edits.start.paintModel.samples) {
      assert.deepEqual(predict(byPose.start,local,2),normalized);
      assert.deepEqual(predict(byPose.start,local,2,'physical'),physical);
      assert(delta(observed,normalized)<=1);
    }
    for(const pose of ['baseline','start','end','endFree']) {
      const measured=pose==='baseline'?record.states.artwork.pixels:record.edits[pose].frames['drag-escape'].pixels;
      [[10,8],[30,8],[58,8]].forEach((at,i)=>
        assert(delta(predict(byPose[pose],at,2),measured[i])<=2,`${lane} ${pose}: ${at}`));
    }
  }
  const geometryCases=specs.filter(s=>s.pose!=='baseline');
  for(const s of geometryCases) {
    const separations=s.samples.map(at=>delta(predict(s,at,2),predict(s,at,2,'physical')));
    assert(Math.max(...separations)>=25,`${s.key}: reject physical endpoint reuse`);
  }
}

const roots = (d) => d.pages?.[0]?.children ?? d.children ?? [];
export function canonical(document, mode) {
  const board=roots(document).find(n=>n.id===frame.id);
  assert(board?.type==='frame' && board.name===frame.name, 'authored frame retained');
  assert.deepEqual([board.x,board.y,board.width,board.height],[frame.x,frame.y,frame.width,frame.height]);
  assert.equal(board.children.length,specs.length+markers.length,'no hidden non-editable fallback geometry');
  return specs.map(s=>{
    const node=board.children.find(n=>n.id===s.id);
    assert(node?.type==='path' && node.name===s.name,`${s.key}: real, named, editable Path`);
    assert.deepEqual([node.x,node.y,node.width,node.height],[s.x,s.y,s.width,s.height],s.key);
    assert.equal(node.rotation??0,0,s.key);
    assert.equal(node.opacity??1,1,s.key);
    assert.equal(node.d,outline(s.width,s.height),s.key);
    assert(Array.isArray(node.fill)&&node.fill.length===1,s.key);
    const [fill]=node.fill;
    assert.equal(fill.type,'linear_gradient',s.key);
    assert.equal(fill.opacity??1,1,s.key);
    assert.deepEqual(fill.stops,stops,s.key);
    assert(near(fill.angle,s.angle,mode==='box'?1e-11:1e-5),`${s.key}: ${fill.angle} != ${s.angle}`);
    if(mode==='box') {
      assert(vectorNear(fill.boxGeometry?.center,s.boxGeometry.center,1e-12),`${s.key}: missing or changed normalized center`);
      assert(near(fill.boxGeometry?.length,s.boxGeometry.length,1e-12),`${s.key}: missing or changed normalized length`);
    } else assert(!Object.hasOwn(fill,'boxGeometry'),`${s.key}: old angle-only records must not acquire box geometry`);
    return {id:node.id,name:node.name,at:[node.x,node.y],size:[node.width,node.height],fill};
  });
}

export function raster(image,origin,dpr,mode,only=specs) {
  return Object.fromEntries(only.map(s=>{
    const samples=s.samples.map(at=>{
      const screen=at.map((v,i)=>Math.round(origin[i]+dpr*(v+[s.x,s.y][i])));
      assert(screen[0]>=0 && screen[0]<image.width && screen[1]>=0 && screen[1]<image.height,`${s.key}: off-screen sample ${screen}`);
      const actual=[...image.pixel(...screen)];
      const local=screen.map((v,i)=>(v-origin[i])/dpr-[s.x,s.y][i]);
      const expected=predict(s,local,dpr,mode);
      const normalized=predict(s,local,dpr,'box');
      const physical=predict(s,local,dpr,'physical');
      return {at,screen,centerLocal:local.map(v=>v+.5/dpr),actual,expected,normalized,physical};
    });
    const modelMax=Math.max(...samples.map(p=>delta(p.actual,p.expected)));
    const physicalMax=Math.max(...samples.map(p=>delta(p.actual,p.physical)));
    const boxMax=Math.max(...samples.map(p=>delta(p.actual,p.normalized)));
    assert(modelMax<=2,`${s.key} ${mode} max error ${modelMax}: ${JSON.stringify(samples)}`);
    if(mode==='box' && s.pose!=='baseline') {
      assert(physicalMax>=24,`${s.key}: pixels do not separate the two projections (${physicalMax})`);
    }
    return [s.key,{modelMax,physicalMax,boxMax,samples}];
  }));
}

export const sampledRgb = (rasterSamples) => Object.fromEntries(Object.entries(rasterSamples)
  .map(([key,record])=>[key,record.samples.map(sample=>sample.actual)]));
