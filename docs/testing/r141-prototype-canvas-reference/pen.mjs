// Only the public editor boot is admitted, and editing is offline.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';
import { center, sha } from '../r124-gradient-inspector/browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen.mjs OUT');
await mkdir(out);
const view=[1298,900,2], origin='https://app.pen.dev';
const signedOut='location.origin==="https://app.pen.dev"&&/Sign In/.test(document.body.innerText)&&/untitled[.]pen/i.test(document.body.innerText)';
const allowed=(url,method,type)=>publicPenBoot(url,method,type)||
  (url.origin===origin&&method==='GET'&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

function ui() {
  const text=e=>e.innerText?.trim()??'';
  const name=e=>e.getAttribute('aria-label')||e.title||text(e);
  const box=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(n=>+n.toFixed(3));
  };
  const visible=e=>{
    const [x,y,w,h]=box(e);
    return w>1&&h>1&&x<innerWidth&&y<innerHeight&&x+w>0&&y+h>0&&getComputedStyle(e).visibility==='visible';
  };
  const map=e=>({label:name(e),text:text(e),box:box(e),role:e.getAttribute('role'),tag:e.tagName,
    title:e.title||undefined,selected:e.getAttribute('aria-selected'),pressed:e.getAttribute('aria-pressed'),
    expanded:e.getAttribute('aria-expanded'),disabled:e.disabled||e.getAttribute('aria-disabled')==='true',
    level:e.getAttribute('aria-level'),placeholder:e.getAttribute('data-placeholder')??e.getAttribute('placeholder'),
    value:e instanceof HTMLInputElement||e instanceof HTMLTextAreaElement?e.value:undefined});
  const controls=[...document.querySelectorAll('button,input,textarea,[contenteditable="true"],[role=button],[role=tab],[role^=menuitem],[role=option],a,[role=treeitem]')]
    .filter(visible).map(map).filter(x=>x.label||x.value||x.role||x.placeholder);
  const tree=controls.filter(e=>e.role==='treeitem');
  const headings=[...document.querySelectorAll('h1,h2,h3,h4,[role=heading]')].filter(visible)
    .map(e=>({label:text(e),box:box(e)}));
  const a=document.activeElement, label=a?.placeholder??'';
  const popup=a?.closest('[role=dialog]')??a?.closest('[data-state]')??a?.parentElement?.parentElement?.parentElement;
  return {controls,tree,headings,body:document.body.innerText.trim(),zoom:document.querySelector('button[aria-label="Zoom level"]')?.innerText,
    active:a&&{tag:a.tagName,role:a.getAttribute('role'),label:a.getAttribute('aria-label'),editable:a.isContentEditable},
    palette:a instanceof HTMLInputElement&&{value:a.value,placeholder:label,selected:a.selectionStart===0&&a.selectionEnd===a.value.length,
      text:popup?.innerText.trim(),options:popup&&[...popup.querySelectorAll('[role=option],button')].filter(visible).map(map)},
  };
}

function observeInput() {
  window.r141Events=[];
  for(const type of ['pointerdown','pointermove','pointerup','keydown','beforeinput','input'])addEventListener(type,e=>{
    if(e.isTrusted&&(type!=='pointermove'||e.buttons))window.r141Events.push({type,tag:e.target.tagName,key:e.key??null,data:e.data??null,
      at:typeof e.clientX==='number'?[e.clientX,e.clientY]:undefined,buttons:e.buttons});
  },true);
}

await withChrome(async b=>{
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const gate=await guardNetwork(b,allowed);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${observeInput})()`});
  await b.cdp('Page.navigate',{url:origin+'/'});
  const read=()=>b.js(`(${ui})()`);
  const wait=(fn,what,time=8500)=>until(async()=>fn(await read()),what,time);
  const button=(label)=>wait(s=>s.controls.find(n=>n.tag==='BUTTON'&&n.label===label),label);
  const click=async label=>b.click(center((await button(label)).box));
  await until(()=>b.js(`(${signedOut})&&!!document.querySelector("canvas")`).catch(()=>false),'blank signed-out editor',27000);
  assert.equal((await read()).tree.length,0);
  await button('Command palette');
  await gate.freeze();
  const guard=()=>b.js(`location.origin===${JSON.stringify(origin)}&&location.pathname==="/"&&!navigator.onLine`);
  assert(await guard());
  const mod=await b.js('navigator.platform.includes("Mac")?4:2');
  const arrow=async (key,code,modifiers)=>{
    for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{type,key,code:key,modifiers,windowsVirtualKeyCode:code});
  };
  const selectText=async ready=>{
    await b.key('a','KeyA',mod);
    const p=await ready();
    if(!p.selected) {
      for(let i=0;i<=p.value.length;i++)await arrow('ArrowRight',39,0);
      for(let i=0;i<p.value.length;i++)await arrow('ArrowLeft',37,8);
    }
    assert((await ready()).selected,'select the entire focused value with trusted keys');
  };
  const focused=()=>wait(s=>s.palette&&s.palette,'focused browser input');
  const edit=async(at,value)=>{
    await b.click(center(at.box));
    await selectText(focused);
    await b.cdp('Input.insertText',{text:value});
    await b.key('Enter');
    await wait(s=>s.controls.some(n=>n.value===value),`visible value ${value}`);
  };
  const nameInput=s=>s.controls.find(n=>n.tag==='INPUT'&&n.box[0]>1065&&n.box[1]>50&&n.box[1]<90&&n.value);
  const choose=async (pt,name,modifiers=0)=>{
    await b.click(pt,{modifiers});
    return wait(s=>nameInput(s)?.value===name,`selected ${name}`);
  };
  const layers=async()=>{
    if(!(await read()).controls.some(n=>n.label==='Layers')) {
      await click('Sidebar');
      await delay(260);
      await b.stable();
    }
    if(!(await read()).tree.some(n=>n.label==='R141 Screen A'))await click('Layers');
    return wait(s=>['R141 Screen A','R141 Screen B'].every(name=>s.tree.some(n=>n.label===name))&&s,'two actual Frame rows');
  };
  const frameViaLayers=async(name)=>{
    const s=await layers(), row=s.tree.find(n=>n.label===name);
    await b.click(center(row.box));
    await wait(s=>nameInput(s)?.value===name,`actual Layers-selected ${name}`);
    await click('Sidebar');
    await delay(260);
    return wait(s=>nameInput(s)?.value===name,`folded Sidebar preserves ${name}`);
  };
  const draw=async(tool,p,q,name,fill)=>{
    await click(tool);
    await b.drag(p,q);
    const field=await wait(s=>new RegExp(`^${tool}(?: |$)`).test(nameInput(s)?.value)&&nameInput(s),`selected new ${tool}`);
    await edit(field,name);
    if(fill) {
      const swatch=await wait(s=>s.controls.find(n=>n.tag==='INPUT'&&n.box[0]>1065&&n.value==='FFFFFF'),'actual Frame fill');
      await edit(swatch,fill);
    }
  };
  const receipt={origin,view,capturedAt:new Date().toISOString(),offlineBeforeInput:true,
    browser:(await b.cdp('Browser.getVersion')).product,states:{},queries:{}};
  const largestPaint=img=>img.paint.reduce((a,b)=>a.pixels>b.pixels?a:b);
  const colors=['1B4F77','742D56'];
  const snap=async tag=>{
    assert(await guard(),'remain anonymous and offline at the public origin');
    await delay(200);await b.stable();
    const state=await read(), bytes=Buffer.from(await b.shot(),'base64');
    const img=screenPng(bytes.toString('base64'));
    assert.deepEqual([img.width,img.height],view.slice(0,2).map(x=>x*2));
    const paint=colors.map(hex=>{
      const target=[...Buffer.from(hex,'hex')];
      const l=[img.width,img.height,-1,-1];
      let pixels=0;
      for(let y=130;y<img.height-90;y+=4)for(let x=110;x<2110;x+=4) {
        if(target.some((v,i)=>img.pixel(x,y)[i]!==v))continue;
        l[0]=Math.min(l[0],x);l[1]=Math.min(l[1],y);l[2]=Math.max(l[2],x);l[3]=Math.max(l[3],y);pixels++;
      }
      return {hex,pixels,bounds:l[2]>=0?l.map(x=>x/2):null};
    });
    await writeFile(join(out,tag+'.png'),bytes);
    receipt.states[tag]={...state,paint,pngSha256:sha(bytes)};
    return receipt.states[tag];
  };
  try {
    await snap('00-empty');
    await draw('Frame',[400,250],[612,470],'R141 Screen A',colors[0]);
    await draw('Rectangle',[454,392],[554,428],'R141 Button A');
    await draw('Frame',[706,250],[918,470],'R141 Screen B',colors[1]);
    await draw('Rectangle',[778,360],[878,396],'R141 Button B');
    await until(()=>b.js('!/Failed to load font/.test(document.body.innerText)'),'offline font toast settled',9000);
    await snap('00-two-authored-frames');
    await frameViaLayers('R141 Screen A');
    const frame=await snap('01-frame-selected');
    const two=frame.paint.map(p=>p.bounds);
    assert(two.every(Boolean),'both authored frame colors visible');
    const frameB=[two[1][0]+54,two[1][1]+60];
    if(frame.controls.some(n=>n.label==='Context'&&n.expanded==='false'))await click('Context');
    await snap('02-frame-context-expanded');
    const badge=[two[0][2]+16,two[0][1]+15];
    await b.move(badge);
    await delay(760);
    const hover=await snap('01-frame-badge-hover');
    receipt.badge={point:badge,cursor:await b.js(`getComputedStyle(document.elementFromPoint(${badge.join(',')})).cursor`),
      canvasTarget:await b.js(`document.elementFromPoint(${badge.join(',')}).tagName`),beforeFocus:hover.active};
    await b.click(badge);
    receipt.badge.clickedFocus=(await snap('03-frame-badge-click')).active;
    if(nameInput(await read())?.value!=='R141 Screen A')await frameViaLayers('R141 Screen A');
    await b.move(badge);await b.down(badge);
    for(let i=1;i<=6;i++) {
      await b.move(badge.map((v,j)=>v+(frameB[j]-v)*i/6),{buttons:1});
      await b.stable();
    }
    await snap('04-frame-badge-held-over-b');
    await b.up(frameB);
    await snap('05-frame-badge-release');

    const childA=[two[0][0]+110,two[0][1]+160];
    await choose(childA,'R141 Button A',mod);
    const buttonA=await snap('06-button-inspector');
    if(buttonA.controls.some(n=>n.label==='Context'&&n.expanded==='false'))await click('Context');
    await snap('07-button-context-expanded');
    await b.click(childA,{button:'right',modifiers:mod});
    await wait(s=>s.controls.some(n=>n.role==='menuitem'),'actual selected child context menu');
    await snap('08-button-context-menu');
    await b.key('Escape');

    await click('pen.dev menu');
    await snap('09-app-menu');
    const items=(await read()).controls.filter(n=>n.role?.startsWith('menuitem'));
    const file=items.find(n=>n.label==='File');
    if(file) {
      await b.move(center(file.box));
      await snap('09-app-file-submenu');
    }
    for(let i=0;i<2;i++)await b.key('Escape');

    await choose(childA,'R141 Button A',mod);
    await snap('10-palette-source-selected');
    await click('Command palette');
    const ready=()=>wait(s=>s.palette&&s.palette,'command palette input');
    await ready();
    for(const word of ['prototype','hotspot','interaction','connector','trigger','on tap','navigate','transition','duration','link',
      'screen','slide','present','page','new page','add page','switch page','open file','open .pen']) {
      await selectText(ready);
      await b.cdp('Input.insertText',{text:word});
      await delay(120);await b.stable();
      const q=await ready();
      assert.equal(q.value,word);
      receipt.queries[word]=q;
      if(['prototype','page','present'].includes(word))await snap('palette-'+word);
    }
    await b.key('Escape');
    await layers();
    await snap('11-layers');
    await click('Slides');
    await wait(s=>s.controls.some(n=>n.label==='Present')&&s.tree.some(n=>n.label==='R141 Screen A')
      &&s.tree.some(n=>n.label==='R141 Screen B'),'local Slides list');
    const slides=await snap('12-slides');
    await b.click(center(slides.tree.find(n=>n.label==='R141 Screen A').box));
    await snap('12-selected-slide-row');
    await click('Present');
    await delay(360);
    const opened=await snap('13-present-start');
    let slide=largestPaint(opened);
    if(slide.hex===colors[1]) {
      await click('Previous slide');
      slide=largestPaint(await snap('13-present-previous'));
    }
    assert(slide.hex===colors[0]&&slide.pixels>20000,'presenting the actual synthetic A frame');
    const [x0,y0,x1,y1]=slide.bounds;
    const pt=[x0+(x1-x0)*104/212,y0+(y1-y0)*160/220];
    const img=screenPng(await b.shot());
    assert.deepEqual([...img.pixel(...pt.map(n=>Math.round(n*2)))].slice(0,3),[204,204,204],
      'presentation click is on the real gray child rectangle');
    await b.click(pt);
    const clicked=await snap('14-present-button-click');
    receipt.presentation={button:pt,opened:largestPaint(opened).hex,afterButton:largestPaint(clicked).hex};
    if(largestPaint(clicked).hex===colors[1]) {
      await click('Previous slide');
      await snap('14-present-reset');
    }
    // The documented arrow gesture is a slide control, not an authored
    // action on R141 Button A. Do not run a browser or share command.
    await click('Next slide');
    const next=await snap('15-present-next');
    assert.equal(largestPaint(next).hex,colors[1],'the ordered slide arrow paints B');
    receipt.presentation.afterNext=largestPaint(next).hex;
    await b.key('Escape');
    await wait(s=>s.controls.some(n=>n.label==='Start presentation'),'return to the actual edit toolbar');
    await snap('16-exited-presentation');
    assert(await b.js(signedOut));
  } catch(error) {
    receipt.error=error.message;
    await snap('unsettled-last-state').catch(()=>{});
    throw error;
  } finally {
    const {delivered,blocked}=gate.result();
    assert(delivered.every(([method,o,p,type])=>allowed(new URL(p,o),method,type)));
    receipt.network={staticGets:delivered.length,deliveredServiceRequests:0,blocked:blocked.length,
      editorChunk:delivered.find(r=>r[2].includes('/app/(editor)/page-'))?.[2]};
    receipt.events=await b.js('r141Events');
    await writeFile(join(out,'pen.json'),JSON.stringify(receipt,null,2)+'\n');
  }
});
