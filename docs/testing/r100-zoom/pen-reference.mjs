#!/usr/bin/env node
// Read public Pen behavior with trusted input in a disposable offline document.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [outArg,lane='wide']=process.argv.slice(2);
assert(outArg && ['wide','compact'].includes(lane),'Usage: node pen-reference.mjs OUT [wide|compact]');
const out=resolve(outArg), [w,h,dpr]=lane==='wide'?[1298,1029,2]:[1024,768,2];
const color=[243,38,168];
await mkdir(out,{recursive:true});

function center([x,y,width,height]) { return [x+width/2,y+height/2]; }
function inspect(label,role,start) {
  const selector=role==='dialog-button'?'[role=dialog] button':role?'[role='+role+']':'button';
  const elements=[...document.querySelectorAll(selector)];
  const e=elements.find(e=>{
    const r=e.getBoundingClientRect();
    return r.width>0&&r.height>0&&(label ? e.getAttribute('aria-label')===label : e.textContent.trim().startsWith(start));
  });
  if(!e) return null;
  const {x,y,width,height}=e.getBoundingClientRect();
  return {text:e.textContent.trim(),box:[x,y,width,height],title:e.title,
    disabled:e.disabled||e.getAttribute('aria-disabled')==='true'};
}

function marker(data,right=w-28) {
  const img=screenPng(data);
  let x0=img.width,y0=img.height,x1=0,y1=0,count=0;
  for(let y=105*dpr;y<(h-76)*dpr;y++) for(let x=64*dpr;x<right*dpr;x++) {
    if(!img.pixel(x,y).every((v,i)=>v===color[i])) continue;
    x0=Math.min(x0,x); x1=Math.max(x1,x); y0=Math.min(y0,y); y1=Math.max(y1,y);
    count++;
  }
  assert(count>20,'reference marker stayed visible');
  return {bounds:[x0/dpr,y0/dpr,(x1+1)/dpr,(y1+1)/dpr],point:[(x0+x1+1)/2/dpr,(y0+y1+1)/2/dpr]};
}
function anchor(before,after) {
  const ratio=after.zoom/before.zoom;
  assert(ratio!==1,'anchor requires a zoom delta');
  return before.point.map((p,i)=>(after.point[i]-ratio*p)/(1-ratio));
}

await withChrome(async b=>{
  await b.size(w,h,dpr);
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await until(()=>b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText)
    && /untitled\.pen/i.test(document.body.innerText) && document.querySelector('[aria-label="Zoom level"]')
    && document.querySelector('[aria-label="Move"]') && !document.querySelector('[role="treeitem"]') ? true : false`).catch(()=>false),
  'fresh anonymous Pen zoom controls',30000);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  const source=await b.js(`performance.getEntriesByType('resource').map(x=>x.name).filter(x=>x.includes('/page-')&&x.endsWith('.js'))`);
  await b.js(`window.r100=[];for(const t of ['pointerdown','pointerup','keydown','wheel'])
    addEventListener(t,e=>r100.push({type:t,key:e.key??null,deltaY:e.deltaY??null,trusted:e.isTrusted}),true)`);
  const control=(label,role=null,start=null)=>b.js(`(${inspect})(${JSON.stringify(label)},${JSON.stringify(role)},${JSON.stringify(start)})`);
  const tap=async (label,role=null,start=null)=>{
    const info=await until(()=>control(label,role,start),label??start);
    await b.click(center(info.box));
  };
  const zoom=async()=>Number((await control('Zoom level')).text.replace(/[^\d.]/g,''));
  const wait=async()=>{await delay(315);await b.stable();};
  const preset=async n=>{
    await tap('Zoom level');
    await tap(null,'menuitem',`Zoom to ${n}%`);
    await wait();
    assert.equal(await zoom(),n);
  };
  const step=async up=>{await tap(up?'Zoom In':'Zoom Out'); await wait(); return zoom();};
  const steps=async up=>{
    const numbers=[await zoom()];
    for(let i=0;i<22;i++) {
      const n=await step(up);
      numbers.push(n);
      if(n===numbers.at(-2)) break;
    }
    assert.equal(numbers.at(-1),numbers.at(-2),'finite reference maximum/minimum');
    return numbers;
  };
  await tap('Zoom level');
  const menu=await b.js(`[...document.querySelectorAll('[role=menuitem]')].filter(e=>e.getBoundingClientRect().width)
      .map(e=>({text:e.innerText,aria:e.getAttribute('aria-label'),disabled:e.getAttribute('aria-disabled')}))`);
  await b.key('Escape','Escape');
  await preset(100);
  const up=await steps(true);
  const endpoint=()=>Promise.all(['Zoom Out','Zoom level','Zoom In'].map(x=>control(x)));
  const atMax=await endpoint();
  await writeFile(join(out,lane+'-max.png'),Buffer.from(await b.shot(),'base64'));
  await preset(100);
  const down=await steps(false);
  const atMin=await endpoint();
  await preset(100);

  // Fractional wheel poses prove whether buttons multiply the current value
  // or move to the next fixed milestone on either side.
  await tap('Settings');
  const wheelSwitch=await until(()=>b.js(`(()=>{const e=[...document.querySelectorAll('button[role=switch]')]
    .find(e=>e.parentElement.innerText.trim().startsWith('Use scroll wheel to zoom')); if(!e)return null;
    const r=e.getBoundingClientRect();return {on:e.getAttribute('aria-checked')==='true',point:[r.x+r.width/2,r.y+r.height/2]}})()`),
  'wheel zoom setting');
  if(!wheelSwitch.on) await b.click(wheelSwitch.point);
  await tap(null,'dialog-button','Close');
  await wait();
  const wheel=async (point,deltaY)=>{
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:point[0],y:point[1],deltaX:0,deltaY});
    await wait();
    return zoom();
  };
  const fraction=[];
  for(const delta of [-24,24,-0.5,0.5]) {
    await preset(100);const before=await wheel([w*.45,h*.41],delta);const plus=await step(true);
    await preset(100);const again=await wheel([w*.45,h*.41],delta);const minus=await step(false);
    assert.equal(before,again);
    fraction.push({delta,before,plus,minus});
  }
  const keySteps=[];
  for(const [key,code,modifiers,start] of [
    ['=','Equal',0,100],['+','Equal',8,100],['=','Equal',4,100],['+','Equal',12,100],
    ['-','Minus',0,100],['-','Minus',4,100],
    ['0','Digit0',4,200],
  ]) {
    await preset(start);
    await b.click([w*.68,h*.62]);
    await b.key(key,code,modifiers);await wait();
    keySteps.push({key,modifiers,start,zoom:await zoom()});
  }
  const controls={lane,size:[w,h,dpr],source,menu,up,down,atMax,atMin,fraction,keySteps};
  await writeFile(join(out,lane+'-controls.json'),JSON.stringify(controls,null,2)+'\n');

  await preset(100);
  const start=[Math.round(w*.45),Math.round(h*.42)];
  await b.key('r','KeyR');
  await b.drag(start,[start[0]+22,start[1]+14]);
  const fill=await until(()=>b.js(`(()=>{const e=[...document.querySelectorAll('input')].find(x=>/^#?cccccc$/i.test(x.value)&&x.getClientRects().length);
    if(!e)return null;const r=e.getBoundingClientRect();return{prefix:e.value.startsWith('#')?'#':'',point:[r.x+r.width/2,r.y+r.height/2]}})()`),
  'marker fill field');
  await b.click(fill.point);
  await b.key('a','KeyA',4);
  await b.cdp('Input.insertText',{text:fill.prefix+'F326A8'});
  await b.key('Enter','Enter');
  await b.click([w*.31,h*.68]);
  await wait();
  const take=async tag=>{
    await b.move([w*.74,110]);await wait();
    const data=await b.shot();
    await writeFile(join(out,lane+'-'+tag+'.png'),Buffer.from(data,'base64'));
    return {zoom:await zoom(),...marker(data,/^(inspector|scale)/.test(tag)?w-240:undefined)};
  };
  const anchors={};
  const pan=async dx=>{
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    const p=[w*.66,h*.64];
    await b.click(p);
    await space('rawKeyDown');
    await b.drag(p,[p[0]+dx,p[1]]);
    await space('keyUp');
    await wait();
  };
  async function measure(mode) {
    await preset(100);
    const before=await take(mode+'-100');
    await step(true);const plus=await take(mode+'-plus');
    await preset(100);await preset(200);const direct=await take(mode+'-200');
    await preset(100);
    anchors[mode]={before,plus,direct,step:anchor(before,plus),preset:anchor(before,direct)};
  }
  await measure('closed');
  const sidebar=await control('Sidebar');
  if(sidebar) {
    await tap('Sidebar');
    await wait();
    // The open sidebar shifts the zoom anchor far to the right. Keep the
    // same rectangle in view at both camera scales, then reverse the pan.
    const offset=Math.round(w*.15);
    await pan(offset);
    await measure('sidebar');
    await pan(-offset);
    await tap('Sidebar');await wait();
  }
  await b.click(anchors.closed.before.point);await wait();
  await measure('inspector');
  await b.key('k','KeyK');await wait();
  await measure('scale');
  await b.key('v','KeyV');await wait();
  await b.click([w*.30,h*.70]);await wait();
  await preset(100);
  const beforeWheel=await take('wheel-before');
  const wheelPoint=[w*.53,h*.49];
  await wheel(wheelPoint,-61);
  const afterWheel=await take('wheel-after');
  anchors.wheel={before:beforeWheel,after:afterWheel,inferred:anchor(beforeWheel,afterWheel),cursor:wheelPoint};
  await tap('Zoom level');await tap(null,'menuitem','Zoom to fit');await wait();
  const fit={page:await zoom()};
  const img=await b.shot();
  await b.click(marker(img).point);
  await tap('Zoom level');await tap(null,'menuitem','Zoom to selection');await wait();
  fit.selection=await zoom();
  const events=await b.js('r100');
  assert(events.length>100&&events.every(e=>e.trusted));
  const report={...controls,anchors,fit,events:events.length};
  await writeFile(join(out,lane+'.json'),JSON.stringify(report,null,2)+'\n');
  console.log(JSON.stringify({lane,up,down,fraction,anchors:Object.fromEntries(Object.entries(anchors).map(([k,v])=>[k,v.step??v.inferred])),keySteps,fit}));
});
