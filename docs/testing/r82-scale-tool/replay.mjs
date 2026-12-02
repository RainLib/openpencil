#!/usr/bin/env node
// Disposable managed-file instance, real CanvasKit pixels and trusted Chrome input.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual as same} from 'node:util';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,output,mode='verify'] = process.argv.slice(2);
assert(bundle && output && ['verify','baseline'].includes(mode),
  'Usage: node replay.mjs /staged/web-package /new-output [verify|baseline]');
const out = resolve(output), fixture = fileURLToPath(new URL('fixture.op',import.meta.url));
const digest = createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out);
const dpr = 2, viewports = [['wide',1298,1029],['narrow',820,900]];
const rgb = {fill:[226,113,154], stroke:[36,168,105], board:[112,85,202], child:[242,179,63]};
const center = ([x,y,w,h]) => [x+w/2,y+h/2];
const gesture = (origin,w,h,dx,dy) => [[origin[0]+w,origin[1]+h],[origin[0]+w+dx,origin[1]+h+dy]];
const shape = (document,id) => document.pages[0].children.find(n=>n.id===id);
const rect = document => shape(document,'r82-box');
const frame = document => shape(document,'r82-board');
const geom = ({x,y,width,height}) => [x,y,width,height];
const signature = document => {
  const {stroke,cornerRadius} = rect(document);
  const board = frame(document);
  return {rectangle:geom(rect(document)), stroke:stroke.thickness, radius:cornerRadius,
    frame:geom(board), child:geom(board.children[0]), text:[board.children[1].x,board.children[1].y,board.children[1].fontSize]};
};
const near = (actual, expected, tolerance, label) => {
  assert.equal(actual.length,expected.length);
  actual.forEach((v,i)=>assert(Math.abs(v-expected[i])<=tolerance,`${label} ${actual} != ${expected}`));
};

for (const [lane,w,h] of viewports) await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
  const result = {lane,w,h,dpr,digest,mode,stages:{}};
  const mod = await b.js('navigator.platform.includes("Mac") ? 4 : 2');
  const write = () => writeFile(join(out,lane+'.json'),JSON.stringify(result,null,2)+'\n');
  const list = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      checked:e.getAttribute('aria-checked'),pressed:e.getAttribute('aria-pressed'),disabled:e.getAttribute('aria-disabled'),
      shortcut:e.getAttribute('aria-keyshortcuts'),box:[x,y,r-x,b-y]};})`);
  const find = async (idOrName,role) => (await list()).find(e=>(e.id===idOrName||e.name===idOrName)&&(!role||e.role===role));
  const hit = async (idOrName,role) => b.click(center((await until(()=>find(idOrName,role),idOrName)).box));
  const focus = () => b.js('document.activeElement.dataset.opA11yId || document.activeElement.id');
  const focusIs = id => until(async()=>await focus()===id,'focus '+id);
  const active = label => until(async()=>{
    const node = await find(label,'button');
    return node?.pressed==='true' && node;
  },label+' active');
  const document = async () => (await get(base,'/api/mcp/document')).document;
  const state = async (fn,label) => until(async()=>{
    const current = await document(); return fn(signature(current)) && current;
  },label,9000);
  const shot = async name => {
    await b.stable();
    const data = await b.shot();
    const img = screenPng(data);
    assert.deepEqual([img.width,img.height],[w*dpr,h*dpr]);
    await writeFile(join(out,`${lane}-${name}.png`),Buffer.from(data,'base64'));
    return img;
  };
  const fit = async () => {
    await b.key('1','Digit1',8);
    if (mode !== 'baseline') await b.key('0','Digit0',mod);
    await until(async()=> (await find('43510'))?.name?.includes('100%'),'100% zoom');
    await b.stable();
  };
  const undo = () => b.key('z','KeyZ',mode === 'baseline' ? 2 : mod);
  const fileChoice = async name => {
    await hit('43540');
    const item=await until(async()=> (await list()).find(e=>e.role==='menuitem'&&name.test(e.name??'')),String(name));
    await b.click(center(item.box));
  };
  const canUndo = async () => {
    await b.key('p','KeyP',mod);
    await until(()=>find('43201'),'command palette IME');
    await b.cdp('Input.insertText',{text:'Undo'});
    const item=await until(()=>find('Undo','option'),'visible Undo availability');
    await b.key('Escape');
    await until(async()=>!await find('43201'),'commands dismissed');
    return item.disabled!=='true';
  };
  const inspector = name => until(async()=> (await find('2000'))?.name===name && await find('2000'),name+' picked on canvas');
  const deselect = async () => {
    // Numeric Scale introduced Pen's two-step Escape behavior. A blank
    // canvas click deselects without disarming the persistent tool.
    if ((await namedTool())==='Scale') await b.click([100,h-140]);
    else await b.key('Escape');
    await until(async()=>!await find('2000'),'canvas selection cleared');
    await b.move([80,70]);
    await b.stable();
  };
  const namedTool = async () => (await list()).find(e=>['Scale','Move'].includes(e.name)
    && e.role==='button' && e.pressed==='true')?.name;
  const readSample = async img => measure(img,rgb,(await find('2000'))?.box[0]);
  const heading = (p) => [p.box[0]+91,p.box[1]+21];
  const toolPressed = async (label,shortcut) => assert.equal((await active(label)).shortcut,shortcut);

  try {
    await b.size(w,h,dpr);
    const nav=await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    assert(!nav.errorText,nav.errorText);
    await until(()=>find('R82 Rectangle','treeitem'),'scratch design bound to editor',20000);
    await b.js(`window.r82Inputs=[];for(const t of ['pointerdown','pointerup','keydown','wheel','beforeinput'])
      document.addEventListener(t,e=>r82Inputs.push({type:t,key:e.key??null,x:e.clientX??null,y:e.clientY??null,trusted:e.isTrusted}),true);`);
    if ((await find('3000')).box[0]>40) await hit('Sidebar','button');
    await until(async()=> (await find('3000')).box[0]===8, 'floating rail at left');
    await fit();
    const starting = await document();
    const baseSignature = signature(starting);
    assert.deepEqual(baseSignature,{rectangle:[40,0,120,80],stroke:8,radius:10,
      frame:[0,195,200,150],child:[22,24,40,32],text:[36,74,16]});
    const original = result.stages.original = await readSample(await shot('original'));
    near(original.stroke.box.slice(2),[120,80],1.5,'original rectangle pitch');
    near([original.stroke.topBand],[8],1,'original painted stroke');
    const origin = original.stroke.box.slice(0,2);
    const start = gesture(origin,120,80,60,10);

    await b.click(center(original.fill.box));
    const property = await inspector('Rect');
    await toolPressed('Move','V');
    await b.click(heading(property));
    await until(async()=>await focus()==='op-ime-input','real editable name text field');
    await b.key('k','KeyK'); await b.key('v','KeyV');
    await toolPressed('Move','V');
    assert.equal(await focus(),'op-ime-input');
    await b.key('Escape');
    await inspector('Rect');
    await b.drag(...start);
    await state(s=>same(s,{...baseSignature,rectangle:[40,0,180,90]}),'V changes width and height only');
    await deselect();
    const moved = result.stages.move = await readSample(await shot('move'));
    near(moved.stroke.box,[...origin,180,90],2,'ordinary resize canvas');
    near([moved.stroke.topBand],[8],1,'V keeps actual stroke');
    await undo();
    await state(s=>same(s,baseSignature),'undo ordinary resize');
    assert.equal(await canUndo(),false,'no earlier edit after V Undo');
    if (mode==='baseline') {
      assert.equal(await find('Move Tools','button'),undefined);
      await b.key('k','KeyK'); await toolPressed('Move','V');
      result.baseline = 'V resizes without scaling ink, no K or Move Tools';
      return;
    }

    const disclosure = await find('Move Tools','button');
    const [railX,railY] = (await find('3000')).box;
    assert.deepEqual(disclosure.box,[railX+4,railY+76,28,12]);
    const open = async () => {
      await hit('Move Tools','button');
      const popup = await until(()=>find('Move Tools','menu'),'Move Tools menu');
      await b.stable();
      return until(async()=>{
        const menu=await find('Move Tools','menu');
        return same(menu?.box,[50,disclosure.box[1],128,66]) && menu;
      },'settled Move Tools geometry '+popup.id);
    };
    await open();
    assert.deepEqual((await list()).filter(e=>e.role==='menuitemradio').map(e=>[e.name,e.shortcut,e.checked]),
      [['Move','V','true'],['Scale','K','false']]);
    await shot('move-tools');
    await b.key('Escape'); await focusIs(disclosure.id);
    assert(!await find('Move Tools','menu'));
    await open();
    await hit('Scale','menuitemradio');
    await focusIs(disclosure.id);
    await toolPressed('Scale','K');
    await b.key('v','KeyV'); await toolPressed('Move','V');
    await b.key('k','KeyK'); await toolPressed('Scale','K');
    // K now gives the numeric input focus if the previous Undo left a
    // valid selection. Release it before the non-text R shortcut.
    if (await focus()==='op-ime-input') await b.key('Escape');
    await b.key('r','KeyR'); await active('Rectangle');
    assert.equal((await find('Scale','button')).pressed,'false','selection slot remembers Scale');
    await hit('Scale','button'); await toolPressed('Scale','K');

    // Pick the same node from the canvas while K is armed, then hold its
    // real grip. The pixels change before the daemon or Undo knows any edit.
    await b.click(center(original.fill.box)); await inspector('Rect');
    await b.drag(...start,{mid:async()=>{
      const live = result.stages.preview = await readSample(await shot('preview'));
      near(live.stroke.box.slice(2),[180,120],2,'visible held Scale draft');
      near([live.stroke.topBand],[12],2,'visible held scaled stroke');
      assert.deepEqual(signature(await document()),baseSignature,'draft must not sync');
      await b.key('Escape');
      await b.stable();
    }});
    assert.deepEqual(signature(await document()),baseSignature,'canceled Scale must not edit');
    const canceled = result.stages.canceled = await readSample(await shot('canceled'));
    near(canceled.stroke.box.slice(2),[120,80],2,'Escape restores the actual rendered rectangle');
    assert.equal(await canUndo(),false,'cancel created no Undo');
    await b.click(center(original.fill.box)); await inspector('Rect');
    await b.drag(...start);
    const scaleSignature = {...baseSignature,rectangle:[40,0,180,120],stroke:12,radius:15};
    await state(s=>same(s,scaleSignature),'K commits proportional bounds, stroke and radius');
    await toolPressed('Scale','K');
    await deselect();
    const scaled = result.stages.scaled = await readSample(await shot('scaled'));
    near(scaled.stroke.box,[...origin,180,120],2,'scaled canvas anchor and bounds');
    near([scaled.stroke.topBand],[12],1,'K scales actual stroke');
    await undo();
    await state(s=>same(s,baseSignature),'one K Undo restores original rectangle');
    assert.equal(await canUndo(),false,'whole Scale gesture is exactly one Undo');
    await toolPressed('Scale','K');

    await b.click(center(original.fill.box)); await inspector('Rect');
    const edge = [origin[0]+120, origin[1]+23];
    await b.drag(edge,[edge[0]+60,edge[1]]);
    const edgeSignature = {...scaleSignature,rectangle:[40,-20,180,120]};
    await state(s=>same(s,edgeSignature),'Scale edge pins the opposite midpoint');

    // Pick the frame, not its child, by its painted body. This second
    // gesture in the same mode must uniformly carry the descendants.
    const board = original.board.box;
    await b.click([board[0]+158,board[1]+90]); await inspector('Frame');
    await b.drag(...gesture(board,200,150,100,75));
    const savedSignature = {...edgeSignature,frame:[0,195,300,225],child:[33,36,60,48],text:[54,111,24]};
    const authored = await state(s=>same(s,savedSignature),'frame, occupant and text commit together');
    await toolPressed('Scale','K');
    await deselect();
    const after = result.stages.frame = await readSample(await shot('frame'));
    near(after.child.box,[board[0]+33,board[1]+36,60,48],1.5,'scaled descendant paints at scaled local offset');
    const fromSave = b.events.length;
    await fileChoice(/^Save$/);
    const save = await until(()=>b.events.slice(fromSave).find(e=>e.method==='Network.responseReceived'&&
      new URL(e.params.response.url).pathname==='/api/file/save'),'actual bound Save HTTP response');
    assert.equal(save.params.response.status,200);
    const disk=await until(async()=>{
      const doc=JSON.parse(await readFile(file,'utf8'));return same(doc.pages,authored.pages)&&doc;
    },'bound file contains geometry');
    await writeFile(join(out,lane+'-saved.op'), JSON.stringify(disk,null,2)+'\n');

    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const fromOpen=b.events.length;
    await fileChoice(/^Open file/i);
    const chooser=await until(()=>b.events.slice(fromOpen).find(e=>e.method==='Page.fileChooserOpened'),'actual Open chooser');
    await b.cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
    await until(async()=>!await find('2000'),'reopened with no selection');
    assert.equal(await canUndo(),false,'reopened scratch file has clean history');
    await fit();
    const reopened = result.stages.reopened = await readSample(await shot('reopened'));
    near(reopened.stroke.box.slice(2), [180,120],1.5,'reopened rectangle geometry');
    near([reopened.stroke.topBand],[12],1,'reopened stroke');
    near(reopened.child.box.slice(2),[60,48],1.5,'reopened occupant geometry');
    near([reopened.child.box[0]-reopened.board.box[0],reopened.child.box[1]-reopened.board.box[1]],
      [33,36],1.5,'reopened occupant offset');
    const downloads=join(file,'..','downloads');
    await mkdir(downloads);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await fileChoice(/^Save$/);
    const reopenedCopy=await until(async()=>{
      const name=(await readdir(downloads)).find(n=>n.endsWith('.op'));
      if (!name) return null;
      try { return JSON.parse(await readFile(join(downloads,name),'utf8')); } catch { return null; }
    },'reopened editor saves as local download');
    assert.deepEqual(reopenedCopy.pages,disk.pages,'reopened text, frame and rectangle match the bound file');
    await writeFile(join(out,lane+'-reopened.op'),JSON.stringify(reopenedCopy,null,2)+'\n');
    result.save = {status:save.params.response.status,signature:savedSignature,openChooser:true,localRoundTrip:true};
    await b.key('k','KeyK'); await toolPressed('Scale','K');
    const [zoomX,zoomY]=center(reopened.fill.box);
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:zoomX,y:zoomY,deltaX:0,deltaY:-100,modifiers:2});
    result.afterZoom=await until(async()=>{
      const label=(await find('43510'))?.name;
      return label && !label.includes('100%') && label;
    },'canvas wheel zoom still works with K armed');
    await toolPressed('Scale','K');
  } catch (error) {
    result.error=String(error);
    result.controls=await list().catch(()=>[]);
    await shot('failure').catch(()=>{});
    throw error;
  } finally {
    result.input = await b.js('window.r82Inputs ?? []').catch(()=>[]);
    assert(result.input.every(e=>e.trusted),'input trace must be trusted');
    await write();
  }
}),fixture);

function measure(image, colors, right = image.width / dpr - 12) {
  const results = {};
  // Witness fills are unique, so the camera is measured from the pixels
  // rather than assuming a viewport origin or binding-specific offset.
  // When the Inspector is open, do not count its actual color swatches.
  for (const [name,color] of Object.entries(colors)) {
    let x0=image.width,y0=image.height,x1=0,y1=0;
    const is = (x,y)=>image.pixel(x,y).every((v,i)=>v===color[i]);
    for(let y=50*dpr;y<image.height-68*dpr;y++) for(let x=54*dpr;x<right*dpr;x++) {
      if (!is(x,y)) continue;
      x0=Math.min(x,x0);y0=Math.min(y,y0);x1=Math.max(x+1,x1);y1=Math.max(y+1,y1);
    }
    if(x1<=x0 || y1<=y0) { results[name]=null; continue; }
    const center=Math.floor((x0+x1)/2);
    let first=y0;
    while(first<y1 && !is(center,first))first++;
    let last=first;
    while(last<y1 && is(center,last))last++;
    results[name]={box:[x0,y0,x1-x0,y1-y0].map(v=>v/dpr),topBand:(last-first)/dpr};
  }
  return results;
}
