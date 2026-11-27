#!/usr/bin/env node
// R34 real CanvasKit mixed selection, Inspector keys, undo and detached file readback.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFile,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';

const [,,dest,pkg,mode='verify']=process.argv;
assert.ok(dest&&pkg&&['observe','verify'].includes(mode),'Usage: replay-mixed-inspector.mjs OUTPUT BUNDLE [observe|verify]');
const out=resolve(dest), bundle=await realpath(pkg);
await mkdir(out,{recursive:true});
const repo=fileURLToPath(new URL('..',import.meta.url));
const fixture=join(repo,'docs/testing/fixtures/editor-mixed-inspector.op');
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const labels={'studio-text':'Text','studio-rect':'Rectangle','studio-review':'Review copy','studio-spare':'Unselected'};
const [textId,rectId,reviewId,spareId]=Object.keys(labels), pair=[textId,rectId], range=[...pair,reviewId];
const center=e=>[(e.bounds[0]+e.bounds[2])/2,(e.bounds[1]+e.bounds[3])/2];
const children=doc=>doc.pages[0].children.find(n=>n.id==='panel-board').children;
const node=(doc,id)=>children(doc).find(n=>n.id===id);
const typeValues=(doc,ids=range)=>ids.map(id=>{
  const n=node(doc,id);
  return {id:n.id,fontSize:n.fontSize??null,lineHeight:n.lineHeight??null,
    width:n.width??null,height:n.height??null,growth:n.textGrowth??null};
});

async function withDaemon(use){
  const work=await mkdtemp(join(tmpdir(),'op-r34-product-'));
  const file=join(work,'mixed-inspector.op');
  let worker;
  try{
    await copyFile(fixture,file);
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(work,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,fail)=>{
      createInterface({input:worker.stdout}).once('line',line=>{try{ready(JSON.parse(line));}catch(e){fail(e);}});
      worker.once('error',fail);
      worker.once('exit',code=>fail(Error('Daemon exit '+code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:'+port,file);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();
      await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);
    }
    await rm(work,{recursive:true,force:true});
  }
}

function signatures(base64,pane,rail){
  const {width,height,pixel}=screenPng(base64);
  const core=createHash('sha256'), inspector=createHash('sha256');
  const byte=Buffer.alloc(3);
  let blueSamples=0;
  for(let y=124;y<height-250;y+=4){
    for(let x=Math.ceil(2*rail[2]+16);x<2*pane[0]-16;x+=4){
      pixel(x,y).copy(byte);
      core.update(byte);
      if(byte[2]>211&&byte[0]<98&&byte[1]>100&&byte[1]<174)blueSamples++;
    }
  }
  for(let y=Math.ceil(pane[1]*2+6);y<Math.floor(pane[3]*2-6);y+=4){
    for(let x=Math.ceil(pane[0]*2+6);x<Math.min(width,Math.floor(pane[2]*2-6));x+=4){
      inspector.update(pixel(x,y));
    }
  }
  return {canvas:core.digest('hex'),panelPixels:inspector.digest('hex'),blueSamples};
}

function rangeOutlines(base64,pane,rail){
  const {height,pixel}=screenPng(base64);
  let left=Infinity,right=0,top=Infinity,bottom=0;
  for(let y=121;y<height-72;y+=2)for(let x=Math.ceil(2*(rail[2]+8));x<2*(pane[0]-8);x+=2){
    if(pixel(x,y).every(c=>c>=251)){
      left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);
    }
  }
  assert.ok(right-left>56&&bottom-top>52,'visible white artboard bounds');
  return [[textId,68,97,95],[rectId,287,130,126],[reviewId,160,242,92]].map(([id,x,y,w])=>{
    const edge=top+y*(bottom-top)/346;
    const points=Array.from({length:8},(_,i)=>Math.round(left+(x+w*(i+1)/9)*(right-left)/546));
    const hits=points.filter(px=>[-3,-2,-1,0,1,2,3].some(dy=>{
      const [r,g,b]=pixel(px,Math.round(edge)+dy);
      return r<98&&g>100&&g<174&&b>211;
    })).length;
    assert.ok(hits>=6,id+' has its own painted selection outline');
    return {id,y:edge/2,samples:8,hits};
  });
}

const receipts=[];
const sizes=[[1298,1029],[820,700]].filter(([w])=>!process.env.OPENPENCIL_REPLAY_WIDTH||+process.env.OPENPENCIL_REPLAY_WIDTH===w);
assert.ok(sizes.length,'OPENPENCIL_REPLAY_WIDTH must be 1298 or 820');
for(const [width,height] of sizes)await withDaemon((url,file)=>withChrome(async b=>{
  const {cdp,js,click,key,size,stable,shot,events}=b;
  const trace={width,height,dpr:2,mode,states:{},actions:{},focus:{}};
  const {states,actions,focus}=trace;
  const save=async label=>{
    await stable();
    const data=await shot();
    await writeFile(join(out,width+'-'+label+'.png'),Buffer.from(data,'base64'));
    return data;
  };
  const get=async path=>{
    const reply=await fetch(url+path,{cache:'no-store'});
    assert.equal(reply.status,200);
    return reply.json();
  };
  const document=async()=> (await get('/api/mcp/document')).document;
  const selection=()=>get('/api/mcp/selection');
  const ui=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({
    id:e.dataset.opA11yId,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
    selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),
    bounds:e.dataset.opBounds.split(',').map(Number)
  }))`);
  const by=async id=>(await ui()).find(e=>e.id===String(id));
  const named=async(name,role)=>(await ui()).find(e=>e.label===name&&e.role===role);
  const choose=async(id,modifiers=0)=>click(center(await named(labels[id],'treeitem')),{modifiers});
  const currentFocus=()=>js(`(()=>{const e=document.activeElement,r=e.getBoundingClientRect();
    return {id:e.id||e.tagName,a11y:e.dataset.opA11yId||null,role:e.getAttribute('role'),
      name:e.getAttribute('aria-label'),
      bounds:[r.x,r.y,r.width,r.height]};})()`);
  const ime=(matches=()=>true)=>until(async()=>{
    const f=await currentFocus();
    return f.id==='op-ime-input'&&matches(f)&&f;
  },'actual browser IME at the new field');
  const endIme=()=>until(async()=>{const f=await currentFocus();return f.id!=='op-ime-input'&&f;},'Inspector IME off');
  const select=async(ids,tag,{detached=false,pane=true,requireSynced=true}={})=> {
    const sorted=[...ids].sort();
    const actual=await until(async()=>{
      const rows=(await ui()).filter(e=>e.role==='treeitem'&&e.selected==='true');
      const treeIds=rows.map(e=>Object.keys(labels).find(id=>labels[id]===e.label)).sort();
      const s=detached?null:await selection();
      const p=await by(2000);
      if(JSON.stringify(treeIds)!==JSON.stringify(sorted)||
        (s&&requireSynced&&JSON.stringify([...s.selectedIds].sort())!==JSON.stringify(sorted))||Boolean(p)!==pane)return false;
      return {tree:{ids:treeIds,rows:rows.map(e=>e.label)},daemonSelection:s,pane:p??null,zoom:await by(43510)};
    },tag).catch(async error=>{
      await save('selection-miss');
      const rows=(await ui()).filter(e=>e.role==='treeitem'||e.id==='2000');
      throw Error(error.message+' '+JSON.stringify({expected:sorted,rows,selection:detached?null:await selection(),
        focus:await currentFocus(),inputs:await js('window.r34Inputs.slice(-15)')}));
    });
    if(!detached)assert.equal(actual.daemonSelection.activePageId,'inspector');
    if(pane)assert.equal(actual.pane.label,ids.length>1?ids.length+' items':labels[ids[0]]);
    states[tag]=actual;
    return actual;
  };
  const draft=async text=>{
    await key('a','KeyA',2);
    await cdp('Input.insertText',{text});
  };
  const wheel=(x,y,deltaY)=>cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY});
  const undo=()=>key('z','KeyZ',2);
  const canUndo=async()=>{
    await key('p','KeyP',4);
    assert.equal((await ime()).a11y,'43201');
    await cdp('Input.insertText',{text:'Undo'});
    const row=await until(()=>named('Undo','option'),'actual Undo command');
    await key('Escape');
    await until(async()=>!await by(43200),'command palette closes');
    return row.disabled!=='true';
  };
  const docWhen=(label,predicate)=>until(async()=>{
    const now=await document();
    return predicate(now)&&now;
  },label,7000);

  await size(width,height);
  await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
  await until(()=>named('Text','treeitem'),'bound CanvasKit',18000);
  trace.env=await js('({dpr:devicePixelRatio,width:innerWidth,height:innerHeight,dark:matchMedia("(prefers-color-scheme:dark)").matches,canvas:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
  assert.deepEqual(trace.env,{dpr:2,width,height,dark:true,canvas:[width*2,height*2]});
  await js(`(()=>{window.r34Inputs=[];
    for(const t of ['pointerdown','wheel','keydown','beforeinput','focusin','focusout'])
      document.addEventListener(t,e=>window.r34Inputs.push({type:t,key:e.key??null,data:e.data??null,
        trusted:e.isTrusted,shift:e.shiftKey??null,x:e.clientX??null,y:e.clientY??null,
        deltaY:e.deltaY??null,target:e.target.id||e.target.tagName,t:+performance.now().toFixed(2)}),true);
  })()`);
  const publish=async()=>{
    trace.inputs=await js('window.r34Inputs');
    assert.ok(trace.inputs.some(e=>e.type==='pointerdown'&&e.trusted&&e.shift));
    assert.ok(trace.inputs.some(e=>e.type==='wheel'&&e.trusted));
    receipts.push(trace);
    await writeFile(join(out,'receipts.ndjson'),receipts.map(r=>JSON.stringify(r)).join('\n')+'\n');
  };
  await choose(textId);
  await select([textId],'originalText');
  await key('1','Digit1',8);
  await stable();
  await choose(rectId,8);
  const mixed=await select(pair,'mixedTop');
  const bounds=mixed.pane.bounds, rail=(await by(3000)).bounds, [x,y]=bounds;
  assert.equal(x,width-229);
  assert.equal(bounds[2]-x,221);
  const original=await document();
  actions.original=typeValues(original);
  const signaturesBefore=signatures(await save('mixed-top'),bounds,rail);
  await wheel(x+116,Math.min(bounds[3]-43,y+520),626);
  const signaturesAfter=signatures(await save('mixed-scroll'),bounds,rail);
  assert.equal(signaturesBefore.canvas,signaturesAfter.canvas,'Inspector wheel leaves canvas unchanged');
  assert.ok(signaturesBefore.blueSamples>20,'CanvasKit painted selected artwork');
  actions.wheel={deltaY:626,before:signaturesBefore,after:signaturesAfter};
  if(mode==='verify'&&width===820)assert.notEqual(signaturesBefore.panelPixels,signaturesAfter.panelPixels,
    'narrow Inspector actually scrolls instead of displacing the canvas');
  await click(center(await by(2010)));
  await save('mixed-collapsed');
  const collapsed=await select(pair,'collapsed',{pane:false});
  assert.ok(collapsed.zoom.bounds[0]>mixed.zoom.bounds[0]);
  await click(center(await by(2010)));
  await select(pair,'disclosed');
  await wheel(x+116,y+320,-1800);
  await save('mixed-reopened');
  if(mode==='observe'){
    // The pre-R34 selection cache can also reset when a shared Inspector
    // property changes. Keep this separate from the live Layers selection.
    await click([x+68,y+164]);
    await ime();
    await draft('111');
    await key('Enter');
    await endIme();
    await docWhen('baseline shared X write',d=>pair.every(id=>node(d,id).x===111));
    await select(pair,'baselineSelectionAfterWrite',{requireSynced:false});
    await undo();
    const restored=await docWhen('baseline X undo',d=>pair.every(id=>node(d,id).x===node(original,id).x));
    assert.deepEqual(restored.pages,original.pages);
    await publish();
    console.log(width,'exact baseline captures and shared X sync observation');
    return;
  }

  assert.equal(await canUndo(),false);
  const top=()=>wheel(x+116,y+320,-1800);
  const fontViaTab=async()=>{
    await top();
    await click([x+61,y+430]); // Existing R17 Opacity, unchanged before tab.
    const opacity=await ime();
    await key('Tab');
    const font=await ime(f=>f.bounds[0]>x+120);
    assert.ok(opacity.bounds[0]<x+100 && font.bounds[0]>x+120,'Tab reaches the right-hand font field, not a fake stop');
    assert.ok(font.bounds[1]>=y+24 && font.bounds[1]<=bounds[3]+1,'auto-scroll keeps the input anchor in the panel');
    return font;
  };
  const nextLine=async font=>{
    await key('Tab');
    // Canvas layout uses half pixels, but the DOM carrier rounds its coordinates.
    const line=await ime(f=>Math.abs(font.bounds[0]-f.bounds[0]-98.5)<=.5);
    if(width===1298)assert.ok(Math.abs(line.bounds[1]-font.bounds[1]-46)<=1);
    assert.ok(line.bounds[1]>=y+24 && line.bounds[1]<=bounds[3]+1);
    return line;
  };
  const pointerOn=async f=>{
    // The browser's one-pixel IME carrier sits at the row's lower edge.
    const point=[f.bounds[0]+12,f.bounds[1]-12];
    await click(point);
    const hit=await ime().catch(async error=>{
      await save('pointer-miss');
      throw Error(error.message+' '+JSON.stringify({expected:f,point,actual:await currentFocus(),
        pane:bounds,inputs:await js('window.r34Inputs.slice(-8)')}));
    });
    assert.deepEqual(hit.bounds,f.bounds,'same field is a real CanvasKit pointer hit');
    return hit;
  };
  const unchanged=(doc,ids)=>{
    for(const id of ids)assert.deepEqual(node(doc,id),node(original,id),id+' unchanged');
    assert.deepEqual(doc.pages[1],original.pages[1]);
    assert.deepEqual(children(doc).map(n=>n.id),Object.keys(labels));
  };
  const sameNodePage=doc=>assert.deepEqual(doc.pages,original.pages);

  const f=await fontViaTab();
  focus.pairFontPointer=await pointerOn(f);
  await draft('24');
  focus.afterFontTab=await nextLine(f);
  const pairSize=await docWhen('24px persisted to selected text',d=>node(d,textId).fontSize===24);
  unchanged(pairSize,[rectId,reviewId,spareId]);
  assert.equal(node(pairSize,textId).textGrowth,'auto');
  assert.ok(!Object.hasOwn(node(pairSize,textId),'width'));
  actions.pairSize=typeValues(pairSize);
  await save('mixed-font-tab');
  await draft('150%');
  await key('Escape');
  focus.escape=await endIme();
  assert.deepEqual((await document()).pages,pairSize.pages,'Esc drops the pending Line height only');
  // The daemon replaces its document on sync and keeps an independent
  // selection cache. The browser's selection did not change on this edit.
  await select(pair,'afterEscape',{requireSynced:false});
  await undo();
  sameNodePage(await docWhen('one Undo restores original size and authored Auto axes',d=>node(d,textId).fontSize===16));
  assert.equal(await canUndo(),false,'one Font Size transaction');

  const f2=await fontViaTab();
  focus.pairLeading=await pointerOn(await nextLine(f2));
  await draft('150%');
  await key('Enter');
  await endIme();
  const pairLeading=await docWhen('explicit line height authored',d=>node(d,textId).lineHeight===1.5);
  assert.equal(node(pairLeading,textId).fontSize,16);
  unchanged(pairLeading,[rectId,reviewId,spareId]);
  actions.pairLeading=typeValues(pairLeading);
  await save('mixed-line-enter');
  await undo();
  sameNodePage(await docWhen('one Undo restores Auto',d=>node(d,textId).lineHeight==null));
  assert.equal(await canUndo(),false,'one Line height transaction');

  await choose(textId);
  await choose(reviewId,8);
  await select(range,'threeSiblings');
  actions.rangeOutlines=rangeOutlines(await save('three-siblings'),bounds,rail);
  await top();
  const f3=await fontViaTab();
  focus.rangeMixedLeading=await nextLine(f3);
  await key('Enter');
  await endIme();
  sameNodePage(await document());
  assert.equal(await canUndo(),false,'accepting mixed text without editing does not clear it');
  const rangeFont=await fontViaTab();
  await key('Escape');
  await endIme();
  await save('three-mixed-font-values');
  await pointerOn(rangeFont);
  await draft('22');
  await key('Enter');
  await endIme();
  const both22=d=>node(d,textId).fontSize===22&&node(d,reviewId).fontSize===22;
  const rangeSize=await docWhen('both selected texts at 22',both22);
  unchanged(rangeSize,[rectId,spareId]);
  assert.equal(node(rangeSize,reviewId).width,92);
  assert.equal(node(rangeSize,reviewId).textGrowth,'fixed-width');
  actions.rangeSize=typeValues(rangeSize);
  await select(range,'rangeCommitted',{requireSynced:false});
  await save('three-font-enter');
  await undo();
  sameNodePage(await docWhen('one Undo restores 16/20',d=>node(d,textId).fontSize===16&&node(d,reviewId).fontSize===20));
  assert.equal(await canUndo(),false,'one transaction for both text targets');

  const finalFont=await fontViaTab();
  await draft('22');
  focus.finalLeading=await nextLine(finalFont);
  await draft('150%');
  await key('Enter');
  await endIme();
  const bothLeading=d=>[textId,reviewId].every(id=>node(d,id).lineHeight===1.5);
  const final=await docWhen('final font and leading persisted in document',d=>both22(d)&&bothLeading(d));
  unchanged(final,[rectId,spareId]);
  await select(range,'beforeSave',{requireSynced:false});
  const openMenu=async()=>{await click(center(await by(43540))); await until(()=>by(43541),'File menu');};
  const action=label=>until(async()=>(await ui()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),'File '+label);
  let since=events.length;
  await openMenu();
  await click(center(await action(/^Save$/)));
  const saved=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'
    &&new URL(e.params.response.url).pathname==='/api/file/save'),'real Save response');
  assert.equal(saved.params.response.status,200);
  const disk=await until(async()=>{
    const d=JSON.parse(await readFile(file,'utf8'));
    return both22(d)&&bothLeading(d)&&d;
  },'saved .op');
  assert.deepEqual(disk.pages,final.pages);
  actions.saved={status:200,typography:typeValues(disk),children:children(disk).map(n=>n.id),page:disk.pages[1].id};
  await copyFile(file,join(out,width+'-saved.op'));

  await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  since=events.length;
  await openMenu();
  await click(center(await action(/^Open file/i)));
  const chooser=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'real file chooser');
  await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
  await select([],'openedClean',{detached:true,pane:false});
  assert.equal(await canUndo(),false,'reopened history is clean');
  await choose(textId);
  await choose(reviewId,8);
  await select(range,'openedRange',{detached:true});
  const readBackFont=await fontViaTab();
  focus.reopenedTypography=[readBackFont,await nextLine(readBackFont)];
  await key('Escape');
  await endIme();
  await save('reopened');
  const downloads=join(dirname(file),'downloads');
  await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  await openMenu();
  await click(center(await action(/^Save$/)));
  const reopened=await until(async()=>{
    const name=(await readdir(downloads)).find(v=>v.endsWith('.op'));
    if(!name)return false;
    const path=join(downloads,name);
    return {path,doc:JSON.parse(await readFile(path,'utf8'))};
  },'detached Save readback');
  assert.deepEqual(reopened.doc.pages,disk.pages);
  actions.reopened={method:'detached Save download',typography:typeValues(reopened.doc),cleanUndo:true};
  await copyFile(reopened.path,join(out,width+'-reopened.op'));
  await publish();
  console.log(width,'mixed Typography, actual keys, same-parent range, on-disk Save and detached Open PASS');
}));
