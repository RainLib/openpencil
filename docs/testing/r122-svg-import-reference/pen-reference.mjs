// Public anonymous Pen, with a real picker opened by a Chrome input event.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';

const [arg, method='picker'] = process.argv.slice(2);
assert(arg && ['picker','drop'].includes(method), 'Usage: node pen-reference.mjs OUT [picker|drop]');
const out = resolve(arg);
const fixture = fileURLToPath(new URL('./r122-editable-import.svg', import.meta.url));
const sha256 = createHash('sha256').update(await readFile(fixture)).digest('hex');
const view = [1100,760,2];
const [width,height] = view;
await mkdir(out,{recursive:true});

function snapshot() {
  const box = e => {
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>Number(v.toFixed(2)));
  };
  const visible = e => {
    const [x,y,w,h]=box(e);
    return w>0&&h>0&&x<innerWidth&&y<innerHeight&&x+w>0&&y+h>0&&getComputedStyle(e).visibility!=='hidden';
  };
  const details = e => ({tag:e.tagName,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
    title:e.title||null,text:(e.innerText??'').trim().slice(0,180),box:box(e),
    active:e===document.activeElement,selected:e.getAttribute('aria-selected'),expanded:e.getAttribute('aria-expanded'),
    level:e.getAttribute('aria-level'),disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',
    icon:e.querySelector('svg')?.getAttribute('class')??null});
  const all = selector => [...document.querySelectorAll(selector)].filter(visible);
  const inputs=all('input').filter(e=>box(e)[0]>innerWidth-245||e.closest('[role=dialog]')).map(e=>({
    value:e.value,type:e.type,placeholder:e.placeholder,label:e.getAttribute('aria-label'),
    context:e.parentElement?.innerText.trim().slice(0,80),box:box(e),title:e.title}));
  const alerts=all('[role=alert],[role=status],[role=dialog],[data-sonner-toast]').map(details);
  return {signIn:/Sign In/.test(document.body?.innerText),untitled:/untitled\.pen/i.test(document.body?.innerText),
    theme:document.documentElement.classList.contains('dark')?'dark':'light',
    controls:all('button,[role^=menuitem],[role=option]').map(details),layers:all('[role=treeitem]').map(details),inputs,alerts,
    lines:document.body?.innerText.split('\n').map(v=>v.trim()).filter(v=>v&&v.length<130).slice(0,100)};
}

function recordTrustedInput() {
  window.r122 = [];
  for(const type of ['pointerdown','pointerup','click','keydown','keyup','input','change','dragenter','dragover','drop']){
    addEventListener(type, event=>{
      const nearest=event.target.closest?.('button,[role=treeitem],[role^=menuitem],[role=application]');
      window.r122.push({type,trusted:event.isTrusted,key:event.key??null,tag:event.target.tagName,
        label:nearest?.getAttribute('aria-label')??null,
        text:(nearest?.innerText??'').trim().slice(0,90),
        at:typeof event.clientX==='number'?[event.clientX,event.clientY]:null,
        files:[...(event.dataTransfer?.files??event.target.files??[])].map(f=>[f.name,f.type,f.size])});
    },true);
  }
}

const center=([x,y,w,h])=>[x+w/2,y+h/2];
const sizeFields=s=>Object.fromEntries(s.inputs.filter(row=>/^[XYWH]$/.test(row.context)).map(row=>[row.context,row.value]));
const near=(p,rgb)=>p.every((v,i)=>Math.abs(v-rgb[i])<=1);
const paintColors={teal:[21,159,136],blue:[32,96,224],orange:[255,134,48],purple:[112,64,200],
  lime:[167,218,56],pink:[237,32,182]};
const sampleCoords={origin:[4,4],end:[255,145],under:[22,20],overlap:[45,40],over:[74,63],
  groupPurple:[132,38],groupLime:[113,35],
  gradientLeft:[24,106],gradientMid:[55,106],gradientRight:[86,106],clipInside:[151,109],clipOutside:[130,98]};

function paintedSvg(png) {
  const im=screenPng(png);
  const dpr=view[2];
  const find=rgb=>{
    let left=Infinity,top=Infinity,right=-1,bottom=-1;
    for(let y=160*dpr;y<620*dpr;y++)for(let x=200*dpr;x<900*dpr;x++){
      if(!near(im.pixel(x,y),rgb))continue;
      left=Math.min(x,left);top=Math.min(y,top);right=Math.max(x,right);bottom=Math.max(y,bottom);
    }
    return right<0?null:[left,top,right+1,bottom+1].map(v=>v/dpr);
  };
  const colors=Object.fromEntries(Object.entries(paintColors).map(([name,rgb])=>[name,find(rgb)]));
  assert(colors.blue&&colors.orange,'blue and orange SVG paths painted');
  // The uncovered top and left of the lower blue path are at (17,17).
  // Unlike the corner marker, this is never covered by a root selection handle.
  const origin=[colors.blue[0]-17,colors.blue[1]-17];
  const pixels=Object.fromEntries(Object.entries(sampleCoords).map(([name,at])=>[name,{at,
    rgb:[...im.pixel(Math.round((at[0]+origin[0])*dpr),Math.round((at[1]+origin[1])*dpr))]}]));
  const bounds=Object.fromEntries(Object.entries(colors).map(([name,box])=>[name,box&&[
    box[0]-origin[0],box[1]-origin[1],box[2]-box[0],box[3]-box[1]]]));
  return {origin,pixels,bounds};
}

const controlledBoot=(url,httpMethod,type)=>publicPenBoot(url,httpMethod,type) ||
  (url.origin==='https://app.pen.dev' && httpMethod==='GET' &&
    /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

await withChrome(async b=>{
  await b.size(...view);
  const gate=await guardNetwork(b,controlledBoot);
  await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  let chooser, imported=false, error, paint, edit;
  b.listen('Page.fileChooserOpened', event=>{chooser=event;});
  const stage={}, shots={};
  const state=()=>b.js(`(${snapshot})()`);
  const safe=async()=>assert(await b.js('location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)'),'Only the untitled guest canvas is in scope');
  const control=name=>until(async()=>{
    const test=typeof name==='string'? v=>v.label===name||v.text===name : v=>name.test(v.label??v.text);
    return (await state()).controls.find(test);
  },String(name),5000);
  const tap=async row=>{await safe();assert(!row.disabled);await b.click(center(row.box));};
  const take=async name=>{
    await delay(300);await b.stable();
    const snap=stage[name]=await state();
    shots[name]=await b.shot();
    await writeFile(join(out,`pen-${method}-${name}.png`),Buffer.from(shots[name],'base64'));
    return snap;
  };
  const expand=async row=>{
    if(row.expanded!=='false')return;
    await safe();
    const glyph=await b.js(`(()=>{
      const row=[...document.querySelectorAll('[role=treeitem]')].find(e=>e.getAttribute('aria-label')===${JSON.stringify(row.label)});
      const icon=row?.querySelector('svg[class*="chevron"]');
      if(!icon)return null;
      const r=icon.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
    })()`);
    assert(glyph,'expand arrow for '+row.label);
    await b.click(glyph);
    await until(async()=> (await state()).layers.find(layer=>layer.label===row.label)?.expanded==='true','expanded '+row.label);
  };
  try {
    assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
    await until(()=>b.js('location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText) && !!document.querySelector("canvas")').catch(()=>false),'fresh anonymous Pen',25000);
    assert.equal(await b.js('document.querySelectorAll(\'[role="treeitem"]\').length'),0);
    await b.js(`(${recordTrustedInput})()`);
    await take('blank');
    if(method==='picker'){
      await tap(await control('Primitives'));
      await take('primitives');
      await tap(await control(/^Import Image(?: or|\/) SVG/i));
      const opened=await until(()=>chooser,'real browser file chooser',6000);
      assert(opened.backendNodeId,'chooser bound to a real file input');
      const {object}=await b.cdp('DOM.resolveNode',{backendNodeId:opened.backendNodeId});
      await b.cdp('Runtime.callFunctionOn',{objectId:object.objectId,functionDeclaration:`function(){
        for(const type of ['input','change']) this.addEventListener(type,e=>window.r122.push({
          type,trusted:e.isTrusted,tag:this.tagName,direct:true,files:[...this.files].map(f=>[f.name,f.type,f.size])
        }));
      }`});
      await b.cdp('DOM.setFileInputFiles',{backendNodeId:opened.backendNodeId,files:[fixture]});
      await b.cdp('Runtime.releaseObject',{objectId:object.objectId});
    }else{
      await safe();
      const event={x:width/2,y:height/2,data:{items:[],files:[fixture],dragOperationsMask:1}};
      for(const type of ['dragEnter','dragOver','drop'])await b.cdp('Input.dispatchDragEvent',{...event,type});
    }
    const selected=await take('import');
    imported=selected.lines.includes('r122-editable-import.svg');
    assert(imported,'selected imported fixture missing');
    await tap(await control('Sidebar'));
    await take('sidebar');
    await tap(await control('Layers'));
    await until(async()=> (await state()).layers.length>0,'imported editable layer tree',6500);
    const layers=await take('layers');
    const root=layers.layers.find(row=>row.label==='r122-editable-import.svg');
    assert(root,'imported root named after the fixture');
    await expand(root);
    const rootChildren=await take('children');
    const nested=rootChildren.layers.find(row=>row.label==='rotated-group')??
      rootChildren.layers.find(row=>row.level==='2'&&row.expanded==='false');
    if(nested)await expand(nested);
    await take('expanded');

    // Deselect on empty canvas. No box/handle obscures any pixel witness.
    await safe();await b.click([width*.71,height*.26]);
    await take('canvas');
    paint=paintedSvg(shots.canvas);
    const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{
      x:paint.origin[0],y:paint.origin[1],width:260,height:150,scale:1}});
    await writeFile(join(out,`pen-${method}-artwork.png`),Buffer.from(data,'base64'));

    const mod=await b.js('navigator.platform.includes("Mac")')?4:2;
    const deep=async([x,y])=>{
      await safe();
      const anchor=paintedSvg(await b.shot()).origin;
      await b.click([anchor[0]+x,anchor[1]+y],{modifiers:mod});
    };
    await deep([45,40]);
    const before=sizeFields(await take('overlap-selected'));
    assert.equal(before.W,'41','direct select hit the orange path in the overlap');
    await safe();
    for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{
      type,key:'ArrowRight',code:'ArrowRight',windowsVirtualKeyCode:39});
    const nudged=sizeFields(await take('overlap-nudged'));
    await b.key('z','KeyZ',mod);
    const undo=sizeFields(await take('overlap-undo'));
    edit={before,nudged,undo};
    assert.equal(Number(nudged.X),Number(before.X)+1);
    assert.deepEqual(undo,before);

    await safe();await b.click([width*.71,height*.26]);await delay(280);
    await deep([22,20]);
    const pickedBlue=async()=>sizeFields(await state()).W==='46';
    if(!await pickedBlue()){
      // Direct selection is not the only editable witness. Pick the blue
      // row from the visible Layers list by its authored box, not a guessed id.
      for(const row of (await state()).layers.filter(r=>r.level==='2')){
        await tap(row);await delay(240);
        if(await pickedBlue())break;
      }
    }
    assert(await pickedBlue(),'one independent blue path is editable');
    await take('under-selected');
    await deep([4,4]);await take('origin-selected');
    await deep([255,145]);await take('end-selected');
    await deep([132,38]);await take('group-purple-selected');
    await deep([113,35]);await take('group-lime-selected');
    await deep([130,98]);await take('clip-outside-selected');
    await deep([55,106]);await take('gradient-selected');
    const fill=await until(()=>b.js(`(()=>{
      const leaf=[...document.querySelectorAll('div,span')].find(e=>e.childElementCount===0&&
        e.innerText.trim()==='Linear'&&e.getBoundingClientRect().x>innerWidth-240);
      if(!leaf)return null;
      const r=leaf.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
    })()`),'visible Linear fill swatch');
    await safe();await b.click(fill);
    await take('gradient-stops');
  }catch(e){
    error=e.message;
    await take('blocker').catch(()=>{});
  }
  const input=await b.js('window.r122??[]').catch(()=>[]);
  if(!error&&method==='picker') {
    for(const kind of ['input','change'])assert(input.some(e=>e.type===kind&&e.trusted&&e.direct&&
      e.files.some(f=>f[0]==='r122-editable-import.svg'&&f[1]==='image/svg+xml')),
    'trusted real file input '+kind);
  }
  const body={method,view,sha256,chooser:chooser?{mode:chooser.mode,realInput:!!chooser.backendNodeId}:null,
    imported,error,stage,input,paint,edit,network:gate.result()};
  await writeFile(join(out,`pen-${method}.json`),JSON.stringify(body,null,2)+'\n');
  console.log(method,{imported,error,chooser:body.chooser,stages:Object.keys(stage),inputs:input.length});
  if(error)process.exitCode=1;
});
