#!/usr/bin/env node
// S03 / ED-01 against the shipped CanvasKit editor. Use disposable files,
// real CDP input and the daemon's read-only document/selection receipts.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile, mkdir, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';

const [,,out,bundleArg,mode='verify'] = process.argv;
assert.ok(out && bundleArg && ['observe','verify'].includes(mode),
  'Usage: node tools/replay-layer-tree.mjs OUTPUT STAGED_BUNDLE [observe|verify]');
const repo = fileURLToPath(new URL('..',import.meta.url));
const bundle = await realpath(bundleArg);
const daemon = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/debug/op-host-web-server');
const fixture = join(repo,'docs/testing/fixtures/editor-layer-tree.op');
const labels = {'stack-a':'Stack A','stack-b':'Stack B','leaf-a':'Amber','leaf-b':'Mint','leaf-c':'Violet'};
const leaves = ['leaf-a','leaf-b','leaf-c'];
const original = JSON.parse(await readFile(fixture,'utf8'));
const output = resolve(out);
await mkdir(output,{recursive:true});
const sorted = ids => [...ids].sort();
const eq = (a,b) => JSON.stringify(a)===JSON.stringify(b);
const check = (a,b,why) => {if(mode==='verify') assert.deepEqual(a,b,why);};
const center = ({box:[x,y,r,b]}, f=.5) => [(x+r)/2,y+(b-y)*f];
const inside = ([x,y],[l,t,r,b])=>x>l && x<r && y>t && y<b;
const primary=[59,130,246];

// Fraction of sampled x positions with a blue painted line within a few
// physical pixels of the proposed edge, not a DOM-only geometry assertion.
function blueLine(image,[left,right],atY,searchPx=3) {
  let hits=0;
  for(let i=1;i<=8;i++){
    const x=Math.round((left+(right-left)*i/9)*2);
    for(let dy=-searchPx;dy<=searchPx;dy++){
      const p=image.pixel(x,Math.round(atY*2)+dy);
      if(p.every((v,j)=>Math.abs(v-primary[j])<19)){hits++;break;}
    }
  }
  return hits;
}

function paintBounds(src,rgb) {
  const {width,height,pixel}=screenPng(src);
  let minX=width,minY=height,maxX=0,maxY=0;
  for(let y=0;y<height;y+=2) for(let x=0;x<width;x+=2) {
    if(!pixel(x,y).every((v,i)=>v===rgb[i])) continue;
    minX=Math.min(minX,x); minY=Math.min(minY,y); maxX=Math.max(maxX,x); maxY=Math.max(maxY,y);
  }
  assert.ok(maxX-minX>12 && maxY-minY>12,'Find real artwork fill '+rgb);
  return [minX/2,minY/2,maxX/2,maxY/2];
}

function model(doc) {
  const page=doc.pages.find(p=>p.id==='layers');
  return {page:page.id,roots:page.children.map(n=>n.id),
    parents:Object.fromEntries(page.children.map(n=>[n.id,(n.children??[]).map(c=>c.id)]))};
}

async function withDaemon(use) {
  const scratch=await mkdtemp(join(tmpdir(),'op-r12-replay-'));
  const file=join(scratch,'editor-layer-tree.op');
  let child;
  try {
    await copyFile(fixture,file);
    child=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,
      '--config-root',join(scratch,'config')],{cwd:repo,env:{...process.env,
        OPENPENCIL_WEB_BUNDLE_DIR:bundle,OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},
      stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((done,reject)=>{
      createInterface({input:child.stdout}).once('line',line=>{
        try {done(JSON.parse(line));} catch(e){reject(e);}
      });
      child.once('error',reject); child.once('exit',code=>reject(Error('Daemon exited '+code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:'+port,file);
  } finally {
    if(child && child.exitCode===null && !child.signalCode){
      child.kill();
      await Promise.race([new Promise(done=>child.once('exit',done)),delay(1800)]);
    }
    await rm(scratch,{recursive:true,force:true});
  }
}

const runs=[];
for (const [width,height] of [[1298,1029],[820,760]]) await withDaemon((base,file)=>withChrome(async b=>{
  const {cdp,js,click,key,drag,shot,stable,move,events}=b;
  const log={width,height,phases:{},frames:{},undo:{}};
  const record=(n,v)=>{log.phases[n]=v;return v;};
  const print=async name=>{
    await stable();
    const png=await shot();
    await writeFile(join(output,width+'-'+name+'.png'),Buffer.from(png,'base64'));
    return png;
  };
  const get=async path=>{
    const res=await fetch(base+path,{cache:'no-store'});
    assert.equal(res.status,200,path);
    return res.json();
  };
  const selection=()=>get('/api/mcp/selection');
  const document=async()=> (await get('/api/mcp/document')).document;
  const ui=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'), e=>({
    id:e.dataset.opA11yId, name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),
    pressed:e.getAttribute('aria-pressed'),box:e.dataset.opBounds?.split(',').map(Number)
  }))`);
  const item=async id=>(await ui()).find(e=>e.id===String(id));
  const named=async (label,role)=>(await ui()).find(e=>e.role===role && e.name===label);
  const tree=async()=>(await ui()).filter(e=>e.role==='treeitem');
  const row=id=>named(labels[id],'treeitem');
  const eye=id=>named(labels[id]+' · Toggle Visibility','button');
  const rowAt=async (id,frac=.5)=>center(await row(id),frac);
  const active=()=>js('document.activeElement.id==="op-ime-input"?"op-ime-input":document.activeElement.dataset.opA11yId||document.activeElement.id||document.activeElement.tagName');
  const state=async () => {
    const [sel,rows,inspector]=await Promise.all([selection(),tree(),item(2000)]);
    return {...sel,inspector:inspector?.name??null,
      selectedRows:rows.filter(r=>r.selected==='true').map(r=>Object.keys(labels).find(k=>labels[k]===r.name)),
      visibleOrder:rows.map(r=>Object.keys(labels).find(k=>labels[k]===r.name))};
  };
  const selected=async (name,ids,strict=true) => {
    // Wait for the debounced selection receipt. Observe mode records known
    // baseline mismatches without substituting a desired selection.
    let v;
    if(strict || mode==='verify') {
      v=await until(async()=>{
        const s=await state();
        return eq(sorted(s.selectedIds),sorted(ids)) && eq(sorted(s.selectedRows),sorted(ids)) && s;
      },name).catch(async error=>{
        const actual=await state();
        await print('unexpected-'+name);
        throw Error(error.message+' '+JSON.stringify(actual));
      });
    } else {
      await delay(420);
      v=await state();
    }
    assert.equal(v.activePageId,'layers',name);
    record(name,v);
    return v;
  };
  const undoUsable=async()=>{
    await key('p','KeyP',4);
    await until(async()=>await active()==='op-ime-input','real R7 command input').catch(async error=>{
      await print('unexpected-navigation');
      throw Error(error.message+' '+JSON.stringify({focus:await active(),navigation:(await ui()).filter(e=>+e.id>=43200&&+e.id<=43207),input:await js('window.r12Pointer.slice(-3)')}));
    });
    await cdp('Input.insertText',{text:'Undo'});
    const option=await until(async()=>await named('Undo','option')??await named('Undo','menuitem'),'Undo in command palette');
    const open={option:option.name,disabled:option.disabled,focus:await active()};
    await key('Escape');
    await until(async()=>!await item(43200),'palette exits');
    return {...open,returnedFocus:await active()};
  };
  const verifyOrder=async (tag,expected)=>{
    const actual=await until(async()=>{
      const current=model(await document());
      return eq(current,expected) && current;
    },tag);
    record(tag,actual);
    return actual;
  };
  const pointerTrace=()=>js(`(()=>{
    const trace=window.r12Pointer=[];
    ['pointerdown','pointermove','pointerup','click','keydown'].forEach(type=>document.addEventListener(type,e=>{
      if(e.isTrusted) trace.push({type:e.type,shift:!!e.shiftKey,ctrl:!!e.ctrlKey,
        x:e.clientX,y:e.clientY,key:e.key,t:+performance.now().toFixed(2)});
    },true));
  })()`);
  await b.size(width,height);
  await cdp('Page.navigate',{url:base+'/?locale=en-US'});
  await until(async()=>{try{return await row('stack-a');}catch {return false;}},'real CanvasKit layer row',18000);
  await pointerTrace();
  const dims=await js('({dpr:devicePixelRatio, dark:matchMedia("(prefers-color-scheme: dark)").matches, css:[innerWidth,innerHeight],backing:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
  assert.deepEqual(dims,{dpr:2,dark:true,css:[width,height],backing:[width*2,height*2]});
  log.viewport=dims;
  await key('1','Digit1',8); // existing Zoom to fit
  const initialModel=model(original);
  await verifyOrder('initial',initialModel);
  log.undo.initial=await undoUsable();
  assert.equal(log.undo.initial.disabled,'true','no initial browser edit history');
  const parent=await row('stack-a');
  const collapsePoint=[parent.box[0]+26,(parent.box[1]+parent.box[3])/2];
  if(await row('leaf-a')){
    await click(collapsePoint);
    await until(async()=>!await row('leaf-a'),'collapse actual parent');
  }
  await click(collapsePoint);
  await until(()=>row('leaf-a'),'expand actual parent');
  if(width<1000){
    // Camera continuity deliberately does not refit on a new selection. Fit
    // with the existing shortcut once while the narrow Inspector is open.
    await click(await rowAt('leaf-b'));
    await selected('fitWithInspector',['leaf-b']);
    await key('1','Digit1',8);
    await stable();
    await key('Escape');
    await selected('fitClearsSelectionWithoutMovingCamera',[]);
  }
  log.rows=(await tree()).map(r=>({name:r.name,box:r.box}));
  const homePng=await print('expanded');

  const toCanvas=Object.fromEntries(await Promise.all([
    ['leaf-a',[249,183,95]],['leaf-b',[96,218,158]],['leaf-c',[164,137,237]],
  ].map(async([id,rgb])=>[id,paintBounds(homePng,rgb)])));
  const rail=(await item(3000)).box, panel=(await item(1000)).box, canvas=(await item(4000)).box;
  log.geometry={rail,panel,canvas,artwork:toCanvas};
  const stagePoint=id=>center({box:toCanvas[id]});
  for(const id of leaves) assert.ok(inside(stagePoint(id),canvas) && !inside(stagePoint(id),rail)
    && !inside(stagePoint(id),panel),id+' not covered by the left chrome');
  await click(stagePoint('leaf-b'));
  const single=await selected('nestedCanvasSingle',['leaf-b']);
  assert.match(single.inspector,/rect/i);
  log.geometry.inspector=(await item(2000)).box;
  for(const id of leaves) assert.ok(!inside(stagePoint(id),log.geometry.inspector),id+' clear of Inspector');
  const singlePaint=screenPng(await print('nested-single'));
  const plainPaint=screenPng(homePng);
  const outline=(bitmap,id)=>{
    const [l,t,r]=toCanvas[id];
    return blueLine(bitmap,[l+2,r-2],t,8);
  };
  assert.ok(outline(singlePaint,'leaf-b')>=3,'CanvasKit really outlines the rectangle selected by the Inspector');
  assert.equal(outline(plainPaint,'leaf-b'),0);

  await click(await rowAt('leaf-a'));
  await selected('rowSingle',['leaf-a']);
  await click(await rowAt('leaf-c'),{modifiers:8});
  const ranged=await selected('rowShiftAcross',leaves,false);
  const rangePaint=screenPng(await print('range'));
  log.rangeOutlinePixels=Object.fromEntries(leaves.map(id=>[id,outline(rangePaint,id)]));
  if(mode==='verify') assert.ok(Object.values(log.rangeOutlinePixels).every(n=>n>=3),JSON.stringify(log.rangeOutlinePixels));
  log.rangeInspector=ranged.inspector;
  check(ranged.inspector,'3 items','Inspector sees the full range');
  await click(await rowAt('leaf-b'),{modifiers:8});
  await selected('rowShiftExistingRetains',leaves,false);
  await key('Escape');
  await selected('clearRows',[]);
  await click(await rowAt('leaf-a'));
  await selected('rowAnchor',['leaf-a']);
  await click(await rowAt('leaf-c'),{modifiers:4});
  await selected('rowModAdd',['leaf-a','leaf-c'],false);
  await click(await rowAt('leaf-b'),{modifiers:8});
  await selected('rowShiftAppends',leaves,false);
  await click(await rowAt('stack-b'),{modifiers:8});
  await selected('rowShiftThroughVisibleTree',[...leaves,'stack-b'],false);
  await key('Escape');
  await selected('clearExtended',[]);
  await click(collapsePoint);
  await until(async()=>!await row('leaf-a'),'collapse removes descendants from range targets');
  await click(await rowAt('stack-a'));
  await selected('collapsedParent',['stack-a']);
  await click(await rowAt('stack-b'),{modifiers:8});
  await selected('collapsedRange',['stack-a','stack-b'],false);
  await key('Escape');
  await selected('clearCollapsed',[]);
  await click(collapsePoint);
  await until(()=>row('leaf-a'),'re-expand for canvas selection');

  await click(stagePoint('leaf-a'));
  await click(stagePoint('leaf-c'),{modifiers:8});
  const additive=await selected('canvasShiftAdd',['leaf-a','leaf-c']);
  assert.equal(additive.inspector,'2 items');
  await print('canvas-add');
  await key('Escape');
  await selected('clearCanvas',[]);
  const firstFill=toCanvas['leaf-a'],lastFill=toCanvas['leaf-c'];
  // Root scope marquee starts outside the painted frame, not on a child
  // or in the inspector. End beyond Stack B to intersect both top parents.
  const firstFrame=paintBounds(homePng,[36,43,61]);
  const secondFrame=paintBounds(homePng,[59,41,59]);
  const rootStart=[(firstFill[0]+lastFill[0])/2,firstFrame[1]-30];
  const rootEnd=[lastFill[2]+7,secondFrame[1]+10];
  assert.ok(inside(rootStart,canvas)&&inside(rootEnd,canvas));
  await drag(rootStart,rootEnd,{mid:()=>print('marquee-during')});
  const marquee=await selected('rootMarquee',['stack-a','stack-b']);
  assert.equal(marquee.inspector,'2 items');
  record('marqueeScope',{start:rootStart,end:rootEnd,level:'page roots'});
  await print('marquee-stable');
  await key('Escape');
  await selected('clearMarquee',[]);
  log.trustedSelection=await js('window.r12Pointer');
  assert.ok(log.trustedSelection.some(e=>e.shift && e.type==='pointerdown'));

  log.undo.afterPureSelections=await undoUsable();
  check(log.undo.afterPureSelections.disabled,'true','selection and marquee do not allocate an Undo step');
  // Continue the old build even when click-only canvas selections added
  // ghost Undo entries. Use the same untouched file and separate the drag
  // experiment from those existing history entries on that build only.
  if(log.undo.afterPureSelections.disabled!=='true'){
    await cdp('Page.reload');
    await until(async()=>{try{return await row('leaf-c');}catch{return false;}},'fresh tree',18000);
    await pointerTrace();
  }
  log.undo.beforeReorder=await undoUsable();
  assert.equal(log.undo.beforeReorder.disabled,'true');

  const reordered={...initialModel,parents:{...initialModel.parents,'stack-a':['leaf-c','leaf-a','leaf-b']}};
  const reorder=async(suffix='')=>{
    const source=await rowAt('leaf-c'), target=await rowAt('leaf-a',.1);
    log.frames['reorder'+suffix]={source,target};
    const {box:[l,t,r]}=await row('leaf-a');
    await drag(source,target,{mid:suffix?undefined:async()=>{
      const image=screenPng(await print('reorder-during'));
      // The semantic row is inset two pixels from the outer drop band.
      const y=t-2;
      const hits=blueLine(image,[l+32,r-24],y);
      record('beforeRowGuide',{y,bluePositions:hits});
      if(mode==='verify') assert.ok(hits>=7,'guide is painted above the real anchor row');
      await verifyOrder('dragDoesNotMutateEarly',initialModel);
    }});
    await verifyOrder('sameParent'+suffix,reordered);
  };
  await reorder();
  await until(async()=>eq((await state()).selectedRows,['leaf-c']),'drag source stays selected in the browser');
  record('reorderSelection',await state());
  await print('reorder-stable');
  log.undo.afterReorder=await undoUsable();
  assert.notEqual(log.undo.afterReorder.disabled,'true');
  await key('z','KeyZ',2);
  await verifyOrder('undoOnce',initialModel);
  log.undo.afterOneUndo=await undoUsable();
  check(log.undo.afterOneUndo.disabled,'true','exactly one real history entry for the reorder');
  if(log.undo.afterOneUndo.disabled!=='true') await key('z','KeyZ',2);
  await print('undo');

  const downModel={...initialModel,parents:{...initialModel.parents,'stack-a':['leaf-b','leaf-c','leaf-a']}};
  const downSource=await rowAt('leaf-a'), downTarget=await rowAt('leaf-c',.83);
  const {box:[left,,right,bottom]}=await row('leaf-c');
  await drag(downSource,downTarget,{mid:async()=>{
    const frame=screenPng(await print('reorder-down-during'));
    const y=bottom+2;
    const hits=blueLine(frame,[left+32,right-24],y);
    const {box:[pLeft,pTop,pRight]}=await row('stack-a');
    const parentHits=blueLine(frame,[pLeft+32,pRight-24],pTop-2);
    const x=Math.round((left+right)/2*2);
    const stripes=[];
    for(let y=Math.round((bottom-2)*2);y<=Math.round((bottom+5)*2);y++) {
      if(frame.pixel(x,y).every((value,index)=>Math.abs(value-[64,115,229][index])<=1)) stripes.push(y);
    }
    record('afterRowGuide',{y,bluePositions:hits,parentOutlinePositions:parentHits,thicknessPx:stripes.length});
    if(mode==='verify') {
      assert.ok(hits>=7,'guide stays on the intended sibling edge');
      assert.ok(parentHits>=7,'the actual drop parent is outlined');
      assert.equal(stripes.length,2,'one CSS pixel insertion guide at DPR 2');
    }
  }});
  const down=await until(async()=>{
    const m=model(await document());return !eq(m,initialModel)&&m;
  },'downward drop result');
  record('sameParentDown',down);
  console.log('measured downward drop',width,JSON.stringify(down));
  check(down,downModel,'dropping on the displayed last child must remain under Stack A');
  await print('reorder-down-stable');
  await key('z','KeyZ',2);
  await verifyOrder('undoDown',initialModel);
  log.undo.afterUndoDown=await undoUsable();
  check(log.undo.afterUndoDown.disabled,'true','exactly one real history entry for downward reorder');
  if(log.undo.afterUndoDown.disabled!=='true') await key('z','KeyZ',2);

  // C is already after B. Drop onto that adjacent slot, then outside
  // the panel. Neither should push a history entry or change the tree.
  await drag(await rowAt('leaf-c'),await rowAt('leaf-b',.82));
  await verifyOrder('adjacentNoChange',initialModel);
  log.undo.afterAdjacentDrop=await undoUsable();
  check(log.undo.afterAdjacentDrop.disabled,'true','adjacent no-op must not push undo');
  if(log.undo.afterAdjacentDrop.disabled!=='true') await key('z','KeyZ',2);
  const reject=[(canvas[0]+canvas[2])/2,canvas[1]+40];
  await drag(await rowAt('leaf-c'),reject,{mid:()=>print('rejected-during')});
  await verifyOrder('outsideRejected',initialModel);
  log.undo.afterRejectedDrop=await undoUsable();
  assert.equal(log.undo.afterRejectedDrop.disabled,'true');
  if(mode==='verify'){
    // Actual forbidden self-descendant move. The comparison with the Pen
    // drag evidence is behavioral, not a claim of the same visual cue.
    await drag(await rowAt('stack-a'),await rowAt('leaf-b'),{mid:()=>print('cycle-during')});
    await verifyOrder('cycleRejected',initialModel);
    log.undo.afterCycle=await undoUsable();
    assert.equal(log.undo.afterCycle.disabled,'true');

    // Verify the existing intentional Into route separately from the fix
    // for a sibling drop accidentally moving the node outside its parent.
    const crossed={...initialModel,parents:{'stack-a':['leaf-a','leaf-b'],'stack-b':['leaf-c']}};
    await drag(await rowAt('leaf-c'),await rowAt('stack-b'),{mid:()=>print('cross-into-during')});
    await verifyOrder('intentionalCross',crossed);
    const moved=(await document()).pages[0].children[1].children[0];
    const originalLeaf=original.pages[0].children[0].children[2];
    assert.deepEqual([moved.x,moved.y],[originalLeaf.x,originalLeaf.y]);
    await key('z','KeyZ',2);
    await verifyOrder('undoCross',initialModel);
    log.undo.afterCrossUndo=await undoUsable();
    assert.equal(log.undo.afterCrossUndo.disabled,'true');
  }
  assert.deepEqual((await document()).pages[1],original.pages[1]);

  await reorder('ForSave');
  // Follow the current painted hit targets. The historical comparison
  // bundle predates the File menu's mirror controls.
  const fileAction=async (id,oldY)=>{
    const trigger=await item(43540);
    await click(trigger?center(trigger):[32,26]);
    await click(trigger?center(await until(()=>item(id),'File menu row '+id)):[80,oldY]);
  };
  let from=events.length;
  await fileAction(43564,196);
  const saveResponse=await until(()=>events.slice(from).find(e=>e.method==='Network.responseReceived'
    && new URL(e.params.response.url).pathname==='/api/file/save'),'real file save response');
  assert.equal(saveResponse.params.response.status,200);
  const saved=await until(async()=>{
    const saved=JSON.parse(await readFile(file,'utf8'));
    return eq(model(saved),reordered)&&saved;
  },'reordered tree actually written to the scratch .op');
  assert.deepEqual(saved.pages[1],original.pages[1]);
  const pre=new Map(original.pages[0].children.flatMap(n=>[n,...(n.children??[])]).map(n=>[n.id,n]));
  for(const root of saved.pages[0].children) for(const n of [root,...(root.children??[])]) {
    // Project only the fields authored by the fixture. The schema may add
    // defaults on save but the gesture may not change an authored property.
    for(const [k,v] of Object.entries(pre.get(n.id))) if(k!=='children') assert.deepEqual(n[k],v,n.id+'.'+k);
  }
  record('saved',{status:saveResponse.params.response.status,...model(saved),untouchedPage:saved.pages[1].id});

  await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  from=events.length;
  await fileAction(43563,157);
  const chooser=await until(()=>events.slice(from).find(e=>e.method==='Page.fileChooserOpened'),'real open file picker');
  await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
  await selected('reopenedNoSelection',[]);
  await verifyOrder('reopenedDocument',reordered);
  log.undo.afterReopen=await undoUsable();
  assert.equal(log.undo.afterReopen.disabled,'true','reopen has new history');
  await click(await rowAt('leaf-a'));
  await selected('reopenedSelectOther',['leaf-a']);
  await click(await rowAt('leaf-c'));
  await selected('reopenedEditable',['leaf-c']);
  await print('reopened');

  // R8 focus then actual visibility toggle/undo. R7 opens after R8 returns
  // and uses a fresh input; this adds the same fixture to the full replays.
  await click(await rowAt('leaf-c'),{button:'right'});
  await until(async()=>await active()==='71003','R8 layer menu owns focus');
  await key('Escape');
  const control=await eye('leaf-c');
  const focusedRow=await row('leaf-c');
  await until(async()=>await active()===focusedRow.id,'Esc returns to the exact tree row');
  assert.equal(control.pressed,'true');
  const visibility=async()=> (await document()).pages[0].children[0].children.find(n=>n.id==='leaf-c')?.visible;
  assert.notEqual(await visibility(),false,'Esc has not hidden the row');
  await click(center(control));
  await until(async()=>await visibility()===false,'the right row eye really hides the saved node');
  await key('z','KeyZ',2);
  await until(async()=>await visibility()!==false,'visibility Undo restores the same node');
  const find=async()=>await key('f','KeyF',2);
  await find();
  await until(async()=>await active()==='op-ime-input','R7 Find gets IME after R8');
  await cdp('Input.insertText',{text:labels['leaf-c']});
  await until(async()=>(await ui()).find(e=>e.role==='option' && e.name?.includes(labels['leaf-c'])),'Find indexes the persisted node');
  await key('Escape');
  await until(async()=>!await item(43200),'Find closes');
  assert.notEqual(await active(),focusedRow.id,'Find did not resurrect old row focus');
  record('focus',{contextReturn:focusedRow.id,visibilityControl:control.id,visible:control.pressed,findEsc:await active()});
  log.trusted=await js('window.r12Pointer');
  runs.push(log);
  await writeFile(join(output,'receipts.json'),JSON.stringify(runs,null,2)+'\n');
  console.log(width,JSON.stringify({shift:ranged.selectedIds,inspector:ranged.inspector,afterAdjacent:log.undo.afterAdjacentDrop.disabled,order:log.phases.reopenedDocument}));
}));
