import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {canvasInk,screenPng,sha,stable,until,ui} from '../r107-move-selection/browser-lib.mjs';

export const views={wide:[1298,1029,2],narrow:[820,900,2]};
export const firstDelta=[35,22], finalDelta=[60,42];
export const outside=[100,173];
export const add=(p,d)=>p.map((v,i)=>v+d[i]);
export const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
export const points=([[l,t],b])=>({blank:[l+112,t+66],corner:b.slice(2)});
export const fields=u=>Object.fromEntries(['X','Y','W','H'].flatMap(label=>{
  const f=u.fields.find(f=>f.near===label||f.label===label);
  return f?[[label,{value:f.value,disabled:f.disabled}]]:[];
}));
export const penCount=u=>u.status?parseInt(u.status,10):('X' in fields(u)?1:0);
export const geometry=nodes=>nodes.map(n=>[n.x,n.y,n.width,n.height]);
export const originalGeometry=[[-196,-132,100,60],[-65,-52,58,40]];
// Hover/selection outlines can consume one CSS pixel of the fill mask.
export const movedInk=(a,b)=>a.some((box,i)=>box.some((v,j)=>Math.abs(v-b[i][j])>2));
export const translated=(delta)=>originalGeometry.map(([x,y,w,h])=>[x+delta[0],y+delta[1],w,h]);
export const resized=([dx,dy])=>{
  const [sx,sy]=[1+dx/189,1+dy/120];
  return [[-196,-132,Math.round(100*sx),Math.round(60*sy)],
    [-196+131*sx,-132+80*sy,Math.round(58*sx),Math.round(40*sy)]];
};
export function nearGeometry(seen,want) {
  assert.equal(seen.length,want.length);
  for(const [i,row] of want.entries())for(const [j,v] of row.entries())
    assert(Math.abs(seen[i][j]-v)<.001,`${JSON.stringify(seen)} expected ${JSON.stringify(want)}`);
}

export const installPointerAudit=b=>b.js(`(() => {
  const trace=window.r114=[];
  function record(e){ trace.push({t:e.type,ms:Math.round(performance.now()*10)/10,
    trusted:e.isTrusted,online:navigator.onLine,focused:document.hasFocus(),hidden:document.hidden,
    key:e.key??null,buttons:e.buttons??null,type:e.pointerType??null,xy:e.clientX===undefined?null:[e.clientX,e.clientY],
    windowTarget:e.target===window,target:e.target?.tagName??null,captured:e.target?.hasPointerCapture?.(e.pointerId)??null}); }
  for(const t of ['pointerdown','pointermove','pointerup','pointercancel','gotpointercapture','lostpointercapture',
    'keydown','keyup','focus','blur','visibilitychange']) addEventListener(t,record,true);
})()`);

function chromeInk(image, boxes, dpr) {
  const [a,b]=boxes;
  const [l,t,r,z]=[a[0],a[1],b[2],b[3]];
  const rgbAt=(x,y)=>image.pixel(x,y);
  const blue=([r,g,b])=>r===61&&g===153&&b===255;
  const white=([r,g,b])=>r>=250&&g>=250&&b>=250;
  const count=([x,y,r,b],color)=>{
    let hits=0;
    for(let j=Math.round(y*dpr);j<Math.round(b*dpr);j++)
      for(let i=Math.round(x*dpr);i<Math.round(r*dpr);i++)hits+=Number(color(rgbAt(i,j)));
    return hits;
  };
  const mid=(l+r)*.5;
  return {blueNearPair:count([l-10,t-10,r+10,z+12],blue),
    whiteAtCorners:[[l,t],[r,t],[r,z],[l,z]].map(([x,y])=>count([x-4,y-4,x+4,y+4],white)),
    chipBlue:count([mid-56,z+4,mid+56,z+28],blue)};
}

export async function snapshot(b,dir,tag,viewport,engine,readAuthor,settle=stable) {
  await settle(b);
  const u=await ui(b), png=await b.shot(), image=screenPng(png);
  const {rectangles}=canvasInk(image,viewport);
  assert.equal(rectangles.length,2,`${tag}: ${JSON.stringify(rectangles)}`);
  const trace=await b.js(`({n:r114.length,focus:document.hasFocus(),hidden:document.hidden,
    canvas:getComputedStyle(document.querySelector('canvas')).cursor})`);
  if(trace.canvas.includes('url('))trace.canvas={custom:sha(trace.canvas),fallback:trace.canvas.split(',').at(-1).trim()};
  await writeFile(join(dir,tag+'.png'),Buffer.from(png,'base64'));
  return {tag,rectangles,chrome:chromeInk(image,rectangles,viewport[2]),fields:fields(u),
    ...(engine==='pen'?{selection:penCount(u),status:u.status}:await readAuthor()),...trace};
}

// Only real browser input. Keyboard Escape and a tab/window blur are different
// controls, and touchCancel measures touch only, never a mouse cancellation.
export async function mouseHeld(b,from,delta) {
  await b.move(from);
  await b.down(from);
  return mouseFurther(b,from,delta);
}
export async function mouseFurther(b,from,delta,previous=[0,0]) {
  for(let i=1;i<=4;i++) {
    await b.move(add(from,previous.map((v,j)=>v+(delta[j]-v)*i*.25)),{buttons:1});
    await b.stable();
  }
  return add(from,delta);
}
export async function blurWithHeldMouse(b,readBlurred) {
  assert(await b.js('document.hasFocus()'),'source page has focus before the browser tab switch');
  const start=await b.js('r114.length');
  const {targetId}=await b.cdp('Target.createTarget',{url:'about:blank',background:false});
  try {
    await until(()=>b.js(`!document.hasFocus() && r114.slice(${start}).some(e=>e.t==='blur'&&e.windowTarget&&e.trusted)`),'trusted window blur',3500);
    await delay(160);
    return await readBlurred();
  } finally {
    await b.cdp('Page.bringToFront');
    await until(()=>b.js('document.hasFocus()'),'source page refocus',3500);
    await b.cdp('Target.closeTarget',{targetId});
  }
}
export const touch=(b,type,pt)=>b.cdp('Input.dispatchTouchEvent',{type,
  touchPoints:pt?[{x:pt[0],y:pt[1],id:1}]:[]});
