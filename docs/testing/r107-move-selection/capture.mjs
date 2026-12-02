#!/usr/bin/env node
// Run from the R107 checkout with Node 22+ and a disposable Chrome executable.
import assert from 'node:assert/strict';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {mkdir,readFile,writeFile,rm} from 'node:fs/promises';
import {isDeepStrictEqual as equals} from 'node:util';
import {assetRefs,button,cachePenFont,canvasInk,cursorAt,cursorSprites,get,installAudit,mid,round,screenPng,selectedTextBox,
  setPenField,sha,stable,tap,ui,until,withChrome,withDaemon} from './browser-lib.mjs';

const [engine,outArg,lane,fixtureKind,bundle] = process.argv.slice(2);
const VIEW={narrow:[820,900,2],wide:[1298,1029,2]};
const viewport=VIEW[lane];
assert(['pen','op'].includes(engine) && viewport && ['rectangles','mixed'].includes(fixtureKind) && outArg && (engine==='pen'||bundle),
  'usage: node capture.mjs pen|op OUT narrow|wide rectangles|mixed [WEB_PACKAGE]');
const isPen=engine==='pen', mixed=fixtureKind==='mixed', other=mixed?'t':'b', [w,h,d]=viewport;
const out=resolve(outArg,engine,lane,fixtureKind), fixture=fileURLToPath(new URL(fixtureKind+'.op',import.meta.url));
const fixtureBytes=await readFile(fixture);
const desired=JSON.parse(fixtureBytes).pages[0].children;
const rectCenter = ([a,b,c,d])=>[(a+c)/2,(b+d)/2];
const wh = ([a,b,c,d])=>[c-a,d-b];
const union = (a,b)=>[Math.min(a[0],b[0]),Math.min(a[1],b[1]),Math.max(a[2],b[2]),Math.max(a[3],b[3])];
const canonical = nodes => [...nodes].sort((a,b)=>a.id.localeCompare(b.id));
const fields = u=>Object.fromEntries(u.fields.filter(f=>['X','Y','W','H'].includes(f.near)||['X','Y','W','H'].includes(f.label)).map(f=>[f.near||f.label,{value:f.value,box:f.box,disabled:f.disabled}]));
const tiny = u=>({view:u.view,offline:u.offline,theme:u.theme,canvases:u.canvases,status:u.status,active:u.active,
  fields:fields(u),missingFont:u.missingFont,leftLayersRows:u.rows.map(x=>x.label),controls:u.buttons.filter(c=>
  /^(Zoom level|Sidebar|Scale|Move|Auto width|Auto height|Fixed|Align |\d+%|Design|Code)/.test(c.label)||c.id==='2072')});
const cssBox = (box)=>box.map(round);
const json = object=>JSON.stringify(object,null,2)+'\n';
await mkdir(out,{recursive:true});
await rm(join(out,'failure.png'),{force:true});

if (isPen) await withChrome(b=>run(b));
else await withDaemon(bundle,false,(base,file)=>withChrome(b=>run(b,base,file)),fixture);

async function run(b, base, privateFixture) {
  const mainBase=process.env.R107_PREVIEW_ORIGIN??'http://127.0.0.1:4310';
  const expected=process.env.R107_EXPECT_WASM??'9964b1bba8a29bd2823d9a4cbb615b15fb100cd71f035b6f16275a2e337109d7';
  const archived=process.env.R107_ARCHIVED_PACKAGE==='1';
  const url = isPen?'https://app.pen.dev/':base+'/?theme=dark&locale=en-US';
  const report={engine,lane,fixtureKind,viewport,fixture:{basename:fixtureKind+'.op',sha256:sha(fixtureBytes),desired},
    sampleTime:new Date().toISOString(),shot:{},gestures:{},cursorProbes:{},browser:await b.cdp('Browser.getVersion')};
  let ready=false, roi, baseline, penIds, localBefore;
  const save=()=>writeFile(join(out,'observations.json'),json(report));
  const notify=message=>console.log(engine,lane,fixtureKind,message);
  const eventIndex=()=>b.js('r107.events.length');
  const cpIndex=()=>b.js('r107.copies.length');
  const selected = async () => {
    if(isPen){
      const u=await ui(b);
      const inspector=fields(u);
      return {count:u.status?Number(u.status[0]):('X'in inspector&&'Y'in inspector?1:0),inspector};
    }
    const s=await get(base,'/api/mcp/selection');
    return {count:s.selectedIds.length,ids:s.selectedIds,version:s.version??null};
  };
  async function shot(tag,extra={}) {
    await stable(b);
    const data=await b.shot();
    await writeFile(join(out,tag+'.png'),Buffer.from(data,'base64'));
    const im=screenPng(data), u=await ui(b);
    const snap={image:tag+'.png',pixels:[im.width,im.height],canvasInk:canvasInk(im,viewport,roi),ui:tiny(u),selection:await selected(),...extra};
    report.shot[tag]=snap;
    return {im,...snap};
  }
  async function opDoc() {
    const {document,version}=await get(base,'/api/mcp/document');
    assert(document.pages.length===1 && document.pages[0].children.length===2, 'private fixture stays on isolated page');
    return {via:'private daemon GET /api/mcp/document',version:version??null,nodes:canonical(document.pages[0].children)};
  }
  async function penCopy(point) {
    const index=await cpIndex();
    await b.click(point,{button:'right'});
    await b.move(mid((await button(b,'Copy as','menuitem')).box));
    const sub=await button(b,'Copy as JSON','menuitem');
    // Allow submenu geometry to settle before computing the hit point.
    await stable(b,130);
    await b.click(mid((await button(b,sub.label,'menuitem')).box));
    const receipt=await until(()=>b.js(`r107.copies[${index}]`),'trusted Copy as JSON',4500);
    assert(receipt.activation && receipt.items[0].type==='text/plain','scratch context command produced active plain JSON');
    await until(async()=>!(await ui(b)).buttons.some(e=>e.role==='menuitem'),'context menu closed');
    const raw=JSON.parse(receipt.items[0].data);
    return {via:'Pen canvas context → Copy as → Copy as JSON, captured in disposable tab before OS clipboard',captureIndex:index,
      nodes:canonical(Array.isArray(raw)?raw:[raw])};
  }
  const byRect = pic=>{
    const a=pic.canvasInk.rectangles[0];
    assert(a, 'A measured from #CCCCCC fill');
    return rectCenter(a);
  };
  const byOther = pic=>{
    const b=mixed?pic.canvasInk.textInk?.box:pic.canvasInk.rectangles[1];
    assert(b, 'second node measured from rendered '+(mixed?'pink text':'#CCCCCC fill'));
    return rectCenter(b);
  };
  async function pair(pic) {
    const before=await eventIndex();
    await b.click([100,171]);
    await b.click(byRect(pic));
    await b.click(byOther(pic),{modifiers:8});
    await until(async()=>(await selected()).count===2,'two selected from canvas pixels');
    return [before,await eventIndex()];
  }
  async function rawAuthor(pic, keepPair) {
    if (!isPen) return await opDoc();
    let selectedForCopy=false;
    if ((await selected()).count!==2) { selectedForCopy=true; await pair(pic); }
    const author=await penCopy(byRect(pic));
    assert.equal(author.nodes.length,2);
    if (penIds) assert.deepEqual(author.nodes.map(n=>n.id),penIds);
    if (selectedForCopy && !keepPair) await b.key('Escape','Escape');
    return {...author,selectedForCopy};
  }
  const growth = async () => {
    const u=await ui(b);
    return {fields:fields(u),controls:u.buttons.filter(c=>/^Auto width|^Auto height|^Fixed/.test(c.label))};
  };
  async function penSetup(mod) {
    const a=[Math.round(w/2)-170,Math.round(h/2)-132];
    await b.key('r','KeyR');
    await b.drag(a,[a[0]+100,a[1]+60],{steps:6});
    await setPenField(b,'X','-196',mod);
    await setPenField(b,'Y','-132',mod);
    assert.deepEqual(Object.fromEntries(Object.entries(fields(await ui(b))).map(([k,v])=>[k,v.value])),{X:'-196',Y:'-132',W:'100',H:'60'});
    await b.key('v','KeyV');
    await b.click([100,171]);
    await stable(b,135);
    const img=screenPng(await b.shot());
    const [actualA]=canvasInk(img,viewport).rectangles;
    assert(actualA && wh(actualA).every((n,i)=>n===[100,60][i]),'measure cleared reference A '+JSON.stringify(actualA));
    const p = [actualA[0]+131,actualA[1]+80];
    if(mixed){
      await b.key('t','KeyT'); await b.click(p);
      await b.cdp('Input.insertText',{text:desired[1].content});
      await b.key('Escape','Escape');
      await b.key('v','KeyV');
      await b.click([p[0]+10,p[1]+8]);
    } else {
      await b.key('r','KeyR'); await b.drag(p,[p[0]+58,p[1]+40],{steps:6});
    }
    await setPenField(b,'X','-65',mod);
    await setPenField(b,'Y','-52',mod);
    if(mixed){
      await setPenField(b,f=>/^(?:FFFFFF|000000)$/i.test(f.value)&&f.near==='','F27D98',mod);
      assert((await growth()).controls.some(c=>c.label==='Auto width'&&c.pressed==='true'));
    }
    await b.key('v','KeyV');
    await b.click([100,171]);
    await stable(b,120);
    assert(!(await ui(b)).missingFont,'the offline font never fell back');
  }
  const penZoom=async n=>{
    if((await button(b,'Zoom level')).label==='Zoom level' && n===100) {
      if(await b.js('document.querySelector(\'[aria-label="Zoom level"]\').textContent.trim()==="100%"'))return;
    }
    await tap(b,'Zoom level');
    await tap(b,`Zoom to ${n}%`,'menuitem');
    await until(()=>b.js(`document.querySelector('[aria-label="Zoom level"]').textContent.trim()===${JSON.stringify(n+'%')}`),'Pen canvas zoom '+n);
  };
  async function opZoom(n){
    const z=await button(b,'43510');
    if(z.label===n+'%')return;
    await b.click(mid(z.box));
    await tap(b,`Zoom to ${n}%`,'menuitem');
    await until(async()=> (await button(b,'43510')).label===n+'%','OpenPencil zoom '+n);
  }
  async function panArtworkToMatch(){
    // Fit/100% leaves different camera poses. Measure the known shape's
    // actual fill and move the canvas from that measured position.
    const [seen]=canvasInk(screenPng(await b.shot()),viewport).rectangles;
    assert(seen,'calibration rectangle before pan');
    const target=[Math.round(w/2)-170,Math.round(h/2)-132];
    const delta=target.map((n,i)=>n-seen[i]);
    const from=[Math.round((w-230)*.6),Math.round(h*.54)];
    const to=from.map((n,i)=>n+delta[i]);
    const press=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    const idx=await eventIndex();
    await press('rawKeyDown'); await b.drag(from,to,{steps:8});await press('keyUp');
    await stable(b,150);
    report.pan={measuredBefore:seen,target,from,to,delta,events:[idx,await eventIndex()]};
  }
  const shift = down=>b.cdp('Input.dispatchKeyEvent',{type:down?'rawKeyDown':'keyUp',key:'Shift',code:'ShiftLeft',
    windowsVirtualKeyCode:16,modifiers:down?8:0});
  const zoom = isPen?penZoom:opZoom;
  let undoMod;
  const undo = () => b.key('z','KeyZ',undoMod);
  function points(u,a) {
    const [l,t,r,b]=u,[m,n]=rectCenter(u);
    return {tl:[l,t],tr:[r,t],br:[r,b],bl:[l,b],top:[m,t],right:[r,n],bottom:[m,b],left:[l,n],
      blank:[a[0]+112,a[1]+66], nodeA:rectCenter(a)};
  }
  async function hitProbes(probe) {
    const hits={};
    for(const [tag,pt] of Object.entries(probe))hits[tag]=await cursorAt(b,pt);
    return hits;
  }

  async function gesture(name, point, delta, {shiftKey=false,scale=false}={}) {
    // Every attempt begins from the same measured artwork and actual 2-node selection.
    if(!scale && (await selected()).count!==2)await pair(baseline);
    assert.equal((await selected()).count,2);
    if(!isPen)assert.deepEqual((await opDoc()).nodes,localBefore.nodes,'each private attempt starts at the original authored state');
    const mods=shiftKey?8:0, end=point.map((n,i)=>n+delta[i]);
    const t0=await eventIndex();
    const beforeCur=await cursorAt(b,point,mods);
    if(shiftKey) await shift(true);
    let held;
    await b.drag(point,end,{modifiers:mods,steps:6,mid:async()=>{
      const heldCur=await cursorAt(b,end,mods,false);
      held=await shot(name+'-held',{cursor:heldCur,authorDuringPointer:isPen?null:await opDoc(),eventEnd:await eventIndex()});
    }});
    if(shiftKey)await shift(false);
    if(!isPen)await stable(b,270); // Let the private daemon mirror receive release selection.
    const released=await shot(name+'-released',{cursor:await cursorAt(b,end,0,false),eventEnd:await eventIndex()});
    // A draft can paint before debounce/SSE publication. Changes over 3 CSS px
    // are larger than the focal/stroke inset and require an actual GET receipt.
    const inkMoves = (released.canvasInk.rectangles.length===baseline.canvasInk.rectangles.length) &&
      released.canvasInk.rectangles.some((box,i)=>box.some((v,j)=>Math.abs(v-baseline.canvasInk.rectangles[i][j])>3));
    if(!isPen && inkMoves) {
      await until(async()=>!equals((await opDoc()).nodes,localBefore.nodes),'private daemon publishes the visible edit',12000);
    } else if(!isPen) await stable(b,400);
    if(isPen && scale){await b.key('v','KeyV');await stable(b,110);}
    const post=await rawAuthor(released,true);
    const changed=!equals(post.nodes,localBefore.nodes);
    const attempt={from:cssBox(point),to:cssBox(end),delta,shift:shiftKey,tool:scale?'Scale':'Move',beforeCur,
      events:[t0,released.eventEnd],authorAfter:post,changed,visibleRectangleChangeOver3Css:inkMoves,held:held.image,released:released.image,
      outcomeSelection:{held:held.selection,released:released.selection}};
    if(changed && mixed) {
      await b.click([100,171]);
      await b.click(byOther(released));
      await until(async()=>(await selected()).count===1,'single automatic text inspector after gesture');
      attempt.textAfter=await growth();
      await pair(released);
    }
    if(changed) {
      if(!isPen && scale){await b.key('v','KeyV');await stable(b);}
      const idx=await eventIndex();
      await undo();
      if(!isPen)await until(async()=>equals((await opDoc()).nodes,localBefore.nodes),'one Ctrl+Z restores exact node payload',12000);
      const restored=await shot(name+'-undo',{oneUndoEvents:[idx,await eventIndex()]});
      attempt.undo={action:'single keyboard Undo',author:await rawAuthor(restored,false),image:restored.image};
      attempt.undo.restored=equals(attempt.undo.author.nodes,localBefore.nodes);
      assert.equal(attempt.undo.restored,true,name+' baseline raw author values after exactly one Undo');
    } else {
      attempt.undo={action:'not issued on unchanged author payload, so as not to undo fixture creation or an earlier edit'};
    }
    report.gestures[name]=attempt;
    if(scale && !changed)await b.key('v','KeyV');
    if((await selected()).count!==2)await pair(baseline);
    await save();
    notify(`${name} ${changed?'changed (Undo verified)':'unchanged'}; ${released.selection.count} after release`);
  }

  try{
    await b.size(w,h,d);
    assert(!(await b.cdp('Page.navigate',{url})).errorText);
    if (isPen) {
      await until(()=>b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) &&
        /untitled\\.pen/i.test(document.body.innerText) && !!document.querySelector('canvas') &&
        !!document.querySelector('[aria-label="Move"]')`).catch(()=>false),'anonymous blank Pen editor',45000);
      // Fetch only the exact public default Inter file before going offline, no document edits.
      report.font=await cachePenFont(b);
      if((await ui(b)).rows.length)await tap(b,'Sidebar');
      assert.equal((await ui(b)).rows.length,0);
      const platform=await b.js('navigator.platform');
      undoMod=platform.includes('Mac')?4:2;
    } else {
      const hashAsset=async(origin,path)=>{
        const r=await fetch(origin+path,{cache:'no-store'});
        assert(r.ok,origin+path);
        const bytes=Buffer.from(await r.arrayBuffer());return {sha256:sha(bytes),bytes:bytes.length};
      };
      assert.equal(new URL(base).hostname,'127.0.0.1');
      assert.notEqual(new URL(base).port,'4310');
      report.provenance={coordinator:archived?null:mainBase,privateBase:base,privateFixture,archived,assetGETs:{}};
      for(const path of ['/','/pkg/op_host_web.js','/pkg/op_host_web_bg.wasm','/canvaskit/canvaskit.js','/canvaskit/canvaskit.wasm']) {
        const [coordinator,privateAsset]=await Promise.all([archived?null:hashAsset(mainBase,path),hashAsset(base,path)]);
        if(!archived)assert.deepEqual(privateAsset,coordinator,path+' exact served bytes match');
        report.provenance.assetGETs[path]={coordinator,private:privateAsset};
      }
      assert.equal(report.provenance.assetGETs['/pkg/op_host_web_bg.wasm'].private.sha256,expected);
      assert.equal(sha(await readFile(privateFixture)),sha(fixtureBytes),'daemon file is a byte-for-byte scratch fixture copy');
      await until(async() => (await ui(b)).rows.some(n=>n.label==='R107 Box A'),'private fixture in Layers',25000);
      await tap(b,'Sidebar');
      await until(async()=>(await button(b,'Sidebar')).pressed==='false','private Sidebar collapsed');
      undoMod=2;
    }
    await installAudit(b);
    ready=true;
    if(isPen){await zoom(100);await penSetup(undoMod);}
    else {
      await b.key('1','Digit1',8); await stable(b,110);
      await b.key('0','Digit0',2); await stable(b,180);
      await zoom(100);
      await b.key('v','KeyV');
      // Actual no-selection state for the geometry baseline.
      await b.key('Escape','Escape');
      await stable(b,120);
      await panArtworkToMatch();
    }
    await b.move([100,171]);
    baseline=await shot('unselected-100');
    assert.equal(baseline.selection.count,0);
    assert.equal(baseline.canvasInk.rectangles.length,mixed?1:2,`exactly ${mixed?1:2} rectangle fills`);
    const a=baseline.canvasInk.rectangles[0];
    assert.deepEqual(wh(a),[100,60]);
    assert(a[0]>90 && a[2]<w-290, 'observed geometry can safely be probed');
    roi=[Math.max(60,a[0]-135),Math.max(130,a[1]-125),Math.min(w-237,a[0]+460),Math.min(h-172,a[1]+325)];
    const predicted=[a[0]+131,a[1]+80];
    await b.click(byOther(baseline));
    await until(async()=>(await selected()).count===1,'single second node selected from pixel');
    await b.move([100,171]);
    const solo=await shot('second-only-100');
    assert.equal(solo.selection.count,1);
    const bBox=mixed?selectedTextBox(solo.im,predicted,d,engine):baseline.canvasInk.rectangles[1];
    if (mixed)report.autoTextBefore=await growth();
    if (!mixed)assert.deepEqual(wh(bBox),[58,40]);
    assert(Math.abs(bBox[0]-predicted[0])<=1 && Math.abs(bBox[1]-predicted[1])<=1,
      'the measured second-node anchor agrees with the authored offset '+[bBox,predicted]);
    const u = union(a,bBox), probe=points(u,a);
    report.calibration={mode:'solid rectangle fill extents from full unselected PNG, and mixed text extent from isolated rendered selection stroke',
      zoom:100,devicePixelRatio:d,aBox:a,secondBox:bBox,union:u,probes:probe,localOrigin:[a[0]-desired[0].x,a[1]-desired[0].y],
      layout:'left Sidebar collapsed / right design Inspector visible with selection / dark; content PNGs leave mouse at clean canvas point'};
    report.selectionEvents={pair:await pair(baseline)};
    await b.move([100,171]);
    const resting=await shot('move-rest-100');
    assert.equal(resting.selection.count,2);
    assert(resting.ui.controls.some(x=>x.label==='Align left'),'actual right Design Inspector visible');
    localBefore=await rawAuthor(resting,true);
    assert.equal(localBefore.nodes.length,2);
    if(isPen)penIds=localBefore.nodes.map(n=>n.id);
    for(const n of desired){
      const actual=localBefore.nodes.find(q=>q.type===n.type&&Math.abs(q.x-n.x)<1);
      assert(actual && [actual.x,actual.y,actual.width??null,actual.height??null].every((v,i)=>v===[n.x,n.y,n.width??null,n.height??null][i]),
        'identical authored XYWH across comparable fixtures '+JSON.stringify({actual,n}));
      assert(!actual.rotation && !actual.locked);
    }
    report.authorBaseline=localBefore;
    report.selectionEvents.toggleOut=await eventIndex();
    await shift(true);await b.click(byOther(baseline),{modifiers:8});await shift(false); await b.move([100,171]);
    await until(async()=>(await selected()).count===1, 'Shift removes the second member');
    const toggleOut=await shot('move-shift-off');
    assert.equal(toggleOut.selection.count,1);
    report.selectionEvents.toggleIn=await eventIndex();
    await shift(true);await b.click(byOther(baseline),{modifiers:8});await shift(false); await b.move([100,171]);
    await until(async()=>(await selected()).count===2, 'Shift restores the pair');
    assert.equal((await shot('move-shift-on')).selection.count,2);
    report.selectionEvents.escape=await eventIndex();
    await b.key('Escape','Escape');
    await stable(b,270);
    const escape=await shot('move-escape');
    report.selectionEvents.escapeResult={selection:escape.selection,visibleAlignControl:escape.ui.controls.some(c=>c.label==='Align left')};
    await pair(baseline);
    report.cursorProbes.move=await hitProbes(probe);
    await save(); notify('selection states and cursor matrix captured');

    await gesture('move-corner',probe.br,[60,26]);
    await gesture('move-corner-shift',probe.br,[60,26],{shiftKey:true});
    await gesture('move-blank',probe.blank,[36,26]);
    await gesture('move-blank-shift',probe.blank,[36,26],{shiftKey:true});
    await gesture('move-edge-right',probe.right,[42,11]);
    // Positive translation control from an actual selected node, distinct from the blank interior.
    await gesture('move-node-interior',probe.nodeA,[28,17]);

    await b.key('k','KeyK');await stable(b,350);await b.move([100,171]);
    const scaleStart=await shot('scale-rest-100');
    assert.equal(scaleStart.selection.count,2);
    report.cursorProbes.scale=await hitProbes(probe);
    await gesture('scale-corner',probe.br,[60,26],{scale:true});

    if(lane==='wide' && !mixed) {
      await b.key('v','KeyV');
      await stable(b,125);
      await b.key('Escape','Escape');
      await until(async()=>(await selected()).count===0, 'settled unselected zoom-control layout');
      await stable(b,325);
      if(!isPen)await until(async()=>(await button(b,'43510')).box[0]>w-150,'zoom control in unselected dock');
      await zoom(200);
      await stable(b,280);
      await b.move([100,171]);
      const restoredROI=roi;roi=null;
      const pre200=await shot('unselected-200');
      const [aa,bb]=pre200.canvasInk.rectangles;
      assert(aa&&bb&&wh(aa).every((n,i)=>n===[200,120][i])&&wh(bb).every((n,i)=>n===[116,80][i]),'200% live geometry fully visible');
      await pair(pre200); await b.move([100,171]);
      const z200=await shot('move-rest-200');
      report.extraZoom={zoom:200,union:union(aa,bb),aBox:aa,secondBox:bb,unselected:pre200.image,selected:z200.image};
      roi=restoredROI;
    }
    notify('completed');
  } catch(error) {
    report.error=error.stack;
    if(!isPen)try{report.authorAtFailure=await opDoc();}catch{}
    try{await writeFile(join(out,'failure.png'),Buffer.from(await b.shot(),'base64'));}catch{}
    throw error;
  } finally {
    if (ready) {
      report.trustedInputs=await b.js('r107.events');
      if (isPen)report.clipboardReceipts=await b.js('r107.copies');
      report.eventsSummary={count:report.trustedInputs.length,allTrusted:report.trustedInputs.every(e=>e.trusted),
        allPenInputOffline:!isPen||report.trustedInputs.every(e=>!e.online)};
    }
    if(cursorSprites.size){
      await mkdir(join(out,'cursors'),{recursive:true});
      for(const [digest,bytes] of cursorSprites)await writeFile(join(out,'cursors',digest+'.png'),bytes);
    }
    const refs=assetRefs(b.events);
    for(const ref of refs.filter(r=>r.url.includes('/page-')||r.url.endsWith('.wasm')||r.url===url||r.url.endsWith('op_host_web.js'))) {
      try{
        const value=await b.cdp('Network.getResponseBody',{requestId:ref.requestId});
        const bytes=Buffer.from(value.body,value.base64Encoded?'base64':'utf8');
        ref.bodySha256=sha(bytes);ref.bodyBytes=bytes.length;
      }catch(e){ref.bodyShaUncollected=String(e);}
    }
    report.assets=refs;
    await save();
  }
}
