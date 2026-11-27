#!/usr/bin/env node
// R25. Probe a disposable copy of the product bridge, not the repository or Pen.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {cp,mkdir,mkdtemp,readFile,readdir,realpath,rm,symlink,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from './replay-layer-tree-browser.mjs';

const [,,dest,pkg,mode='observe']=process.argv;
assert.ok(dest&&pkg&&['observe','verify'].includes(mode),'Usage: replay-text-metrics.mjs OUTPUT BUNDLE [observe|verify]');
const out=resolve(dest), bundle=await realpath(pkg);
const repo=fileURLToPath(new URL('..',import.meta.url));
const fixture=join(repo,'docs/testing/fixtures/editor-text-sizing.op');
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const fontHash=sha(await readFile(join(repo,'crates/op-host-native/assets/Roboto-Regular.ttf')));
await mkdir(out,{recursive:true});

// Instrument ONLY a private copy of the built bridge. Each substitution
// logs existing computed values and is checked to hit exactly one seam.
function inject(source,before,after){
  assert.equal(source.split(before).length,2,'unique bridge observation point: '+before);
  return source.replace(before,()=>after);
}

async function observedBundle(directory){
  await mkdir(directory);
  for(const name of ['op_host_web.js','op_host_web_bg.wasm','assets'])await symlink(join(bundle,name),join(directory,name));
  await cp(join(bundle,'snippets'),join(directory,'snippets'),{recursive:true});
  const main=await readFile(join(bundle,'op_host_web.js'),'utf8');
  const relative=main.match(/from ['"](\.\/snippets\/[^'"\n]+\/op_ck_bridge\.js)['"]/);
  assert.ok(relative,'locate generated snippet');
  const path=join(directory,relative[1]);
  let source=await readFile(path,'utf8');
  const originalBridgeSha=sha(source);
  source=inject(source,'  const systemTypefaces = [];',`  const r25 = globalThis.__opR25 = {calls:[],fonts:[],paragraphCalls:0};
  const isSample = (text, size) => size === 16 && text.length > 0 && 'Studio notes'.includes(text);
  const logSample = (kind, text, size, data) => {
    if (isSample(text,size) && r25.calls.length < 1200) r25.calls.push({kind,text,size,...data});
  };
  const systemTypefaces = [];`);
  source=inject(source,'    return browserTextCtx.measureText(t).width;',`    const metrics = browserTextCtx.measureText(t);
    logSample('css-measure',t,sz,{font:browserTextCtx.font,weight,width:metrics.width,
      fontAscent:metrics.fontBoundingBoxAscent,fontDescent:metrics.fontBoundingBoxDescent,
      inkAscent:metrics.actualBoundingBoxAscent,inkDescent:metrics.actualBoundingBoxDescent});
    return metrics.width;`);
  source=inject(source,'    if (!entry) return 0;\n    // Emoji rasters',`    if (!entry) return 0;
    logSample('css-raster',t,sz,{font:browserTextFont(sz,weight,italic,family),weight,x,y,advance:entry.width,bitmapBaseline:entry.baseline});
    // Emoji rasters`);
  source=inject(source,'    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {',`    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {
      logSample('paint-line',t,sz,{family,weight,italic,x,y});`);
  source=inject(source,'          canvas.drawText(seg.text, cx, y, p, f);',`          logSample('registered-raster',seg.text,sz,{registry:familyEntry.key,family:familyEntry.family,weight,x:cx,y,
            metrics:f.getMetrics(),glyphIds:Array.from(f.getGlyphIDs(seg.text)),advances:Array.from(f.getGlyphWidths(f.getGlyphIDs(seg.text)))});
          canvas.drawText(seg.text, cx, y, p, f);`);
  source=inject(source,'    measureParagraph(texts, families, sizes, weights, italics, spacing, maxWidth, lineHeight) {',`    measureParagraph(texts, families, sizes, weights, italics, spacing, maxWidth, lineHeight) {
      if (texts && Array.from(texts).some(t=>t==='Studio notes')) r25.paragraphCalls++;`);
  source=inject(source,"      bundledTypefaces.set(key, { tf, family: String(family || '') });",`      bundledTypefaces.set(key, { tf, family: String(family || '') });
      const fontReceipt = {family,bytes:bytes.length,sha256:null};
      r25.fonts.push(fontReceipt);
      if (key==='roboto') crypto.subtle.digest('SHA-256',Uint8Array.from(bytes)).then(hash=>{
        fontReceipt.sha256=Array.from(new Uint8Array(hash)).map(n=>n.toString(16).padStart(2,'0')).join('');
      });`);
  await writeFile(path,source);
  return {originalBridgeSha,wasmSha:sha(await readFile(join(bundle,'op_host_web_bg.wasm')))};
}

async function withDaemon(caseId,author,serve,use){
  const work=await mkdtemp(join(tmpdir(),'op-r25-web-'));
  const file=join(work,'text-metrics.op');
  let worker;
  try{
    const document=JSON.parse(await readFile(fixture,'utf8'));
    Object.assign(document.pages[0].children[0].children[0],author);
    await writeFile(file,JSON.stringify(document));
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(work,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:serve,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,fail)=>{
      createInterface({input:worker.stdout}).once('line',line=>{try{ready(JSON.parse(line));}catch(e){fail(e);}});
      worker.once('error',fail);worker.once('exit',status=>fail(Error('daemon exit '+status)));
    });
    assert.ok(port,caseId);await use('http://127.0.0.1:'+port,file);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){worker.kill();await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);}
    await rm(work,{recursive:true,force:true});
  }
}

async function platformCssProbe(cdp,js,font){
  if(!font)return null;
  // Canvas2D does not expose the used face name. Ask Chrome for the
  // platform faces of a separate DOM span with the identical shorthand.
  await cdp('DOM.enable');await cdp('CSS.enable');
  await js(`(()=>{const e=document.createElement('span');e.id='r25-font-probe';e.textContent='Studio notes';
      e.style.cssText='position:fixed;left:-9000px;top:1px;white-space:pre';
      e.style.font=${JSON.stringify(font)};document.body.append(e);return e.offsetWidth;})()`);
  const {root}=await cdp('DOM.getDocument');
  const {nodeId}=await cdp('DOM.querySelector',{nodeId:root.nodeId,selector:'#r25-font-probe'});
  const {fonts}=await cdp('CSS.getPlatformFontsForNode',{nodeId});
  await js("document.getElementById('r25-font-probe').remove()");
  return fonts;
}

const scratch=await mkdtemp(join(tmpdir(),'op-r25-probe-bundle-'));
const traced=join(scratch,'pkg');
const receipts=[];
try{
 const digest=await observedBundle(traced);
 for(const [id,author,width] of [
   ['default',{},72],
   ['same-roboto-auto',{fontFamily:'Roboto',fontWeight:'400'},72],
   ['same-roboto-explicit-150',{fontFamily:'Roboto',fontWeight:'400',lineHeight:1.5},72],
   ['same-roboto-fit-92',{fontFamily:'Roboto',fontWeight:'400'},92],
 ])await withDaemon(id,author,traced,(url,file)=>withChrome(async ({cdp,js,click,key,size,shot,stable,move,events})=>{
  await size(1298,1029);
  await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
  const surface=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),
      role:e.getAttribute('role'),selected:e.getAttribute('aria-selected'),bounds:e.dataset.opBounds.split(',').map(Number)}))`);
  const by=async id=>(await surface()).find(e=>e.id===String(id));
  const midpoint=({bounds:[l,t,r,b]})=>[(l+r)/2,(t+b)/2];
  const textFor=doc=>doc.pages[0].children[0].children[0];
  const textNode=async()=>{
    const res=await fetch(url+'/api/mcp/document',{cache:'no-store'});assert.equal(res.status,200);
    return textFor((await res.json()).document);
  };
  const when=(pred,n)=>until(async()=>{const node=await textNode();return pred(node)&&node;},n,8000);
  const row=await until(async()=>{try{return (await surface()).find(e=>e.role==='treeitem'&&e.label==='Text');}catch{return false;}},'loaded scratch',20000);
  const fonts=await until(async()=>js(`(()=>{const f=window.__opR25?.fonts;return f?.length===16&&f.some(e=>e.family==='Roboto'&&e.sha256)&&f;})()`),'all actual bundled font calls',20000);
  assert.equal(fonts.find(f=>f.family==='Roboto').sha256,fontHash);
  const [l,t,r,b]=row.bounds;
  await click([(l+r)/2,(t+b)/2]);
  await key('1','Digit1',8);await stable();
  const panel=await until(()=>by(2000),'Text Inspector');
  assert.equal(panel.label,'Text');
  const [x,y]=panel.bounds;
  await click([x+111.5,y+394]);await when(n=>n.textGrowth==='fixed-width'&&!Object.hasOwn(n,'height'),'Auto height releases numeric H');
  await click([x+67,y+326]);
  await until(()=>js("document.activeElement.id==='op-ime-input'"),'live width input');
  await key('a','KeyA',2);await cdp('Input.insertText',{text:String(width)});await key('Enter');
  const before=await when(n=>n.width===width,'real W edit');
  await stable();
  // Sample the deductions from an actual repaint, not the bridge's
  // independent paragraph method or an estimated raster crop.
  await js('window.__opR25.calls.length=0');
  await move([x+90,y+288]);
  await stable();
  const trace=await until(async()=>{
     const snapshot=await js('window.__opR25');
     return snapshot.calls.some(e=>e.kind==='paint-line'&&e.text===(width===72?'notes':'Studio notes'))&&snapshot;
  },'actual painted wrapping');
  const unique=kind=>[...new Map(trace.calls.filter(e=>e.kind===kind).map(e=>[JSON.stringify(e),e])).values()];
  const paint=unique('paint-line');
  assert.deepEqual([...new Set(paint.map(e=>e.text.trimEnd()))],width===72?['Studio','notes']:['Studio notes']);
  const screenshot=await shot();
  await writeFile(join(out,id+'-canvas.png'),Buffer.from(screenshot,'base64'));
  const css=unique('css-raster');
  const cssProbe=await platformCssProbe(cdp,js,css[0]?.font);
  await click([x+175,y+394]);
  const frozen=await when(n=>n.textGrowth==='fixed-width-height','actual Fixed size');
  assert.ok(frozen.height>0);
  if(mode==='verify'){
    const pitch=16*(author.lineHeight??1.2);
    assert.equal(frozen.height,Math.round(paint.length*pitch));
    for(let i=1;i<paint.length;i++)assert.ok(Math.abs(paint[i].y-paint[i-1].y-pitch)<0.01);
  }
  const menu=async label=>{
    await click(midpoint(await by(43540)));
    await until(()=>by(43541),'File menu');
    await click(midpoint(await until(async()=>(await surface()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),String(label))));
  };
  const saveActual=async(expected,name)=>{
    const since=events.length;
    await menu(/^Save$/);
    const response=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'&&new URL(e.params.response.url).pathname==='/api/file/save'),'actual bound Save');
    assert.equal(response.params.response.status,200);
    const bytes=await readFile(file,'utf8');
    const saved=JSON.parse(bytes);
    assert.deepEqual(textFor(saved),expected);
    await writeFile(join(out,name),bytes);
    return saved;
  };
  const fileCheck=mode==='verify'&&width===92;
  let persistence=null;
  if(fileCheck)await saveActual(frozen,id+'-fixed.op');
  await key('z','KeyZ',2);
  const undone=await when(n=>n.textGrowth==='fixed-width'&&!Object.hasOwn(n,'height'),'one Undo restores Auto height');
  assert.deepEqual(undone,before);
  if(fileCheck){
    const saved=await saveActual(undone,id+'-auto.op');
    const original=JSON.parse(await readFile(fixture,'utf8'));
    assert.deepEqual(saved.pages[1],original.pages[1]);
    assert.deepEqual(saved.pages[0].children[0].children[1],original.pages[0].children[0].children[1]);
    await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const since=events.length;
    await menu(/^Open file/i);
    const chooser=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'actual Open file');
    await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
    await until(async()=>!await by(2000),'old selection is released on reopen');
    const downloads=join(dirname(file),'reopened');await mkdir(downloads);
    await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await menu(/^Save$/);
    const bytes=await until(async()=>{
      const name=(await readdir(downloads)).find(n=>n.endsWith('.op'));
      return name&&readFile(join(downloads,name),'utf8');
    },'detached Save of real reopened document');
    const reopened=JSON.parse(bytes);
    assert.deepEqual(reopened.pages,saved.pages);
    await writeFile(join(out,id+'-reopened.op'),bytes);
    persistence={http:[200,200],fixedHeight:frozen.height,autoHasHeight:Object.hasOwn(textFor(reopened),'height'),
      unchangedPage:reopened.pages[1].id};
  }
  const env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio})');
  assert.deepEqual(env,{width:1298,height:1029,dpr:2});
  receipts.push({case:id,env,digest,fonts,sourceFaceSha256:fontHash,requested:author,canvasParagraphCalls:trace.paragraphCalls,
    recordedWidth:before.width,sceneHeightFrozenByHost:frozen.height,undoRestored:undone,persistence,
    inspector:panel.bounds,paintLines:paint,registeredRasters:unique('registered-raster'),cssRasters:css,
    cssPlatformProbe:cssProbe,cssWidths:unique('css-measure').filter(e=>['Studio','Studio notes','notes','M'].includes(e.text.trimEnd()))});
  const height=frozen.height;
  const labels=paint.map(e=>e.text+'@'+e.y.toFixed(3));
  console.log(id, height,labels.join(' '), 'previewParagraphCalls='+trace.paragraphCalls);
  await writeFile(join(out,'receipts.ndjson'),receipts.map(v=>JSON.stringify(v)).join('\n')+'\n');
 }));
}finally{await rm(scratch,{recursive:true,force:true});}
