#!/usr/bin/env node
// Real CanvasKit layers, pointer, keyboard and pixel evidence in disposable
// Chrome. The daemon opens a temporary copy of the checked-in editable file.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {copyFile, mkdir, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as wait} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {screenPng} from './replay-editor-pixels.mjs';

const [, , output, bundleArg, daemonArg = 'target/debug/op-host-web-server'] = process.argv;
assert.ok(output && bundleArg,'Usage: replay-editor-menus.mjs OUTPUT STAGED_BUNDLE [DAEMON_BIN]');
const repo = fileURLToPath(new URL('..', import.meta.url));
const bundle = await realpath(bundleArg);
assert.ok(existsSync(join(bundle,'op_host_web_bg.wasm')),'Use the release CanvasKit bundle');
const binary = process.env.OPENPENCIL_CHROME_BIN ?? [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome','/usr/bin/chromium',
].find(existsSync);
assert.ok(binary,'Set OPENPENCIL_CHROME_BIN');
const scratch = await mkdtemp(join(tmpdir(),'op-r8-replay-'));
await mkdir(output,{recursive:true});
let daemon, chrome, socket;
const TRIGGER='71000', PRIMITIVES='71001', MAIN='71002', LAYERS='71003';
const round = n => +n.toFixed(3);
const closed = (child) => !child || child.exitCode !== null || child.signalCode;
async function until(fn, title, timeout=15000) {
  const deadline = Date.now()+timeout;
  do {
    const result = await fn();
    if (result) return result;
    await wait(20);
  } while (Date.now()<deadline);
  throw Error('Timed out: '+title);
}

try {
  const fixture = join(scratch,'editor-ux-pair.op');
  await copyFile(join(repo,'docs/testing/fixtures/editor-ux-pair.op'),fixture);
  daemon=spawn(resolve(daemonArg), ['--serve-web','--managed','--port','0','--file',fixture,
    '--config-root',join(scratch,'config')], {cwd:repo,env:{...process.env,
    OPENPENCIL_WEB_BUNDLE_DIR:bundle,OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},
    stdio:['pipe','pipe','inherit']});
  const {port}=await new Promise((done,reject) => {
    createInterface({input:daemon.stdout}).once('line', line => {
      try { done(JSON.parse(line)); } catch(e) { reject(e); }
    });
    daemon.once('error',reject);
    daemon.once('exit',code=>reject(Error('Daemon exit '+code)));
  });
  assert.ok(port,'Managed loopback daemon');
  const base='http://127.0.0.1:'+port, profile=join(scratch,'profile');
  chrome=spawn(binary,['--headless=new','--remote-debugging-port=0','--user-data-dir='+profile,
    '--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-sync',
    '--disable-component-update','--enable-unsafe-swiftshader','--lang=en-US','about:blank'],{stdio:'ignore'});
  const debuggerPort=await until(async()=> {
    try { return (await readFile(join(profile,'DevToolsActivePort'),'utf8')).split('\n')[0]; }
    catch { return null; }
  },'disposable Chrome debugger');
  const [tab]=await (await fetch('http://127.0.0.1:'+debuggerPort+'/json/list')).json();
  socket=new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((done,reject)=>{
    socket.addEventListener('open',done,{once:true});
    socket.addEventListener('error',reject,{once:true});
  });

  let seq=0, captures=null, chooser=null;
  const pending=new Map();
  const call=(method,params={})=>new Promise((done,reject)=>{
    const id=++seq;
    pending.set(id,{done,reject});
    socket.send(JSON.stringify({id,method,params}));
  });
  socket.addEventListener('message',({data})=>{
    const msg=JSON.parse(data);
    if (msg.method==='Page.screencastFrame') {
      const {sessionId,data,metadata}=msg.params;
      if (captures) captures.push({data,stamp:metadata.timestamp*1000});
      void call('Page.screencastFrameAck',{sessionId});
      return;
    }
    if (msg.method==='Page.fileChooserOpened') {
      chooser=msg.params;
      return;
    }
    const p=pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    if (msg.error) p.reject(Error(JSON.stringify(msg.error)));
    else p.done(msg.result);
  });
  const js=async(expression)=>{
    const result=await call('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    if(result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
    return result.result.value;
  };
  const state=id=>js('window.r8Node('+JSON.stringify(id)+')');
  const find=(role,label)=>js('[...document.querySelectorAll("[data-op-a11y-id]")].map(e=>window.r8Node(e.dataset.opA11yId)).find(n=>n.role==='
    +JSON.stringify(role)+' && n.label?.toLowerCase()==='+JSON.stringify(label.toLowerCase())+')??null');
  // R7 assigns a mirror id to the real IME input when it is a combobox.
  const active=()=>js('document.activeElement.id==="op-ime-input"?"op-ime-input":document.activeElement.dataset.opA11yId||document.activeElement.id');
  const focus=id=>until(async()=>await active()===String(id),'focus on '+id);
  const mouse=(type,x,y,button='none',buttons=0)=>call('Input.dispatchMouseEvent',
    {type,x,y,button,buttons,clickCount:type==='mouseMoved'?0:1});
  const at=(x,y,button='left')=>async()=>{
    await mouse('mouseMoved',x,y);
    await mouse('mousePressed',x,y,button,button==='right'?2:1);
    await mouse('mouseReleased',x,y,button);
  };
  const click=async(id)=>{
    const {box:[x,y,w,h]}=await state(id);
    return at(x+w/2,y+h/2)();
  };
  const key=async(key,code=key,modifiers=0)=>{
    const windowsVirtualKeyCode={
      Enter:13,Escape:27,Tab:9,ArrowDown:40,ArrowUp:38,Home:36,End:35,
    }[key] ?? key.toUpperCase().charCodeAt(0);
    for (const type of ['rawKeyDown','keyUp']) await call('Input.dispatchKeyEvent',{type,key,code,modifiers,windowsVirtualKeyCode});
  };
  const media=reduce=>call('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:reduce?'reduce':'no-preference'},
  ]});
  const png=async(width,name)=>{
    const {data}=await call('Page.captureScreenshot',{format:'png'});
    await writeFile(join(output,'canvas-'+width+'-'+name+'.png'),Buffer.from(data,'base64'));
    return data;
  };
  const doc=async()=> {
    const value=await (await fetch(base+'/api/mcp/document',{cache:'no-store'})).json();
    return value.document;
  };
  const descendants=function*(node) {
    yield node;
    for (const child of [...node.children??[],...node.pages??[]]) yield* descendants(child);
  };
  const matches=(value,predicate)=>[...descendants(value)].find(predicate);
  const rectName=async()=>matches(await doc(),n=>n.id==='square-card')?.name;
  const same=(actual, expected, message, tolerance=.07)=>assert.ok(
    actual && actual.every((n,i)=>Math.abs(n-expected[i])<=tolerance),
    message+' got '+JSON.stringify(actual)+' expected '+JSON.stringify(expected));

  // Capture compositor PNG frames alongside (but independently from)
  // layout/focus sampling. Pick a frame observed inside the transition.
  const record=async(event, act, width, name, boundsId, closing=false)=>{
    if(name) {
      captures=[];
      await call('Page.startScreencast',{format:'png',everyNthFrame:1});
    }
    await js('window.r8Record('+JSON.stringify(event)+')');
    await act();
    const result=await js('window.r8Trace');
    assert.ok(result.input && result.frames.length>5,'trusted input/frame sequence');
    if(!name) return {frames:result.frames};
    await call('Page.stopScreencast');
    const layer=boundsId===PRIMITIVES?'primitives':'layer';
    const finalRect=result.frames.at(closing?0:-1)[layer];
    assert.ok(finalRect,'measured stable panel');
    const frames=result.frames;
    const moving=frames.filter(f=>f.afterInput && f[layer] && f[layer][2]<finalRect[2]-.075);
    assert.ok(moving.length>=2,'intermediate geometry for '+name);
    const first=moving[0].t, last=moving.at(-1).t;
    const bins=captures.map(c=>({...c,t:c.stamp-result.input})).filter(c=>c.t>=first-8 && c.t<=last+8);
    assert.ok(bins.length,'compositor PNG during '+name+' t='+captures.map(c=>round(c.stamp-result.input)));
    const pick=bins.sort((a,b)=>Math.abs(a.t-85)-Math.abs(b.t-85))[0];
    const bitmap=Buffer.from(pick.data,'base64');
    await writeFile(join(output,'canvas-'+width+'-'+name+'.png'),bitmap);
    captures=null;
    return {frames:result.frames,middle:{t:round(pick.t),width:bitmap.readUInt32BE(16),height:bitmap.readUInt32BE(20)}};
  };
  const cameraProbe=(png,box,width)=>{
    const image=screenPng(png), dpr=image.width/width;
    const [x,y,w,h]=box;
    return [0.1,0.27,0.44,0.60,0.76].flatMap(sy=>[0.12,0.31,0.52,0.69].map(sx=>
      [...image.pixel(Math.floor((x+w*sx)*dpr),Math.floor((y+h*sy)*dpr))]));
  };
  const noIntermediate=(phase,layer,stable)=>phase.frames.every(f=>!f[layer] || f[layer][2]===stable[2]);

  await call('Page.enable');
  await call('Page.addScriptToEvaluateOnNewDocument',{source:
    'window.r8Node=id=>{'
    +'const e=document.querySelector(\'[data-op-a11y-id="\'+id+\'"]\'); if(!e)return null;'
    +'const [x,y,r,b]=e.dataset.opBounds.split(",").map(Number);'
    +'return {id,box:[x,y,r-x,b-y],label:e.getAttribute("aria-label"),role:e.getAttribute("role"),'
    +'selected:e.getAttribute("aria-selected"),disabled:e.getAttribute("aria-disabled"),pressed:e.getAttribute("aria-pressed")};};'
    +'window.r8Record=event=>{let stamp;window.addEventListener(event,e=>{if(e.isTrusted)stamp=performance.now()},'
    +'{once:true,capture:true});const start=performance.now(),frames=[];'
    +'window.r8Trace=new Promise(resolve=>{const f=()=>{const now=performance.now(),b=id=>window.r8Node(id)?.box??null;'
    +'frames.push({t:+(now-(stamp??start)).toFixed(2),afterInput:stamp!==undefined,primitives:b("71001"),'
    +'layer:b("71003"),trigger:b("71000"),canvas:b("4000"),focus:document.activeElement?.dataset.opA11yId??document.activeElement?.id});'
    +'if(now-(stamp??start)<272)requestAnimationFrame(f);else resolve({frames,input:stamp&&performance.timeOrigin+stamp});};f()});};',
  });

  const runs=[];
  for (const [width,height] of [[1298,1029],[820,760]]) {
    await call('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:2,mobile:false});
    await media(false);
    await call('Page.navigate',{url:base+'/?locale=en-US'});
    await until(async()=>{try{return await state(TRIGGER);}catch{return null;}},'CanvasKit Primitives trigger');
    await until(()=>js('performance.getEntriesByType("resource").some(e=>new URL(e.name).pathname==="/api/mcp/document")'),'daemon initial poll');
    await js('new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))');
    const viewport=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,'
      +'dark:matchMedia("(prefers-color-scheme:dark)").matches,backing:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
    assert.deepEqual(viewport,{width,height,dpr:2,dark:true,backing:[width*2,height*2]});
    const trigger=await state(TRIGGER), main=await state(MAIN), toolbar=await state('3000');
    assert.ok(main.box[1]+main.box[3]<=trigger.box[1],'main tool and chevron do not overlap');
    await click(MAIN);
    await until(async()=>(await state(MAIN)).pressed==='true','main Rect tool selected without popover');
    assert.equal(await state(PRIMITIVES),null);
    await key('v','KeyV');
    await until(async()=>(await state(MAIN)).pressed==='false','back to Move');
    const canvas1=(await state('4000')).box;
    const primitiveBefore=await png(width,'primitives-before');
    const open=await record('mousedown',()=>click(TRIGGER),width,'primitives-enter-mid',PRIMITIVES);
    const primitive=await state(PRIMITIVES);
    assert.equal(primitive.role,'menu');
    assert.equal(await active(),PRIMITIVES);
    same(primitive.box,[toolbar.box[0]+toolbar.box[2]+6,trigger.box[1],185.875,206],
      'Primitives follows its actual chevron');
    if (width===1298) same(primitive.box,[436,432.5,185.875,206],'Pen main viewport');
    assert.equal((await find('menuitem','Rectangle')).selected,'true');
    const primitiveOpen=await png(width,'primitives-open');
    const escape=await record('keydown',()=>key('Escape'),width,'primitives-exit-mid',PRIMITIVES,true);
    assert.equal(escape.frames.at(-1).primitives,null);
    assert.equal(escape.frames.at(-1).focus,TRIGGER);
    assert.ok(escape.frames.every(f=>!f.primitives || f.focus===PRIMITIVES),'keeps focus through the exit');
    const primitiveEscaped=await png(width,'primitives-escaped');
    assert.deepEqual(cameraProbe(primitiveBefore,canvas1,width),cameraProbe(primitiveEscaped,canvas1,width),
      'Primitives did not shift artwork/camera');
    await click(TRIGGER);
    await focus(PRIMITIVES);
    const [px,py,pw,ph]=primitive.box;
    await call('Input.dispatchMouseEvent',{type:'mouseWheel',x:px+pw/2,y:py+ph/2,deltaY:54,deltaX:0});
    const starter=await until(()=>find('menuitem','Card grid generator'),'additional real actions are reachable by scroll');
    await key('End');
    await until(async()=>{
      const item=await state(await active());
      return item?.role==='menuitem' && item.id==='71109';
    },'End reveals the last existing generator entry');
    await key('Escape');
    await focus(TRIGGER);
    const rectangle=await until(()=>find('treeitem','Rectangle'),'real Rectangle Layer row');
    await click(rectangle.id);
    await until(async()=>(await state(rectangle.id)).selected==='true','real layer selection');
    const eye=await find('button','Rectangle · Toggle Visibility');
    assert.ok(eye && eye.pressed==='true');
    const [x,y,w,h]=rectangle.box;
    const clickPoint=[Math.min(Math.max(199,x+13),x+w-45),y+h/2];
    const openContext=at(...clickPoint,'right');
    const canvas2=(await state('4000')).box;
    const layerBefore=await png(width,'layer-before');
    const layerOpen=await record('mousedown',openContext,width,'layer-enter-mid',LAYERS);
    const layer=await state(LAYERS);
    assert.equal(await active(),LAYERS);
    same(layer.box.slice(0,2),[clickPoint[0]+2,clickPoint[1]-5],
      'non-edge right-click matches the Pen pointer offset');
    assert.ok(layer.box[0]+layer.box[2]<width && layer.box[1]+layer.box[3]<height);
    const disabled=await find('menuitem','Group Selection');
    assert.equal(disabled.disabled,'true');
    await click(disabled.id);
    assert.equal(await active(),LAYERS);
    assert.equal((await state(rectangle.id)).selected,'true');
    const layerOpenImage=await png(width,'layer-open');
    const layerEscape=await record('keydown',()=>key('Escape'),width,'layer-exit-mid',LAYERS,true);
    assert.equal(layerEscape.frames.at(-1).layer,null);
    assert.equal(layerEscape.frames.at(-1).focus,rectangle.id);
    assert.ok(layerEscape.frames.every(f=>!f.layer || f.focus===LAYERS));
    assert.equal((await state(eye.id)).pressed,eye.pressed,'Escape never toggled visibility');
    assert.equal((await state(rectangle.id)).selected,'true');
    const layerEscaped=await png(width,'layer-escaped');
    assert.deepEqual(cameraProbe(layerBefore,canvas2,width),cameraProbe(layerEscaped,canvas2,width),
      'context menu did not shift artwork/camera');
    for(const [name,before,after] of [
      ['primitives-enter-mid',primitiveBefore,primitiveOpen],['primitives-exit-mid',primitiveOpen,primitiveEscaped],
      ['layer-enter-mid',layerBefore,layerOpenImage],['layer-exit-mid',layerOpenImage,layerEscaped],
    ]) {
      const mid=(await readFile(join(output,'canvas-'+width+'-'+name+'.png'))).toString('base64');
      assert.ok(mid!==before && mid!==after,'distinct compositor image for '+name);
    }

    await openContext();
    await focus(LAYERS);
    await key('f','KeyF',2);
    assert.equal(await state('43200'),null,'an open Layer menu owns the Find shortcut');
    await key('Escape');
    await focus(rectangle.id);
    await key('f','KeyF',2);
    await until(async()=>await js('document.activeElement.id')==='op-ime-input'
      && await js('document.activeElement.dataset.opA11yId')==='43201',
      'Find uses the real input with its own semantic ID');
    await call('Input.insertText',{text:'Rectangle'});
    await until(()=>js('document.activeElement.value==="Rectangle" && !!document.activeElement.getAttribute("aria-activedescendant")'),
      'typed Find query reaches the real result list');
    await key('Escape');
    await until(async()=>!await state('43200'),'Find Esc reaches the editor');
    assert.notEqual(await active(),rectangle.id,'Find does not return to the stale Layer row');

    await openContext();
    await focus(LAYERS);
    const layerActions=await find('menuitem','Layer actions');
    const settings=await find('menuitem','Settings');
    await key('End');
    await until(async()=>await active()===settings.id,'End focuses Settings');
    await key('ArrowUp');
    await until(async()=>await active()===layerActions.id,'Up returns to Layer actions');
    await key('ArrowRight');
    const rename=await until(()=>find('menuitem','Rename'),'Layer actions opens the real Rename row');
    await until(async()=>await active()===rename.id,'keyboard focus enters Rename');
    await key('Enter');
    await focus('op-ime-input');
    await key('a','KeyA',2);
    await call('Input.insertText',{text:'Rectangle R8'});
    await key('Enter');
    await until(async()=>(await state(rectangle.id)).label==='Rectangle R8','inline rename committed');
    const renamed=await until(async()=>await rectName()==='Rectangle R8' && await rectName(),'daemon sees edited name');
    await png(width,'renamed');
    await key('z','KeyZ',2);
    const undoRename=await until(async()=>await rectName()==='Rectangle' && await rectName(),'undo restores original name');

    await click(TRIGGER);
    await focus(PRIMITIVES);
    await key('ArrowDown');
    await key('ArrowDown');
    await focus((await find('menuitem','Ellipse')).id);
    await key('Enter');
    await until(async()=>(await state(MAIN)).label==='Ellipse' && (await state(MAIN)).pressed==='true','actual Ellipse tool selected');
    const [cx,cy,cw,ch]=(await state('4000')).box;
    const sx=cx+Math.min(105,cw*.25),sy=cy+Math.min(480,ch*.6);
    await mouse('mouseMoved',sx,sy);
    await mouse('mousePressed',sx,sy,'left',1);
    await mouse('mouseMoved',sx+58,sy+44,'left',1);
    await mouse('mouseReleased',sx+58,sy+44,'left');
    const drawn=await until(async()=>matches(await doc(),n=>n.type==='ellipse'),'real drawn ellipse in daemon document');
    await png(width,'drawn');
    await key('z','KeyZ',2);
    await until(async()=>!matches(await doc(),n=>n.id===drawn.id),'undo removes actual ellipse');
    await key('v','KeyV');

    await media(true);
    await click(rectangle.id); // settle media, reselect actual row after undo
    await until(async()=>(await state(rectangle.id)).selected==='true','Rectangle reselected');
    const reducedOpen=await record('mousedown',()=>click(TRIGGER),width);
    const reducedEscape=await record('keydown',()=>key('Escape'),width);
    const reducedLayer=await record('mousedown',openContext,width);
    const reducedLayerEscape=await record('keydown',()=>key('Escape'),width);
    for(const phase of [reducedOpen,reducedEscape]) assert.ok(noIntermediate(phase,'primitives',primitive.box));
    for(const phase of [reducedLayer,reducedLayerEscape]) assert.ok(noIntermediate(phase,'layer',layer.box));
    assert.equal(reducedEscape.frames.at(-1).focus,TRIGGER);
    assert.equal(reducedLayerEscape.frames.at(-1).focus,rectangle.id);
    assert.equal((await state(eye.id)).pressed,eye.pressed);

    await click('3010');
    const collapsed=await until(async()=>{
      const node=await state(TRIGGER);
      return node?.box[0]<20 && node;
    },'collapsed rail trigger');
    await click(TRIGGER);
    await focus(PRIMITIVES);
    const moved=await state(PRIMITIVES);
    same(moved.box,[50,collapsed.box[1],185.875,206],'menu follows the relocated toolbar');
    await png(width,'primitives-collapsed-rail');
    await key('Escape');
    await focus(TRIGGER);
    await click('3010');
    const modalPriority=[];
    for (const [name,triggerId,rootId] of [['Goodies','42100','42101'],['Dashboard','43100','43101'],['Run Settings','43000','43001']]) {
      if (!await state(triggerId)) continue;
      await click(triggerId);
      await until(()=>state(rootId),name+' opened');
      await openContext();
      assert.equal(await state(LAYERS),null,name+' has priority over Layers right-click');
      assert.ok(await state(rootId));
      await key('Escape');
      await until(async()=>!await state(rootId),name+' Escape still closes it');
      if (name==='Run Settings') await focus('op-ime-input');
      modalPriority.push(name);
    }

    // Exercise the semantic activation separately from the painted menu
    // clicks and keyboard navigation. Chrome intercepts only this test file.
    const importSvg=join(scratch,'r8-semantic-import.svg');
    await writeFile(importSvg,'<svg xmlns="http://www.w3.org/2000/svg" width="48" height="32"><rect width="48" height="32" fill="#ad2e74"/></svg>');
    await click(TRIGGER);
    try {
      await focus(PRIMITIVES);
    } catch (error) {
      await writeFile(join(output,'semantic-import-focus.json'),JSON.stringify({
        active:await active(), popup:await state(PRIMITIVES), trigger:await state(TRIGGER),
      },null,2)+'\n');
      throw error;
    }
    await call('Page.setInterceptFileChooserDialog',{enabled:true});
    chooser=null;
    await call('Runtime.evaluate',{
      expression:'document.querySelector(\'[data-op-a11y-id="71105"]\').click()',userGesture:true,
    });
    const fileHandle=await until(()=>chooser?.backendNodeId,'semantic Primitives action opens the real file chooser');
    await call('DOM.setFileInputFiles',{backendNodeId:fileHandle,files:[importSvg]});
    const imported=await until(async()=>matches(await doc(),n=>n.type==='frame' && n.name==='r8-semantic-import.svg'),
      'semantic import adds an editable SVG viewport');
    assert.equal(imported.children[0].type,'rectangle');
    await key('z','KeyZ',2);
    await until(async()=>!matches(await doc(),n=>n.id===imported.id),'undo removes the imported frame');
    await call('Page.setInterceptFileChooserDialog',{enabled:false});
    runs.push({viewport,trigger,main,primitive,layer,open,escape,layerOpen,layerEscape,reducedOpen,
      reducedEscape,reducedLayer,reducedLayerEscape,rectangle,eye,clickPoint,disabled,moved,starter,modalPriority,
      receipt:{renamed,undoRename,drawn,undoDrawing:true,visibleAfterEscape:true,canvasCameraStable:true,
        findAfterLayersUsesIme:true,semanticImport:{childType:imported.children[0].type,undo:true}}});
    console.log('PASS '+width+'×'+height+' DPR2 | Primitives '+primitive.box+' | right-click '+layer.box+
      ' | both focus returns, reduced, rename/undo, real ellipse/undo');
  }
  await writeFile(join(output,'canvas-menu-trace.json'),JSON.stringify({chrome:await js('navigator.userAgent'),runs},null,2)+'\n');
} finally {
  socket?.close();
  chrome?.kill();
  daemon?.stdin.end();
  await Promise.all([chrome,daemon].map(proc=>closed(proc)?null:new Promise(done=>proc.once('exit',done))));
  await rm(scratch,{recursive:true,force:true,maxRetries:6,retryDelay:100});
}
