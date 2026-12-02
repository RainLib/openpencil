#!/usr/bin/env node
// Trusted pointer/key events against a disposable managed CanvasKit project.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,out,mode='verify']=process.argv.slice(2);
assert(bundle && out && ['verify','baseline'].includes(mode),'Usage: node replay.mjs PACKAGE OUT [verify|baseline]');
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
const fixture=fileURLToPath(new URL('fixture.op',import.meta.url));
const store='openpencil-rust-web-settings::anon';
const fields=['show_pixel_grid','snap_to_pixel_grid','snap_to_objects'];
const names=['Show pixel grid','Snap to pixel grid','Snap to objects'];
const [ROOT,SETTINGS,CHILD,GRID,PIXEL,OBJECTS,OPEN]=[71003,71256,71290,71291,71292,71293,71294];
const center=([x,y,w,h])=>[x+w/2,y+h/2];
const right=([x,,w])=>x+w;
const bottom=([,y,,h])=>y+h;
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const zoomId=43510;
await mkdir(out,{recursive:true});

function semantics() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId),role:e.getAttribute('role'),
      label:e.getAttribute('aria-label'),checked:e.getAttribute('aria-checked'),
      expanded:e.getAttribute('aria-expanded'), box:[x,y,r-x,b-y]};
  });
}

function redBox(bytes,maxX,guide) {
  const img=screenPng(bytes);
  let l=Infinity,t=Infinity,r=-Infinity,b=-Infinity;
  let orange=0;
  for(let y=200;y<img.height-140;y++) for(let x=650;x<maxX*2;x++) {
    const [red,green,blue]=img.pixel(x,y);
    if(red===242 && green===69 && blue===24) orange++;
    if(red!==203 || green!==35 || blue!==79) continue;
    l=Math.min(l,x);t=Math.min(t,y);r=Math.max(r,x+1);b=Math.max(b,y+1);
  }
  assert(l<r && t<b,'the production CanvasKit paint contains the witness');
  if(guide!==undefined) assert.equal(orange>30,guide,'a live guide is painted only when aligned');
  return [l/2,t/2,(r-l)/2,(b-t)/2];
}

async function observe(b,base,file,w,h) {
  const receipt={width:w,height:h,dpr:2,mode,menus:[],geometries:[]};
  const nodes=()=>b.js(`(${semantics})()`);
  const lookup=async (id,role)=>(await nodes()).find(n=>(n.id===id || n.label===id) && (!role || n.role===role));
  const find=(id,role)=>until(()=>lookup(id,role),String(id),8500);
  const focus=()=>b.js('Number(document.activeElement?.dataset.opA11yId)');
  const focused=id=>until(async()=>await focus()===id,'focus '+id);
  const absent=id=>until(async()=>!(await lookup(id)),id+' absent');
  const settle=async(ms=220)=>{await delay(ms);await b.stable();};
  const shot=async name=>{
    const data=await b.shot();
    await writeFile(join(out,`${w}-${name}.png`),Buffer.from(data,'base64'));
    return data;
  };
  const clickNode=async id=>b.click(center((await find(id)).box));
  const rightClick=pt=>b.click(pt,{button:'right'});
  const actual=()=>get(base,'/api/mcp/document');
  const project=async()=>(await actual()).document;
  const selection=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const pref=()=>b.js(`JSON.parse(localStorage.getItem(${JSON.stringify(store)})??'{}')`);
  const waitPref=(field,value)=>until(async()=>(await pref())[field]===value,field+' '+value);
  const sameDoc=(doc,label)=>until(async()=>{
    try {assert.deepEqual(await project(),doc);return true;} catch {return false;}
  },label);
  const undo=()=>b.key('z','KeyZ',2);
  const redo=()=>b.key('Z','KeyZ',2|8);
  const openLayers=async name=>{
    const row=await find(name,'treeitem');
    await rightClick([199,center(row.box)[1]]);
    await find(ROOT);
    await settle();
    return row;
  };
  const keyboardChild=async()=>{
    await b.key('End');
    await focused(SETTINGS);
    await b.key('ArrowRight');
    await find(CHILD);
    await settle();
    await focused(GRID);
  };
  const closeTwice=async trigger=>{
    await b.key('Escape');
    await absent(CHILD);
    await find(ROOT);
    await focused(SETTINGS);
    await b.key('Escape');
    await absent(ROOT);
    await focused(trigger);
  };
  // Trusted input returns before the next canvas and accessibility frame.
  const checked=(id,value)=>until(async()=>{
    const row=await lookup(id,'menuitemcheckbox');
    return row?.checked===String(value)&&row;
  },`checked ${id} ${value}`);
  const toggle=async (id,value,field)=>{
    await b.click(center((await find(id)).box));
    await focused(id);
    await checked(id,value);
    await find(ROOT);
    await find(CHILD);
    await waitPref(field,value);
  };
  const rect=async(id,page)=>{
    const node=(await project()).pages[page].children.find(x=>x.id===id);
    return [node.x,node.y,node.width,node.height];
  };
  const equalRect=(a,expected)=>a.every((value,i)=>Math.abs(value-expected[i])<0.002);
  const geometry=(id,page,expected,tag)=>until(async()=>{
    const observed=await rect(id,page);
    return equalRect(observed,expected) && observed;
  },tag+' '+JSON.stringify(expected));
  const witness=() => b.shot().then(bytes=>redBox(bytes,w<1000?586:940));
  const selectResize=async()=>{
    const [x,y,,height]=(await find(1000)).box;
    await b.click([x+80,y+height-8-16]);
    await until(async()=>(await actual()).activePageIndex===1,'real resize page');
    await b.click(center((await find('Resize rectangle','treeitem')).box));await settle();
    await until(async()=>(await selection()).includes('resize-rect'),'resize witness selected');
    if(w<1000) {
      // Page navigation positions the witness at the edge of the compact
      // inspector. Pan the actual canvas to leave room for the full handle drag.
      await b.cdp('Input.dispatchMouseEvent',{
        type:'mouseWheel',x:520,y:220,deltaX:100,deltaY:0,
      });
      await settle();
    }
    assert.equal((await find(zoomId)).label,'100%');
  };
  const resizeDrag=async()=>{
    const red=redBox(await shot("resize-before"),w<1000?586:940);
    const br=[right(red),bottom(red)];
    await b.drag(br,[br[0]+11,br[1]+8]);
  };

  await b.size(w,h,2);
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','ws://*/*','wss://*/*','*/api/ai/*']});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await find(4000);
  if (!(await lookup(1000))) {
    if (!(await lookup(1011))) await clickNode(3010);
    await clickNode(1011);
  }
  const before=await project(), originalBytes=sha(await readFile(file));
  const row=await openLayers('Move rectangle');
  await find('Layer actions','menuitem');
  assert.equal((await find(zoomId)).label,'100%');
  if(mode==='baseline') {
    assert.equal(await lookup(SETTINGS),undefined,'historical package must predate Settings');
    await b.key('Escape');await absent(ROOT);
    const m=center(redBox(await shot('baseline-before'),w<1000?586:940));
    await b.drag(m,[m[0]+13,m[1]+7]);
    receipt.geometries.push(await geometry('move-rect',0,[161.11,294.68,30,47],'old Web raw move'));
    await shot('baseline-move');
    await undo();await sameDoc(before,'baseline Undo');
    await selectResize();await resizeDrag();
    const oldResize=await until(async()=>{
      const next=await rect('resize-rect',1);
      return next[2]>39 && next[3]>53 && next;
    },'old Web resize has the same trusted handle route');
    assert.deepEqual(oldResize.slice(0,2),[148.11,287.68]);
    receipt.geometries.push(oldResize);
    await shot('baseline-resize');
    await undo();await sameDoc(before,'baseline resize Undo');
    return receipt;
  }

  // Retain the R8 Rename route with one additional Up from the new last row.
  await b.key('End');await focused(SETTINGS);await b.key('ArrowUp');
  const layerActions=await find('Layer actions','menuitem');
  await focused(layerActions.id);
  await b.key('ArrowRight');
  const rename=await find('Rename','menuitem');await focused(rename.id);
  await b.key('Enter');
  await absent(ROOT);
  await until(()=>b.js('document.activeElement instanceof HTMLInputElement'),'real rename input');
  await b.key('Escape');
  await sameDoc(before,'cancelled R8 Rename');
  await openLayers('Move rectangle');

  await keyboardChild();
  const root=await find(ROOT), child=await find(CHILD);
  assert(Math.abs(child.box[2]-160.40625)<0.035);
  assert.equal(child.box[3],129);
  assert.equal(child.box[0]-right(root.box),4);
  const ordered=await Promise.all([GRID,PIXEL,OBJECTS,OPEN].map(id=>find(id)));
  assert.deepEqual(ordered.map(n=>n.label),[...names,'Open settings…']);
  assert.deepEqual(ordered.map(n=>n.box[3]),[28,28,28,28]);
  assert.deepEqual(ordered.map((n,i)=>n.box[1]-(i?bottom(ordered[i-1].box):child.box[1])),[4,0,0,9]);
  await Promise.all([GRID,PIXEL,OBJECTS].map(id=>checked(id,true)));
  await b.key('ArrowDown');await focused(PIXEL);
  await b.key('Enter');
  await checked(PIXEL,false);await waitPref(fields[1],false);
  await toggle(OBJECTS,false,fields[2]);
  await checked(GRID,true);
  await shot('layer-settings');
  receipt.menus.push({surface:'layers',root:root.box,child:child.box,rows:ordered.map(n=>n.box)});
  await closeTwice(row.id);

  // The blank canvas reads the same toggles and flips left on the compact lane.
  const blank=[w<1000?555:675,h*0.58];
  await rightClick(blank);await find(ROOT);await settle();
  const emptyRoot=await find(ROOT), opener=await find(SETTINGS);
  await b.move(center(opener.box));
  await find(CHILD);await settle(260);
  const emptyChild=await find(CHILD);
  assert.equal(w<1000?emptyRoot.box[0]-right(emptyChild.box):emptyChild.box[0]-right(emptyRoot.box),4);
  await checked(PIXEL,false);await checked(OBJECTS,false);
  await toggle(GRID,false,fields[0]);await shot('empty-canvas-settings');
  receipt.menus.push({surface:'canvas',root:emptyRoot.box,child:emptyChild.box});
  await closeTwice(4000);

  // This is the existing Settings modal. Its real System-tab controls
  // immediately update the same persisted keys and consume keyboard input.
  await rightClick(blank);await find(ROOT);await settle();await keyboardChild();
  await b.key('End');await focused(OPEN);await b.key('Enter');await absent(ROOT);
  await settle();await shot('system-settings');
  await rightClick(blank);assert.equal(await lookup(ROOT),undefined,'modal takes priority');
  await b.key('Tab');await b.key('Tab');await b.key('Enter');
  await waitPref(fields[1],true);
  await b.key('Enter');await waitPref(fields[1],false);
  await b.key('Tab');await b.key(' ','Space');await waitPref(fields[2],true);
  await b.key(' ','Space');await waitPref(fields[2],false);
  await b.key('Escape');await settle();
  assert.equal(sha(await readFile(file)),originalBytes,'preferences never rewrite the .op file');
  await sameDoc(before,'settings unchanged authored document');
  let loaded=false;
  const stop=b.listen('Page.loadEventFired',()=>{loaded=true;});
  try {
    await b.cdp('Page.reload',{ignoreCache:true});
    await until(()=>loaded,'disposable browser reload');
  } finally { stop(); }
  await find(4000);
  const reloaded=await openLayers('Move rectangle');await keyboardChild();
  for(const [i,id] of [GRID,PIXEL,OBJECTS].entries()) {
    await checked(id,false);assert.equal((await pref())[fields[i]],false);
  }
  await closeTwice(reloaded.id);

  const initial=[148.11,287.68,30,47], refY=178, id='move-rect';
  const change=async(id,field,value,page=0)=>{
    const row=await openLayers(page===0?'Move rectangle':'Resize rectangle');
    await keyboardChild();await toggle(id,value,field);await closeTwice(row.id);
  };
  const dragMove=async (dx,dy,expected,tag)=>{
    const m=center(await witness());
    await b.drag(m,[m[0]+dx,m[1]+dy]);
    const observed=await geometry(id,0,expected,tag);
    assert.deepEqual(await selection(),[id]);
    receipt.geometries.push({tag,observed});
    await undo();await sameDoc(before,'one Undo: '+tag);
  };
  await dragMove(0,refY+2-initial[1],[initial[0],refY+2,30,47],'objects off');
  await undo();await sameDoc(before,'no preference entries under canvas Undo');
  await redo();await geometry(id,0,[initial[0],refY+2,30,47],'Redo selects same move transaction');
  await undo();await sameDoc(before,'Undo after Redo');
  await change(OBJECTS,fields[2],true);
  for(const d of [-5,-4.75,4.75,5]) {
    await dragMove(0,refY+d-initial[1],[initial[0],refY+(Math.abs(d)<5?0:d),30,47],`objects ${d}`);
  }
  const m=center(await witness());
  await b.move(m);await b.down(m);
  for(const offset of [-30,-4.75]) {
    await b.move([m[0],m[1]+refY+offset-initial[1]],{buttons:1});await settle(50);
  }
  const aligned=redBox(await shot('live-aligned'),w<1000?586:940,true);
  for(const offset of [-3,-2,0,2,4.5,4.75,5,5.25,5.75,6]) {
    await b.move([m[0],m[1]+refY+offset-initial[1]],{buttons:1});await b.stable();
  }
  const escaped=redBox(await shot('live-left-guide'),w<1000?586:940,false);
  assert(escaped[1]-aligned[1]>=5,'visible box leaves the held guide via small moves');
  await b.up([m[0],m[1]+refY+6-initial[1]]);
  await geometry(id,0,[initial[0],refY+6,30,47],'held guide releases');
  await undo();await sameDoc(before,'one transaction across the held guide');
  await change(OBJECTS,fields[2],false);
  await dragMove(13,7,[161.11,294.68,30,47],'pixel off');
  await change(PIXEL,fields[1],true);
  await dragMove(13,7,[161,295,30,47],'pixel on, overlay off');
  await change(GRID,fields[0],true);
  await dragMove(13,7,[161,295,30,47],'pixel on, overlay on');

  await selectResize();
  for(const pixel of [true,false]) {
    if(!pixel) await change(PIXEL,fields[1],false,1);
    await resizeDrag();
    const tag=pixel?'pixel resize on':'pixel resize off';
    const observed=await geometry('resize-rect',1,
      [148.11,287.68,pixel?41:41.25,pixel?55:55.25],tag);
    receipt.geometries.push({tag,observed});
    await shot(pixel?'resize-pixel':'resize-fractional');
    await undo();await sameDoc(before,'Undo: '+tag);
  }
  return receipt;
}

const receipts=[];
for(const [w,h] of [[1298,1029],[820,760]]) {
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    receipts.push(await observe(b,base,file,w,h));
  }),fixture);
}
await writeFile(join(out,'receipt.json'),JSON.stringify({
  wasmSha:sha(await readFile(join(bundle,'op_host_web_bg.wasm'))),receipts,
},null,2)+'\n');
