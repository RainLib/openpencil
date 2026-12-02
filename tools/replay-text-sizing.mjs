#!/usr/bin/env node
// Trusted Chromium input through the real CanvasKit editor, using only local scratch copies.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {copyFile,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';

const [,,dest,pkg,mode='verify']=process.argv;
assert.ok(dest&&pkg&&['verify','observe'].includes(mode),'Usage: replay-text-sizing.mjs OUTPUT BUNDLE [verify|observe]');
const out=resolve(dest), bundle=await realpath(pkg);
const repo=fileURLToPath(new URL('..',import.meta.url));
const fixture=join(repo,'docs/testing/fixtures/editor-text-sizing.op');
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const textId='measure-text';
const textFor=doc=>doc.pages[0].children[0].children.find(n=>n.id===textId);
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
const sizing=n=>({growth:n.textGrowth??null,w:n.width??null,h:n.height??null,font:n.fontSize,line:n.lineHeight??null});
const point=e=>[(e.bounds[0]+e.bounds[2])/2,(e.bounds[1]+e.bounds[3])/2];
await mkdir(out,{recursive:true});

async function withDaemon(use){
  const scratch=await mkdtemp(join(tmpdir(),'op-r21-'));
  const file=join(scratch,'text-sizing.op');
  let worker;
  try{
    await copyFile(fixture,file);
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(scratch,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,fail)=>{
      createInterface({input:worker.stdout}).once('line',line=>{try{ready(JSON.parse(line));}catch(e){fail(e);}});
      worker.once('error',fail);worker.once('exit',n=>fail(Error('daemon exit '+n)));
    });
    assert.ok(port);await use('http://127.0.0.1:'+port,file);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);
    }
    await rm(scratch,{recursive:true,force:true});
  }
}

function outline(image,rail,pane){
  // Measure the painted selection rectangle, inside the artwork gap rather
  // than its layer selection or blue mode button in the Inspector.
  const lo=Math.ceil((rail[2]+6)*2), hi=Math.floor((pane[0]-7)*2), rows=[];
  for(let y=161;y<image.height-120;y++){
    let first=hi,last=lo,count=0;
    for(let x=lo;x<hi;x++){
      if(!image.pixel(x,y).every((v,k)=>Math.abs(v-[59,130,246][k])<26))continue;
      first=Math.min(x,first);last=x;count++;
    }
    if(count>15)rows.push({first,last,y,count});
  }
  const best=rows.sort((a,b)=>b.count-a.count)[0];
  if(!best)return null;
  const edges=rows.filter(e=>e.count>best.count*.87&&Math.abs(e.first-best.first)<6&&Math.abs(e.last-best.last)<6);
  return {x:best.first/2,y:Math.min(...edges.map(e=>e.y))/2,
    w:(best.last-best.first+1)/2,h:(Math.max(...edges.map(e=>e.y))-Math.min(...edges.map(e=>e.y)))/2,
    dpr2Samples:best.count};
}

const sizes=[[1298,1029],[820,700]].filter(([w])=>!process.env.OPENPENCIL_REPLAY_WIDTH||+process.env.OPENPENCIL_REPLAY_WIDTH===w);
assert.ok(sizes.length);
for(const [width,height] of sizes)await withDaemon((url,file)=>withChrome(async ({cdp,js,click,key,size,shot,stable,events})=>{
  const trace=[];
  const emit=async (stage,details)=>{
    trace.push({stage,...details});
    await writeFile(join(out,width+'-receipts.ndjson'),trace.map(v=>JSON.stringify(v)).join('\n')+'\n');
  };
  const get=async path=>{const r=await fetch(url+path,{cache:'no-store'});assert.equal(r.status,200);return r.json();};
  const document=async()=> (await get('/api/mcp/document')).document;
  const value=async()=>sizing(textFor(await document()));
  const docWhen=(pred,msg)=>until(async()=>{
    const s=await value();return pred(s)&&s;
  },msg,7500);
  const controls=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),bounds:e.dataset.opBounds.split(',').map(Number)
  }))`);
  const by=async id=>(await controls()).find(e=>e.id===String(id));
  const row=async label=>(await controls()).find(e=>e.label===label&&e.role==='treeitem');
  const select=async label=>{
    await click(point(await until(()=>row(label),label+' row')));
    await until(async()=> (await row(label))?.selected==='true',label+' selection');
  };
  const focus=()=>js(`(()=>{const e=document.activeElement,r=e.getBoundingClientRect();return {
    id:e.id||e.tagName,a11y:e.dataset.opA11yId||null,bounds:[r.x,r.y,r.width,r.height]};})()`);
  const ime=()=>until(async()=>{const f=await focus();return f.id==='op-ime-input'&&f;},'live browser IME');
  const undo=async()=>{await key('z','KeyZ',2);await stable();};
  const canUndo=async()=>{
    await key('p','KeyP',4);
    await until(async()=>{const f=await focus();return f.id==='op-ime-input'&&f.a11y==='43201';},'command palette owns the IME');
    await cdp('Input.insertText',{text:'Undo'});
    const entry=await until(async()=> (await controls()).find(e=>e.label==='Undo'&&e.role==='option'),'Undo availability');
    await key('Escape');await until(async()=>!await by(43200),'command palette closed');
    return entry.disabled!=='true';
  };
  const replace=async text=>{
    await key('a','KeyA',2);
    if(text)await cdp('Input.insertText',{text});
    else for(const type of ['rawKeyDown','keyUp'])await cdp('Input.dispatchKeyEvent',{
      type,key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8});
  };
  const set=async (at,text,exit='Enter')=>{await click(at);await ime();await replace(text);await key(exit);await stable();};
  const noInput=async at=>{
    await click(at);await stable();assert.notEqual((await focus()).id,'op-ime-input','read-only size has no input hit');
  };

  await size(width,height);
  await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
  await until(async()=>{try{return await row('Text');}catch{return false;}},'real file-bound editor',18000);
  const env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,canvas:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
  assert.deepEqual(env,{width,height,dpr:2,dark:true,canvas:[width*2,height*2]});
  await js(`(()=>{window.r21Inputs=[];for(const type of ['pointerdown','keydown','beforeinput','focusin','focusout'])document.addEventListener(type,e=>{
    if(e.isTrusted)window.r21Inputs.push({type,key:e.key??null,data:e.data??null,target:e.target.id||e.target.tagName,
      x:e.clientX??null,y:e.clientY??null,t:+performance.now().toFixed(2)});
  },true);})()`);
  await emit('environment',env);
  await select('Text');
  await key('1','Digit1',8);
  await stable();
  const pane=await until(()=>by(2000),'Inspector');
  assert.equal(pane.label,'Text');
  const [left,top]=pane.bounds, rail=(await by(3000)).bounds;
  const wAt=[left+67,top+326], hAt=[left+160,top+326];
  const modeAt=i=>[left+16+(i+.5)*191/3,top+394];
  const scroll=width<1000?80:0;
  const wheel=deltaY=>cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:left+116,y:top+318,deltaX:0,deltaY});
  const fontAt=[left+157,top+653-scroll], lineAt=[left+68,top+699-scroll];
  const snapshot=async (stage,details={})=>{
    await stable();
    const fileName=width+'-'+stage+'.png', png=await shot(), img=screenPng(png);
    await writeFile(join(out,fileName),Buffer.from(png,'base64'));
    // At narrow fit the 14% outline is smaller than its blue size label;
    // verify the editable fields and file there, not an ambiguous sample.
    const measure=width===1298?outline(img,rail,pane.bounds):null;
    await emit(stage,{fileName,document:await value(),focus:await focus(),zoom:(await by(43510))?.label,
      inspector:pane.bounds,paintedOutline:measure,...details});
    return measure;
  };
  const old=await value();
  const initialOutline=await snapshot('auto');
  await noInput(wAt);await noInput(hAt);
  await click(modeAt(0));await stable();
  const redundantUndo=await canUndo();
  if(mode==='verify')assert.equal(redundantUndo,false,'clicking already active Auto width must not add Undo');
  else if(redundantUndo){await undo();await docWhen(s=>same(s,old),'same-mode Undo');}
  await emit('same-auto-mode',{redundantUndo});
  await click(modeAt(1));await docWhen(s=>s.growth==='fixed-width','Auto height');
  await snapshot('auto-height');
  await noInput(hAt);await set(wAt,'72');await docWhen(s=>s.w===72,'manual Width');
  const wrap=await snapshot('wrap');
  const beforeFixed=await value();
  await click(modeAt(2));await docWhen(s=>s.growth==='fixed-width-height','Fixed size');
  const fixed=await value();
  if(mode==='verify'&&width===1298){
    assert.ok(wrap&&initialOutline&&wrap.h>initialOutline.h,'real wrapped glyph box grows vertically');
    assert.ok(Math.abs(fixed.h-wrap.h)<=3,'Fixed size freezes the live auto height rather than a stale authored height');
  }
  await snapshot('fixed');
  await set(hAt,'64');await docWhen(s=>s.h===64,'manual Height');
  await snapshot('fixed-64');
  const sixtyFour=await value();
  await click(modeAt(0));
  await docWhen(s=>s.growth==='auto'&&(mode==='observe'||(s.w===null&&s.h===null)),'Auto width releases both numeric axes');
  await snapshot('auto-restored');
  await undo();await docWhen(s=>same(s,sixtyFour),'Auto width restores fixed axes in one Undo');
  await undo();await docWhen(s=>same(s,fixed),'height restores in one Undo');
  await undo();await docWhen(s=>same(s,beforeFixed),'mode and dimensions restore in one Undo');
  await undo();await docWhen(s=>s.growth==='fixed-width'&&s.w!==72,'width restores in one Undo');
  await undo();await docWhen(s=>same(s,old),'Auto height transition restores both axes in one Undo');
  assert.equal(await canUndo(),false,'no stale sizing transaction remains');
  await emit('sizing-undo-chain',{restored:await value(),canUndo:false});

  if(scroll){await wheel(160);await stable();}
  if(mode==='observe'){
    await set(lineAt,'');
    await snapshot('line-empty');
    await set(lineAt,'150%');
    await docWhen(s=>s.line!==null,'legacy percent input');
    await snapshot('line-attempt-percent');
    await set(lineAt,'');
    await snapshot('line-empty-after-number');
    await emit('trusted-events',{inputs:await js('window.r21Inputs')});
    console.log(width,'stock captures');
    return;
  }

  await set(lineAt,'150%');await docWhen(s=>s.line===1.5,'percentage authored as ratio');
  await snapshot('line-percent');
  await click(lineAt);await ime();await key('ArrowUp');
  assert.equal((await value()).line,1.5,'ArrowUp only changes the draft');
  await snapshot('line-arrow-draft');
  await key('Escape');await stable();
  const draftEscape=await value();
  assert.equal(draftEscape.line,1.5,'Esc discards the percent step');
  await click(lineAt);await ime();await key('ArrowUp');await key('Enter');
  const arrowEntered=await docWhen(s=>s.line===1.51,'Enter commits the 151% draft');
  await undo();
  const arrowUndone=await docWhen(s=>s.line===1.5,'one Undo for the arrow draft');
  await undo();await docWhen(s=>s.line===null,'one Undo restores omitted lineHeight');
  await click(lineAt);await ime();await key('ArrowUp');await key('Enter');await stable();
  const autoArrow=await value();
  assert.equal(autoArrow.line,null,'ArrowUp keeps Auto absent');
  assert.equal(await canUndo(),false);
  await emit('line-arrows',{draftEscape,enter:arrowEntered,undo:arrowUndone,auto:autoArrow});
  await set(lineAt,'32px');await docWhen(s=>s.line===2,'32px at font-size 16 authors 200%');
  await set(lineAt,'28');await docWhen(s=>s.line===1.75,'bare 28 at font-size 16 authors 175%');
  await set(lineAt,'Auto');await docWhen(s=>s.line===null,'typed Auto resets lineHeight');
  await undo();await docWhen(s=>s.line===1.75,'one Undo restores explicit ratio');
  await set(lineAt,'');await docWhen(s=>s.line===null,'empty draft resets lineHeight');
  await snapshot('line-reset');
  await set(lineAt,'150%');await docWhen(s=>s.line===1.5,'explicit ratio for Tab route');
  await set(fontAt,'24','Tab');await docWhen(s=>s.font===24&&s.line===1.5,'font-size changes while ratio is retained');
  const anchor=await until(async()=>{const f=await focus();return f.id==='op-ime-input'&&f.bounds[0]<left+100&&f.bounds[1]>fontAt[1]+46&&f;},'Tab IME at the current Line height row');
  await snapshot('font-tab',{anchor,panelScrolledCss:scroll});
  await replace('175%');await key('Escape');
  const escaped=await until(async()=>{const f=await focus();return f.id!=='op-ime-input'&&f;},'Escape releases the field');
  assert.equal((await value()).line,1.5);
  await set(fontAt,'');
  const fontCleared=await value();
  assert.equal(fontCleared.font,24,'empty Font Size is not an Auto reset');
  await undo();await docWhen(s=>s.font===16&&s.line===1.5,'one font Undo retains explicit lineHeight');
  await emit('tab-escape',{anchor,escaped,fontCleared,afterUndo:await value()});
  if(scroll){await wheel(-180);await stable();}
  await click(modeAt(1));await docWhen(s=>s.growth==='fixed-width','restore Auto height for fixed test');
  await set(wAt,'72');await docWhen(s=>s.w===72,'width for saved copy');
  await click(modeAt(2));await docWhen(s=>s.growth==='fixed-width-height','fix both axes for saved copy');
  await set(hAt,'64');await docWhen(s=>s.h===64,'height for saved copy');
  const menu=async label=>{
    await click(point(await by(43540)));await until(()=>by(43541),'File menu');
    await click(point(await until(async()=> (await controls()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),String(label))));
  };
  const saveFile=async expected=>{
    const since=events.length;
    await menu(/^Save$/);
    const saved=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'&&new URL(e.params.response.url).pathname==='/api/file/save'),'bound Save');
    assert.equal(saved.params.response.status,200);
    return await until(async()=>{
      const doc=JSON.parse(await readFile(file,'utf8'));return expected(textFor(doc))&&doc;
    },'persisted scratch');
  };
  const isFixed=n=>n.textGrowth==='fixed-width-height'&&n.width===72&&n.height===64&&n.fontSize===16;
  const explicit=await saveFile(n=>isFixed(n)&&n.lineHeight===1.5);
  await copyFile(file,join(out,width+'-explicit-line-height.op'));
  if(scroll){await wheel(160);await stable();}
  await set(lineAt,'Auto');await docWhen(s=>s.line===null,'clear after bound Save');
  const reset=await saveFile(n=>isFixed(n)&&!Object.hasOwn(n,'lineHeight'));
  const original=JSON.parse(await readFile(fixture,'utf8'));
  assert.deepEqual(reset.pages[1],original.pages[1]);
  assert.deepEqual(reset.pages[0].children[0].children[1],original.pages[0].children[0].children[1]);
  await copyFile(file,join(out,width+'-auto-line-height.op'));
  await emit('saved',{explicit:textFor(explicit),reset:textFor(reset),http:[200,200]});

  await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  const beforeOpen=events.length;
  await menu(/^Open file/i);
  const chooser=await until(()=>events.slice(beforeOpen).find(e=>e.method==='Page.fileChooserOpened'),'real Open chooser');
  await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
  await until(async()=>!await by(2000),'old selection is released');
  assert.equal(await canUndo(),false,'reopened local copy starts with clean history');
  await select('Text');
  if(scroll){await wheel(160);await stable();}
  await snapshot('reopened',{source:'actual file chooser; detach from daemon'});
  const downloads=join(dirname(file),'downloads');await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  await menu(/^Save$/);
  const copy=await until(async()=>{
    const name=(await readdir(downloads)).find(n=>n.endsWith('.op'));
    if(!name)return false;
    const path=join(downloads,name);
    return {path,doc:JSON.parse(await readFile(path,'utf8'))};
  },'detached Save download');
  assert.deepEqual(copy.doc.pages,reset.pages,'reopened editor keeps Auto and both unchanged sibling/page');
  await copyFile(copy.path,join(out,width+'-reopened.op'));
  await emit('reopened-download',{text:textFor(copy.doc),unchangedPage:copy.doc.pages[1].id,cleanUndo:true});
  await emit('trusted-events',{inputs:await js('window.r21Inputs')});
  console.log(width,'real sizes, Auto/%/px, Tab/Esc, Undo, Save and reopen PASS');
}));
