#!/usr/bin/env node
// Exercise the mounted CanvasKit editor, not a standalone shader surface.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,dir,mode='verify',wheel='measured']=process.argv.slice(2);
assert(bundle&&dir&&['verify','baseline'].includes(mode)&&['measured','legacy'].includes(wheel),
  'Usage: node replay.mjs PACKAGE OUT [verify|baseline] [measured|legacy]');
const legacyWheel=mode==='baseline'||wheel==='legacy';
const out=resolve(dir),fixture=join(out,'palette.op');
const digest=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
const palette=JSON.parse(await readFile(new URL('palette.json',import.meta.url),'utf8'));
assert.equal(palette.length,68);
const w=1024,h=768,origin=[538,384],documentCentre=[29,20];
const nodes=palette.map(({off},i)=>({type:'rectangle',id:`swatch-${i}`,name:`#${off}`,
  x:(i%10)*6,y:Math.floor(i/10)*6,width:4,height:4,fill:[{type:'solid',color:`#${off}`}]}));
const rgb=hex=>[...Buffer.from(hex,'hex')];
const error=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
const bytes=(pic,point)=>[...pic.pixel(...point)];
const black=nodes.find(n=>n.name==='#000000');
assert(black);
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'page',name:'Palette',children:nodes}]}));

const receipts=[];
for(const dpr of [1,2]) await withDaemon(bundle,false,base=>withChrome(async b=>{
  await b.size(w,h,dpr);
  const nav=await b.cdp('Page.navigate',{url:`${base}/?theme=dark&locale=en-US`});
  assert(!nav.errorText);
  const bounds=id=>until(()=>b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.dataset.opBounds`),String(id))
    .then(s=>s.split(',').map(Number));
  const item=name=>until(()=>b.js(`[...document.querySelectorAll('[role=menuitem]')].find(e=>
    e.getAttribute('aria-label')===${JSON.stringify(name)})?.dataset.opBounds`),name)
    .then(s=>s.split(',').map(Number));
  const tapBox=([x,y,r,t])=>b.click([(x+r)/2,(y+t)/2]);
  const tap=async id=>tapBox(await bounds(id));
  const zoom=async()=>Number((await b.js(`document.querySelector('[data-op-a11y-id="43510"]')?.getAttribute('aria-label')`))?.replace('%',''));
  const settle=async(ms=170)=>{await delay(ms);await b.stable();};
  const choose=async name=>{await tap(43510);await tapBox(await item(name));await settle();};
  const step=async up=>{
    const [x,y,r,t]=await bounds(43510);
    await b.click([up?r+18:x-18,(y+t)/2]);await settle(90);
  };
  const confirmZoom=n=>until(async()=>await zoom()===n,`editor ${n}%`);
  const setGrid=async value=>{
    // The same live System tab tested by the R96 interaction replay.
    await b.click([574,26]);await settle(200);
    await b.click([483,88]);await settle();
    await b.key('Tab');await b.key(value?'Enter':' ',value?'Enter':'Space');
    await until(()=>b.js(`JSON.parse(localStorage.getItem('openpencil-rust-web-settings::anon')??'{}').show_pixel_grid===${value}`),`Grid ${value}`);
    await b.key('Escape','Escape');await settle(240);
  };
  const shot=async tag=>{
    await b.move([5,62]);await settle();
    const data=await b.shot();
    if(tag) await writeFile(join(out,`${dpr}x-${tag}.png`),Buffer.from(data,'base64'));
    const pic=screenPng(data);
    assert.deepEqual([pic.width,pic.height],[w*dpr,h*dpr]);
    return pic;
  };
  const wheel=async(from,to)=>{
    // CDP wheel packets are divided by the emulated DPR in this runner.
    // Calibrate the real DOM delta before assuming a fractional pose.
    const deltaY=legacyWheel ? -Math.log(to/from)/(4*0.0015) : (1-to/from)/0.012;
    if(!legacyWheel)assert(Math.abs(deltaY)<=30,'the requested ratio fits one measured Ctrl packet');
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:origin[0],y:origin[1],deltaX:0,
      deltaY:deltaY*dpr,modifiers:2});
    await settle(250);
    const event=await b.js(`gridInputs.findLast(e=>e.t==='wheel')`);
    assert(event?.trusted&&Math.abs(event.dy-deltaY)<0.01,`true DOM wheel delta ${JSON.stringify({event,deltaY,dpr})}`);
    assert.equal(await zoom(),Math.round(100*to),'zoom from the measured wheel event');
  };
  const undoPan=async(dx,dy)=>{
    const from=[655,58],to=[from[0]+dx,from[1]+dy];
    await b.click(from);
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    await space('rawKeyDown');await b.drag(from,to);await space('keyUp');await settle();
  };
  const screen=(x,y,z)=>[x,y].map((v,i)=>(origin[i]+(v-documentCentre[i])*z)*dpr);
  const samples=(off,on,z)=>palette.map(({off:color,on:expected},i)=>{
    const n=nodes[i], p=screen(n.x+2,n.y+2,z).map(Math.floor), shade=rgb(color);
    const gap=Math.floor(z*dpr/2), q=[p[0]+gap,p[1]+gap];
    assert.deepEqual(bytes(off,p),shade,`unaltered authored ${color} at ${p}`);
    assert.deepEqual(bytes(on,q),shade,`between lines ${color}`);
    const crossing=bytes(on,p);
    const arms=[bytes(on,[p[0],q[1]]),bytes(on,[q[0],p[1]])];
    const armError=Math.max(...arms.map(arm=>error(arm,crossing)));
    // The red channel for EB0000 lands exactly on the 236.5 quantization
    // tie at half coverage. Do not allow variance on the other 67 colors.
    if(mode==='verify') assert(armError<=(color==='EB0000'?1:0),`single tint at a crossing ${color}`);
    return {off:color,on:crossing.map(v=>v.toString(16).padStart(2,'0')).join('').toUpperCase(),
      expected,error:Math.max(...[crossing,...arms].map(sample=>error(sample,rgb(expected)))),armError};
  });
  const blackPixel=(pic,z,dx,dy)=>{
    const [x,y]=screen(black.x+2,black.y+2,z).map(Math.floor);
    return bytes(pic,[x+dx,y+dy]);
  };
  const doc=async()=> (await get(base,'/api/mcp/document')).document;
  const initial=await doc();
  await until(()=>b.js(`Array.from(document.querySelectorAll('[role=treeitem]')).some(e=>e.getAttribute('aria-label')===${JSON.stringify(nodes[0].name)})`),'palette in Layers',12000);
  const canvas=await until(()=>b.js(`(() => {
    const visible=Array.from(document.querySelectorAll('canvas')).find(c=>
      c.clientWidth===innerWidth&&c.clientHeight===innerHeight&&c.width>=innerWidth);
    return visible ? [devicePixelRatio,visible.width,visible.height] : null;
  })()`),'mounted canvas backing');
  assert.deepEqual(canvas,[dpr,w*Math.max(2,dpr),h*Math.max(2,dpr)]);
  if((await bounds(3010))[0]>40) await tap(3010);
  await until(async()=> (await bounds(3010))[0]<20,'sidebar collapsed');
  await settle(400);
  await b.js(`window.gridInputs=[];for(const t of ['pointerdown','pointerup','keydown','wheel'])
    addEventListener(t,e=>gridInputs.push({t,trusted:e.isTrusted,dy:e.deltaY??null}),true)`);
  await choose('Zoom to fit');await choose('Zoom to 100%');
  await step(true);await step(true);await confirmZoom(400);
  const atThreshold=blackPixel(await shot('400'),4,0,0);
  assert.deepEqual(atThreshold,[0,0,0]);
  await wheel(4,4.5);
  const fade=blackPixel(await shot('450'),4.5,0,0);
  assert(fade.every(v=>v>=4&&v<=13),'at 450% the line has only a small fraction of its final opacity');
  await step(true);await confirmZoom(800);
  const measurements=[];
  for (const z of [8,16]) {
    if(z===16) {await step(true);await confirmZoom(1600);}
    const on=await shot(`${100*z}-on`);
    await setGrid(false);
    const off=await shot(`${100*z}-off`);
    await setGrid(true);
    const table=samples(off,on,z);
    const maxError=Math.max(...table.map(c=>c.error));
    const exact=table.filter(c=>!c.error).length;
    if(mode==='verify') assert(maxError<=1&&exact>=67&&table.every(c=>!c.error||c.off==='EB0000'),
      `true adaptive color at ${100*z}% ${dpr}×: ${JSON.stringify(table.filter(c=>c.error))}`);
    else assert(maxError>=12,'legacy Difference conflicts with the Pen palette');
    measurements.push({zoom:z*100,exact,maxError,table});
  }
  const before=await shot();
  await undoPan(19,11);
  const after=await shot('1600-panned');
  let moved=0;
  for(let y=100*dpr;y<630*dpr;y+=3) for(let x=84*dpr;x<940*dpr;x+=3) {
    const px=after.pixel(x+19*dpr,y+11*dpr);
    assert(px.equals(before.pixel(x,y)),`content and grid translated together at ${x},${y}`);
    if(!px.equals(before.pixel(x+19*dpr,y+11*dpr))) moved++;
  }
  assert(moved>1000);
  await undoPan(-19,-11);
  const fractionalZoom=16+0.62/dpr;
  await wheel(16,fractionalZoom);
  const fractional=await shot('fractional');
  const [sx,sy]=screen(black.x+2,black.y+2,fractionalZoom);
  const [x0,y0]=[Math.floor(sx),Math.floor(sy+fractionalZoom*dpr/2)];
  const pair=[x0-1,x0,x0+1].map(x=>fractional.pixel(x,y0)[0]);
  const sum=pair.reduce((a,b)=>a+b,0);
  if(mode==='verify') assert(sum>=37&&sum<=39 && pair.some((v,i)=>i!==pair.indexOf(Math.max(...pair))&&v>1),
    `one-device-pixel fractional ramp ${pair}`);
  const bridge=await b.js(`performance.getEntriesByType('resource').some(e=>e.name.endsWith('/op_ck_adaptive_contrast.js'))`);
  assert.equal(bridge,mode==='verify','checked production bridge module was loaded');
  assert.deepEqual(await doc(),initial,'pan, zoom and grid toggles do not change the document');
  const events=await b.js('gridInputs');
  assert(events.length>45&&events.every(e=>e.trusted));
  receipts.push({dpr,backing:canvas.slice(1),atThreshold,fade,pan:{physical:[19*dpr,11*dpr],moved},
    fractional:{display:await zoom(),sample:pair,sum},bridge,trustedEvents:events.length,measurements});
  console.log(JSON.stringify({dpr,atThreshold,fade,panSamples:moved,fractional:pair,bridge,
    table:measurements.map(({zoom,exact,maxError})=>({zoom,exact,maxError}))}));
}),fixture);
await writeFile(join(out,'receipt.json'),JSON.stringify({mode,digest,wheel:legacyWheel?'legacy':'measured',receipts},null,2)+'\n');
