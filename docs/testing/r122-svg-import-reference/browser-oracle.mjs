// Render the exact fixture in Chromium's native SVG renderer, not an editor.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const out=resolve(process.argv[2]??'.');
const bytes=await readFile(new URL('./r122-editable-import.svg',import.meta.url));
const sha256=createHash('sha256').update(bytes).digest('hex');
await mkdir(out,{recursive:true});

await withChrome(async b=>{
  const dpr=2;
  await b.size(300,190,dpr);
  await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
  const html=`<!doctype html><meta charset="utf-8"><style>body{margin:0;background:white}svg{display:block}</style>${bytes}`;
  assert(!(await b.cdp('Page.navigate',{url:`data:text/html;base64,${Buffer.from(html).toString('base64')}`})).errorText);
  await until(()=>b.js('!!document.getElementById("clip-target")').catch(()=>false),'native SVG document');
  await b.stable();
  const geometry=await b.js(`(()=>{
    const round=n=>Number(n.toFixed(4));
    const b=r=>[r.x,r.y,r.width,r.height].map(round);
    const m=x=>[x.a,x.b,x.c,x.d,x.e,x.f].map(round);
    const svg=document.querySelector('svg');
    return {viewBox:b(svg.viewBox.baseVal),viewport:b(svg.getBoundingClientRect()),
      rootMatrix:m(svg.getScreenCTM()),objects:Object.fromEntries([...svg.querySelectorAll('path[id],g[id]')].map(e=>[
        e.id,{bbox:b(e.getBBox()),screen:b(e.getBoundingClientRect()),matrix:m(e.getScreenCTM()),
          fill:e.getAttribute('fill'),clip:e.getAttribute('clip-path')}]))};
  })()`);
  const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x:0,y:0,width:260,height:150,scale:1}});
  const shot=screenPng(data);
  assert.deepEqual([shot.width,shot.height],[520,300]);
  const coords={origin:[4,4],end:[255,145],under:[22,20],overlap:[45,40],over:[74,63],
    groupPurple:[132,38],groupLime:[113,35],
    gradientLeft:[24,106],gradientMid:[55,106],gradientRight:[86,106],clipInside:[151,109],clipOutside:[130,98]};
  const pixels=Object.fromEntries(Object.entries(coords).map(([name,at])=>[name,{at,rgb:[...shot.pixel(at[0]*dpr,at[1]*dpr)]}]));
  assert.deepEqual(geometry.rootMatrix,[1,0,0,1,-100,-50]);
  assert.deepEqual(geometry.objects['rotated-group'].matrix,[0.866,0.5,-0.5,0.866,114,22]);
  assert.deepEqual(pixels.under.rgb,[32,96,224]);
  assert.deepEqual(pixels.overlap.rgb,[255,134,48]);
  assert.deepEqual(pixels.groupPurple.rgb,[112,64,200]);
  assert.deepEqual(pixels.groupLime.rgb,[167,218,56]);
  assert.notDeepEqual(pixels.gradientLeft.rgb,pixels.gradientRight.rgb);
  assert.deepEqual(pixels.clipInside.rgb,[237,32,182]);
  assert.deepEqual(pixels.clipOutside.rgb,[255,255,255]);
  await writeFile(join(out,'browser-oracle.png'),Buffer.from(data,'base64'));
  await writeFile(join(out,'browser-oracle.json'),JSON.stringify({sha256,dpr,geometry,pixels},null,2)+'\n');
  console.log('native SVG witness',geometry.rootMatrix,pixels);
});
