import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {bench,style} from './fixture.mjs';
import {chromePaint,inkBounds,photo,recordChrome,rgb,view} from './raster.mjs';

const primary = 'Button / Release action', localOverride = 'Queue draft / instance';
const overview = 'Release desk / Editable overview';
const sha = value=>createHash('sha256').update(value).digest('hex');
const center = ([l,t,r,b])=>[(l+r)/2,(t+b)/2];
const xywh = ([l,t,r,b])=>[l,t,r-l,b-t];
const flatten = list=>list.flatMap(node=>[node,...flatten(node.children??[])]);
export const authored = doc=>flatten(doc.pages.flatMap(p=>p.children));
const byId = (doc,id)=>authored(doc).find(n=>n.id===id);
const roots = doc=>doc.pages.find(p=>p.id==='rd-main').children;
const editableLink = (doc,id)=>roots(doc).find(n=>n.type==='ref'&&n.id===id);
const selectedSource = (doc,id)=>byId(doc,id)?.descendants?.['rd-button'];

export function auditFixture(doc) {
  const nodes=authored(doc);
  const origins=nodes.filter(n=>n.reusable===true);
  const refs=nodes.filter(n=>n.type==='ref');
  assert.equal(new Set(nodes.map(n=>n.id)).size,nodes.length);
  assert.equal(origins.length,7);
  assert(refs.length>=18 && refs.every(n=>origins.some(o=>o.id===n.ref)&&!n.children));
  assert(nodes.some(n=>n.type==='text'));
  assert(!nodes.some(n=>n.type==='image'||JSON.stringify(n.fill??[]).includes('"type":"image"')));
  const table=byId(doc,'rd-register');
  const rows=table.children.filter(n=>n.type==='ref').sort((a,b)=>a.y-b.y)
    .map(n=>n.descendants['rd-row-status'].content);
  assert.deepEqual(rows,['Ready','In review','Blocked','Draft','Ready']);
  return {origins:origins.length,refs:refs.length,authoredNodes:nodes.length,tableRows:rows};
}

async function stop(child,exited) {
  child.stdin.end();
  await Promise.race([exited,delay(900)]);
  if(child.exitCode===null && !child.signalCode) {
    child.kill();
    await Promise.race([exited,delay(900)]);
  }
  if(child.exitCode===null && !child.signalCode) {
    child.kill('SIGKILL');
    await exited;
  }
}

async function withManaged(lab,file,lane,run) {
  const {repo,bundle,server,scratch}=lab;
  const child=spawn(server,['--serve-web','--managed','--host','127.0.0.1','--port','0',
    '--file',file,'--config-root',join(scratch,lane+'-config')],{
    cwd:repo, env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
      OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit'),
      OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER:'0'},
    stdio:['pipe','pipe','pipe'],
  });
  const exited=new Promise(done=>child.once('close',done));
  child.stdin.on('error',()=>{}); // ignore EPIPE when startup failed
  let log='';
  child.stderr.on('data',chunk=>{log=(log+chunk).slice(-6500);});
  const lines=createInterface({input:child.stdout});
  try {
    const {port}=await new Promise((ready,fail)=>{
      const timeout=setTimeout(()=>fail(Error('No managed startup handshake')),9000);
      const settle=fn=>value=>{clearTimeout(timeout);fn(value);};
      lines.once('line',line=>{
        try { settle(ready)(JSON.parse(line)); }
        catch(error) { settle(fail)(error); }
      });
      child.once('error',settle(fail));
      child.once('close',settle(()=>fail(Error('Managed server exited'))));
    });
    assert(Number.isInteger(port)&&port>0);
    return await run('http://127.0.0.1:'+port);
  } catch(error) {
    if(log) await writeFile(join(lab.out,lane+'-server.log'),log);
    throw error;
  } finally {
    lines.close();
    await stop(child,exited);
  }
}

async function mounted(b,base,hashes) {
  const local=localBoot(base);
  const admit=new Set(['/api/mcp/document','/api/file/save']);
  const guard=await guardNetwork(b,(u,m)=>local(u,m)||
    u.origin===base&&m==='POST'&&admit.has(u.pathname));
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const response = async (path,after=0)=>until(()=>b.events.slice(after)
    .find(e=>e.method==='Network.responseReceived'&&e.params.response.url===base+path),
  'real HTTP '+path,18000);
  for(const [path,expected] of [
    ['/pkg/op_host_web.js',hashes.js], ['/pkg/op_host_web_bg.wasm',hashes.wasm],
    ['/canvaskit/canvaskit.wasm',hashes.skiaWasm],
  ]) {
    assert.equal((await response(path)).params.response.status,200);
    const network=await fetch(base+path,{signal:AbortSignal.timeout(12000)});
    assert(network.ok);
    assert.equal(sha(new Uint8Array(await network.arrayBuffer())),expected,'served '+path);
  }
  const read=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    description:e.getAttribute('aria-description'),pressed:e.getAttribute('aria-pressed'),
    selected:e.getAttribute('aria-selected'),box:e.dataset.opBounds.split(',').map(Number)
  })).filter(({box:[l,t,r,b]})=>l<r&&t<b)`);
  const lookup=async (target,role)=>(await read()).find(e=>
    (e.id===String(target)||e.label===target)&&(!role||e.role===role));
  const find=(target,role)=>until(()=>lookup(target,role),String(target),12000);
  const click=async (target,role)=>b.click(center((await find(target,role)).box));
  const tab=async id=>{
    const current=await lookup(id);
    if(!current && (await find(1022)).pressed==='false') await click(1022);
    if((await find(id)).pressed!=='true') await click(id);
    await until(async()=>(await lookup(id))?.pressed==='true','active left tab '+id);
  };
  await tab(1011);
  await find(overview,'treeitem');
  assert.equal(await b.js('window.devicePixelRatio'),2);
  assert.equal((await response('/api/mcp/document')).params.response.status,200);
  const api=async path=>{
    const result=await fetch(base+path,{cache:'no-store',signal:AbortSignal.timeout(4000)});
    assert.equal(result.status,200);
    return result.json();
  };
  return {b,guard,read,lookup,find,click,tab,response,doc:async()=>(await api('/api/mcp/document')).document,
    selection:()=>api('/api/mcp/selection')};
}

async function zoom40(ui) {
  const {b,find,click}=ui;
  const choose=async label=>{
    await click(43510);
    await click(label,'menuitem');
    await until(async()=>!await ui.lookup(43511),'closed zoom popover');
  };
  await choose('Zoom to fit'); // Do not depend on the left pane's key focus.
  await choose('Zoom to 50%');
  assert.equal((await find(43510)).label,'50%');
  // Trusted Ctrl-wheel at the same working-band centre as Fit/50%. CDP
  // sends the wheel displacement in device pixels. The professional
  // canvas applies (1 - .012*dy) to the small CSS delta.
  await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:715,y:565,deltaX:0,
    deltaY:view[2]*(1-0.4/0.5)/0.012,modifiers:2});
  await b.stable();
  assert.equal((await find(43510)).label,'40%','displayed camera after trusted Ctrl-wheel');
}

function board(png) {
  const area=inkBounds(png,[438,57,991,1074],rgb(style.paper));
  assert(area?.devicePixels>100000,'the editable board has real CanvasKit ink');
  const [, ,width,height]=area.box;
  assert(Math.abs(width-bench.board[0]*.4)<=1.1&&Math.abs(height-bench.board[1]*.4)<=1.1,
    'viewport really renders at 40%: '+JSON.stringify(area));
  return area.box;
}

function paintProof(png,area) {
  const [l,t]=area;
  const region=rect=>rect.map((v,i)=>[l,t][i%2]+.4*v);
  const stateShapes=[];
  for(const [name,rect,color] of [
    ['Ready table cells',[48,388,682,460],'#ddecfc'],
    ['In review cell',[48,459,682,534],'#fce9bb'],
    ['Blocked cell',[48,534,682,605],'#fbe0e4'],
    ['Draft cell',[48,604,682,677],'#e9e9ed'],
    ['Invalid field',[750,647,1215,786],style.red],
    ['Checkbox checked',[750,983,1215,1044],style.blue],
    ['Switch off',[750,1214,1215,1274],'#ccccd2'],
    ['Card',[48,1001,683,1382],style.white],
    ['Danger dialog',[750,1718,1216,2013],'#fbe0e4'],
  ]) {
    const ink=inkBounds(png,region(rect),rgb(color),1);
    assert(ink?.devicePixels>=25,name+' is painted, not only in JSON');
    stateShapes.push([name,ink.devicePixels]);
  }
  return stateShapes;
}

function buttonInk(png,area,point,color) {
  const [l,t]=area, [x,y]=point;
  const [screenX,screenY]=[l+x*.4,t+y*.4];
  return inkBounds(png,[screenX-2,screenY+3,screenX+112,screenY+25],rgb(color),1);
}
function buttonWidth(png,area,point,color) {
  const ink=buttonInk(png,area,point,color);
  assert(ink?.devicePixels>400,'actual rendered component fill');
  return ink.box[2];
}

async function commentView(ui,out,name) {
  const {b,find,click,lookup}=ui;
  await ui.tab(1010);
  if(!await lookup('Comments','group')) await click('Comment mode','button');
  await find('No comments yet');
  await zoom40(ui);
  const shot=await photo(b,out,name);
  // Capture the full editable rail while Comments is open, not a
  // selection/hover menu that could be mistaken for the reviewer.
  const edges=await ui.read();
  const rail=await find(3000);
  const pane=await find('Comments','group');
  assert.deepEqual(xywh(pane.box),[992,56,280,1066]);
  assert.equal(await lookup(2000),undefined);
  const tools=edges.filter(({role,box:[l,t,r,b]})=>role==='button'&&
    l>=rail.box[0]&&r<=rail.box[2]&&t>=rail.box[1]&&b<=rail.box[3]);
  assert(tools.some(tool=>tool.label.startsWith('Text')),'editable rail retained');
  const tabs=edges.filter(e=>['1010','1011','1012','1013','1014'].includes(e.id));
  assert.equal(tabs.length,5);
  const layout={zoom:(await find(43510)).label,pixels:chromePaint(shot),
    toolbar:xywh(rail.box),tools:tools.map(e=>e.label),comments:xywh(pane.box),
    tabs:tabs.map(e=>[e.label,xywh(e.box)]), zoomControl:xywh((await find(6000)).box)};
  const result={shot,layout,area:board(shot)};
  await click('Resolved','tab');
  await find('No resolved comments');
  await click('Open','tab');
  await find('No comments yet');
  layout.commentsTabs=['Resolved','Open'];
  return result;
}

async function editWidth(ui,id,control,value,out) {
  const {b,click,find}=ui;
  await click(control,'treeitem');
  await until(async()=>(await ui.selection()).selectedIds?.includes(id),'selection of '+id);
  const pane=await find(2000);
  await photo(b,out,id+'-inspector');
  // R223's legacy reusable/ref inspector dimensions field is painted
  // but not a named accessibility control. Use its measured W pill.
  const dx=60,dy=id==='rd-button'?384:413;
  await b.click([pane.box[0]+dx,pane.box[1]+dy]);
  await until(()=>b.js('document.activeElement?.id==="op-ime-input"'),'real width IME for '+id,4000);
  const mods=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
  await b.cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'a',code:'KeyA',modifiers:mods,
    windowsVirtualKeyCode:65,commands:['selectAll']});
  await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:mods,windowsVirtualKeyCode:65});
  await b.cdp('Input.insertText',{text:String(value)});
  await b.key('Enter');
  await until(()=>b.js('document.activeElement?.id!=="op-ime-input"'),'width commit');
}

export async function exerciseEditor(lab,file,seed) {
  const {out,hashes,frontDrop}=lab;
  const placed=await withManaged(lab,file,'editor',base=>recordChrome(async b=>{
    const ui=await mounted(b,base,hashes);
    const baseline=await ui.doc();
    const fixture=auditFixture(baseline);
    // New instances share the origin's visible name. Retain the origin's
    // stable Layers control before the placement adds another row with it.
    const sourceControl=(await ui.find(primary,'treeitem')).id;
    const initial=await commentView(ui,out,'editable-chat-comments');
    const proof=paintProof(initial.shot,initial.area);
    await ui.tab(1013);
    const command=await ui.find('Insert instance: '+primary,'button');
    await photo(b,out,'editable-components');

    assert.deepEqual((await ui.selection()).selectedIds,[]);
    const [l,t]=initial.area;
    const wantedCenter=[bench.drop[0]+bench.sourceWidth/2,bench.drop[1]+bench.buttonHeight/2];
    const aim=wantedCenter.map((v,i)=>Math.round([l,t][i]+v*.4));
    const drop=async (row,markerName)=>{
      const noMarker=screenPng(await b.shot());
      let changed;
      await b.drag(center(row.box),aim,{mid:async()=>{
        const data=await b.shot();
        if(markerName) await writeFile(join(out,markerName+'.png'),Buffer.from(data,'base64'));
        const marker=screenPng(data);
        changed=0;
        for(let y=aim[1]*2-22;y<=aim[1]*2+22;y++) for(let x=aim[0]*2-22;x<=aim[0]*2+22;x++) {
          if(marker.pixel(x,y).some((v,i)=>Math.abs(v-noMarker.pixel(x,y)[i])>25)) changed++;
        }
        assert(changed>70,'visible marker at the real pointer destination');
      }});
      const ref=await until(async()=>roots(await ui.doc()).find(n=>n.type==='ref'&&n.ref==='rd-button'
        &&n.id!=='rd-button-override'),'page-root Ref from real drop',10000);
      assert(!ref.children&&!ref.descendants);
      assert(Math.abs(ref.x-bench.drop[0])<3&&Math.abs(ref.y-bench.drop[1])<3,
        'Ref top-left follows the pointer-centred drop '+JSON.stringify([ref.x,ref.y]));
      return {ref,changed};
    };

    const first=await drop(command,frontDrop?'editable-drop-marker':undefined);
    const initialPlacement=await photo(b,out,frontDrop?'editable-no-selection-placed':'editable-drop-behind-board');
    const ink=buttonInk(initialPlacement,initial.area,[first.ref.x,first.ref.y],style.blue);
    const place=roots(await ui.doc());
    if(frontDrop) {
      assert(ink,'the physical drop must visibly paint the retained Ref above the board');
      assert.equal(place[0].id,first.ref.id);
      assert.deepEqual(place.slice(1),roots(baseline),'the other children retain their relative order');
    } else {
      assert.equal(ink,null,'historical R223 result, not the repaired expectation');
      assert.equal(place.at(-1).id,first.ref.id);
    }
    const mod=await b.js('navigator.platform.includes("Mac") ? 4 : 2');
    await b.key('z','KeyZ',mod);
    await until(async()=>!editableLink(await ui.doc(),first.ref.id),'one Undo removes the drop');
    assert.deepEqual((await ui.doc()).pages,baseline.pages);

    let placement=first;
    if(frontDrop) {
      await b.key('z','KeyZ',mod|8);
      await until(async()=>roots(await ui.doc())[0]?.id===first.ref.id,'one Redo restores frontmost authored Ref');
      assert.deepEqual(editableLink(await ui.doc(),first.ref.id),first.ref);
    } else {
      await ui.tab(1011);
      await ui.click(overview,'treeitem');
      await until(async()=>(await ui.selection()).selectedIds?.includes('rd-board'),'real board anchor');
      await ui.tab(1013);
      placement=await drop(await ui.find('Insert instance: '+primary,'button'),'editable-drop-marker');
    }
    const {ref,changed}=placement;
    const coords=[ref.x,ref.y];
    const dropped=await photo(b,out,'editable-placed');
    const inheritedBefore=buttonWidth(dropped,initial.area,coords,style.blue);
    assert(Math.abs(inheritedBefore-bench.sourceWidth*.4)<2);

    await ui.click('Comment mode','button');
    await until(async()=>!await ui.lookup('Comments','group'),'Inspector can return after Comments');
    await ui.tab(1011);
    await editWidth(ui,'rd-button-override',localOverride,bench.overrideWidth,out);
    await until(async()=>{
      const d=await ui.doc();
      return selectedSource(d,'rd-button-override')?.width===bench.overrideWidth;
    },'instance-only width override is not a detached frame',10000);
    assert.equal(byId(await ui.doc(),'rd-button').width,bench.sourceWidth);
    await editWidth(ui,'rd-button',sourceControl,bench.sourceEditedWidth,out);
    const live=await until(async()=>{
      const d=await ui.doc();
      return byId(d,'rd-button').width===bench.sourceEditedWidth&&d;
    },'edit source width through real Inspector',10000);
    assert.deepEqual(editableLink(live,ref.id),ref,'source edit leaves an inherited Ref unchanged');
    assert.equal(selectedSource(live,'rd-button-override').width,bench.overrideWidth);
    assert.equal(byId(live,'rd-button-override').descendants['rd-button-label'].content,'Queue draft');
    assert.deepEqual(byId(live,'rd-board'),byId(baseline,'rd-board'),'the authored scene stays intact');

    await b.key('Escape');
    const after=await commentView(ui,out,'editable-overrides');
    const inheritedAfter=buttonWidth(after.shot,after.area,coords,style.blue);
    const instanceWidth=buttonWidth(after.shot,after.area,bench.override,style.violet);
    assert(Math.abs(inheritedAfter-bench.sourceEditedWidth*.4)<2 && inheritedAfter-inheritedBefore>17);
    assert(Math.abs(instanceWidth-bench.overrideWidth*.4)<2);

    assert((await readFile(file)).equals(seed),'no disk write before Save');
    await ui.click(43540);
    const before=b.events.length;
    await ui.click('Save','menuitem');
    const save=await ui.response('/api/file/save',before);
    assert.equal(save.params.response.status,200);
    const saved=await readFile(file);
    const disk=JSON.parse(saved);
    assert.deepEqual(disk.pages,live.pages,'the bound file retains the scene and authored links');
    assert.deepEqual(disk.pages[1],baseline.pages[1],'other page sources are unchanged');
    assert(ui.guard.result().delivered.every(([,origin])=>origin===base));
    return {browser:(await b.cdp('Browser.getVersion')).product,
      fixture,layout:initial.layout,board:initial.area,paint:proof,ref,
      drop:{screen:aim,document:coords,changedMarkerDevicePixels:changed},
      noSelectionDrop:{refWasFirstRoot:frontDrop,refWasLastRoot:!frontDrop,paintedFill:!!ink,
        realUndoRestored:true,realRedoRestored:frontDrop},
      override:{values:byId(live,'rd-button-override').descendants,
        sourceWidth:bench.sourceEditedWidth,inheritedBefore,inheritedAfter,instanceWidth},
      saveHttp:200,savedSha256:sha(saved)};
  }));

  const cold=await withManaged(lab,file,'cold',base=>recordChrome(async b=>{
    const ui=await mounted(b,base,hashes);
    const live=await ui.doc();
    const frozen=JSON.parse(await readFile(file));
    assert.deepEqual(live.pages,frozen.pages);
    assert.deepEqual(editableLink(live,placed.ref.id),placed.ref);
    const {area,shot}=await commentView(ui,out,'editable-cold');
    const inherited=buttonWidth(shot,area,placed.drop.document,style.blue);
    const instance=buttonWidth(shot,area,bench.override,style.violet);
    assert(Math.abs(inherited-placed.override.inheritedAfter)<=1);
    assert(Math.abs(instance-placed.override.instanceWidth)<=1);
    assert(ui.guard.result().delivered.every(([,origin])=>origin===base));
    assert.equal(sha(await readFile(file)),placed.savedSha256);
    return {freshDaemonAndProfile:true,refId:placed.ref.id,zoom:'40%',inherited,instance};
  }));
  return {...placed,cold};
}
