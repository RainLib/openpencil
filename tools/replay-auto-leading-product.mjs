#!/usr/bin/env node
// Actual CanvasKit editor input and the paint positions of a fixed fixture.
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
import {leadingBatches,leadingDocument} from './replay-auto-leading-common.mjs';

const [,,outArg,bundleArg]=process.argv;
assert.ok(outArg,'Usage: node tools/replay-auto-leading-product.mjs OUTPUT [BUNDLE]');
const out=resolve(outArg),repo=fileURLToPath(new URL('..',import.meta.url));
const fixtures=join(out,'fixtures');
const publicInter=process.env.OPENPENCIL_R29_PUBLIC_INTER;
const namedInter=publicInter||process.env.OPENPENCIL_R29_NAMED_INTER==='1';
const verify=process.env.OPENPENCIL_R29_VERIFY==='1';
const batches=leadingBatches(namedInter?'Inter':undefined);
await mkdir(fixtures,{recursive:true});
await writeFile(join(fixtures,'matrix.json'),JSON.stringify(batches,null,2)+'\n');
for(const batch of batches)await writeFile(join(fixtures,batch.id+'.op'),JSON.stringify(leadingDocument(batch),null,2)+'\n');
if(!bundleArg)process.exit(0);
const bundle=await realpath(bundleArg);
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const fontSha=sha(await readFile(join(repo,'crates/op-host-native/assets/Roboto-Regular.ttf')));
const publicInterSha=publicInter&&sha(await readFile(publicInter));
const trace=[];

async function observedBundle(temp){
  await mkdir(temp);
  for(const name of ['op_host_web.js','op_host_web_bg.wasm'])await symlink(join(bundle,name),join(temp,name));
  if(publicInter){
    // Test only: normal product registration receives the exact TTF from
    // the anonymous Pen CDN response instead of this sandbox's Inter asset.
    await mkdir(join(temp,'assets/fonts'),{recursive:true});
    for(const name of await readdir(join(bundle,'assets'))){
      if(name!=='fonts')await symlink(join(bundle,'assets',name),join(temp,'assets',name));
    }
    for(const name of await readdir(join(bundle,'assets/fonts'))){
      await symlink(name==='Inter-VF.ttf'?resolve(publicInter):join(bundle,'assets/fonts',name),
        join(temp,'assets/fonts',name));
    }
  }else await symlink(join(bundle,'assets'),join(temp,'assets'));
  await cp(join(bundle,'snippets'),join(temp,'snippets'),{recursive:true});
  const main=await readFile(join(bundle,'op_host_web.js'),'utf8');
  const relative=main.match(/from ['"](\.\/snippets\/[^'"\n]+\/op_ck_bridge\.js)['"]/);
  assert.ok(relative,'locate generated CanvasKit snippet');
  const path=join(temp,relative[1]);
  const source=await readFile(path,'utf8');
  const seam='    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {';
  assert.equal(source.split(seam).length,2);
  const install='      bundledTypefaces.set(key, { tf, family: String(family || \'\') });';
  const raster='          canvas.drawText(seg.text, cx, y, p, f);';
  assert.equal(source.split(install).length,2);
  assert.equal(source.split(raster).length,2);
  const instrumented=source.replace(seam,()=>seam+`
      const receipt = globalThis.__r29Lines ||= [];
      if (receipt.length < 6000 && /^(Studio|notes)/.test(t))
        receipt.push({text:t,family,x,y,size:sz,weight,italic});
  `).replace(install,()=>install+`
      if (key==='roboto'||key==='inter') crypto.subtle.digest('SHA-256', Uint8Array.from(bytes)).then(hash => {
        (globalThis.__r29Fonts||={})[key] = Array.from(new Uint8Array(hash)).map(n=>n.toString(16).padStart(2,'0')).join('');
      });
  `).replace(raster,()=>`
          const rasterReceipt = globalThis.__r29Rasters ||= [];
          if (rasterReceipt.length<6000 && /^(Studio|notes)/.test(seg.text))
            rasterReceipt.push({text:seg.text,x:cx,y,size:sz,key:familyEntry.key,metrics:f.getMetrics(),
              advance:Array.from(f.getGlyphWidths(f.getGlyphIDs(seg.text))).reduce((a,b)=>a+b,0)});
  `+raster);
  await writeFile(path,instrumented);
  return {wasmSha:sha(await readFile(join(bundle,'op_host_web_bg.wasm'))),bridgeSha:sha(source)};
}

async function withDaemon(batch,serve,use){
  const temp=await mkdtemp(join(tmpdir(),'op-r29-local-'));
  const file=join(temp,batch.id+'.op');
  let worker;
  try{
    await cp(join(fixtures,batch.id+'.op'),file);
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(temp,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:serve,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,fail)=>{
      createInterface({input:worker.stdout}).once('line',line=>{try{ready(JSON.parse(line));}catch(e){fail(e);}});
      worker.once('error',fail);worker.once('exit',status=>fail(Error('daemon exit '+status)));
    });
    assert.ok(port);await use('http://127.0.0.1:'+port,file);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);
    }
    await rm(temp,{recursive:true,force:true});
  }
}

const scratch=await mkdtemp(join(tmpdir(),'op-r29-probe-bundle-'));
try{
  const serve=join(scratch,'pkg');
  const digest=await observedBundle(serve);
  const record=async receipt=>{
    trace.push(receipt);
    await writeFile(join(out,'canvas-leading.ndjson'),trace.map(r=>JSON.stringify(r)).join('\n')+'\n');
  };
  const scope=process.env.OPENPENCIL_R29_BATCH;
  const selected=batches.filter(batch=>!scope||batch.id===scope);
  assert.ok(selected.length,scope);
  for(const batch of selected)await withDaemon(batch,serve,(url,file)=>withChrome(async({cdp,js,click,key,size,shot,stable,move,events})=>{
    const viewport=process.env.OPENPENCIL_R29_NARROW==='1'?[820,700]:[1298,1029];
    await size(...viewport);
    await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
    const surface=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),
      role:e.getAttribute('role'),selected:e.getAttribute('aria-selected'),bounds:e.dataset.opBounds.split(',').map(Number)}))`);
    const by=async id=>(await surface()).find(e=>e.id===String(id));
    const row=async name=>(await surface()).find(e=>e.role==='treeitem'&&e.label===name);
    const at=({bounds:[l,t,r,b]})=>[(l+r)/2,(t+b)/2];
    const textFor=(doc,id)=>doc.pages[0].children[0].children.find(n=>n.id===id);
    const document=async()=>{
      const response=await fetch(url+'/api/mcp/document',{cache:'no-store'});
      assert.equal(response.status,200);
      return (await response.json()).document;
    };
    const when=(id,pred,label)=>until(async()=>{const n=textFor(await document(),id);return pred(n)&&n;},label,8000);
    const choose=async name=>{
      await click(at(await until(()=>row(name),name+' layer')));
      await until(async()=>(await row(name))?.selected==='true',name+' selection');
    };
    const menu=async label=>{
      await click(at(await by(43540)));
      await until(()=>by(43541),'File menu');
      await click(at(await until(async()=>(await surface()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),String(label))));
    };
    const saveBound=async()=>{
      const since=events.length;
      await menu(/^Save$/);
      const reply=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'&&new URL(e.params.response.url).pathname==='/api/file/save'),'bound Save');
      assert.equal(reply.params.response.status,200);
      return JSON.parse(await readFile(file,'utf8'));
    };
    await until(async()=>{try{return await row(batch.cases[0].id);}catch{return false;}},'real editor on scratch',24000);
    const fontRegistry=await until(()=>js('window.__r29Fonts?.roboto&&window.__r29Fonts?.inter&&window.__r29Fonts'),
      'actual font registration hashes',20000);
    assert.equal(fontRegistry.roboto,fontSha);
    if(publicInterSha)assert.equal(fontRegistry.inter,publicInterSha);
    await key('1','Digit1',8);await stable();
    const env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches})');
    assert.deepEqual(env,{width:viewport[0],height:viewport[1],dpr:2,dark:true});
    await record({stage:'environment',batch:batch.id,env,digest,fontRegistry,publicInterSha});
    for(const spec of batch.cases){
      await choose(spec.id);
      const pane=await until(()=>by(2000),'real Text Inspector');
      const [x,y]=pane.bounds;
      await js('window.__r29Lines.length=0; if(window.__r29Rasters)window.__r29Rasters.length=0');
      await move([x+89,y+290]);await stable();
      const lines=await until(async()=>{
        const samples=await js('window.__r29Lines');
        const matching=samples.filter(p=>p.size===spec.size&&p.x===spec.x&&p.y>spec.y&&p.y<spec.y+119);
        const real=[...new Map(matching.map(p=>[JSON.stringify(p),p])).values()];
        return real.length>=spec.count&&real;
      },spec.id+' real paint split',5000);
      assert.equal(lines.length,spec.count);
      assert.equal(lines.map(l=>l.text.trim()).join(' '),spec.content.replace(/\s+/g,' '));
      const rasterSamples=await js('window.__r29Rasters||[]');
      const rasters=[...new Map(rasterSamples.filter(p=>p.size===spec.size&&p.x===spec.x&&p.y>spec.y&&p.y<spec.y+119)
        .map(p=>[JSON.stringify(p),p])).values()];
      if(spec.family)assert.deepEqual(rasters.map(r=>r.key),Array(spec.count).fill('bundled:'+spec.family.toLowerCase()));
      const capture=spec.keep&&(spec.count===3||spec.id.includes('r25'));
      if(capture)await writeFile(join(out,spec.id+'-canvas.png'),Buffer.from(await shot(),'base64'));
      const auto=textFor(await document(),spec.id);
      assert.equal(auto.content,spec.content);
      assert.ok(!Object.hasOwn(auto,'height')&&auto.textGrowth==='fixed-width');
      await click([x+175,y+394]);
      const fixed=await when(spec.id,n=>n.textGrowth==='fixed-width-height',spec.id+' freeze displayed H');
      assert.ok(fixed.height>0);
      if(verify){
        if(spec.family==='Inter'&&!spec.explicit){
          const m=rasters[0].metrics;
          const pitch=Math.round(m.descent-m.ascent+m.leading);
          const baseline=Math.round(-m.ascent);
          assert.equal(fixed.height,spec.count*pitch,spec.id+' actual per-face Auto height');
          assert.deepEqual(lines.map(p=>p.y-spec.y),
            lines.map((_,i)=>baseline+i*pitch),spec.id+' resolved paint baseline/pitch');
        } else if(spec.explicit) {
          assert.equal(fixed.height,spec.count*spec.size*1.5,spec.id+' explicit line height');
        } else if(spec.id==='16-r25-92-roboto'){
          assert.equal(fixed.height,19,'R25 still fits the actual single Roboto line');
        }
      }
      await key('z','KeyZ',2);
      const restored=await when(spec.id,n=>n.textGrowth==='fixed-width'&&!Object.hasOwn(n,'height'),spec.id+' one Undo');
      assert.deepEqual(restored,auto);
      await record({stage:'case',...spec,env,lines,rasters,layoutHeight:fixed.height,initial:auto,frozen:fixed,undo:restored,
        inspector:pane.bounds,screenshot:capture?spec.id+'-canvas.png':null});
      console.log(spec.id,'H='+fixed.height,'baseline='+lines.map(p=>p.y-spec.y).join(','));
    }
    if(batch.id==='r25-boundary'){
      const n=batch.cases.find(s=>s.id==='16-r25-72-auto');
      await choose(n.id);
      const [x,y]= (await by(2000)).bounds;
      if(viewport[0]<1000){
        await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:x+105,y:y+310,deltaX:0,deltaY:160});
        await stable();
      }
      const lineAt=[x+68,y+699-(viewport[0]<1000?80:0)];
      await click(lineAt);
      await until(()=>js("document.activeElement.id==='op-ime-input'"),'real leading input focused');
      await key('a','KeyA',2);await cdp('Input.insertText',{text:'150%'});await key('Enter');
      await when(n.id,t=>t.lineHeight===1.5,'new explicit leading');
      const explicit=await saveBound();
      assert.equal(textFor(explicit,n.id).lineHeight,1.5);
      await writeFile(join(out,'leading-explicit.op'),JSON.stringify(explicit,null,2)+'\n');
      await key('z','KeyZ',2);
      await when(n.id,t=>!Object.hasOwn(t,'lineHeight'),'one Undo restores Auto leading');
      const auto=await saveBound();
      assert.ok(!Object.hasOwn(textFor(auto,n.id),'lineHeight'));
      assert.deepEqual(auto.pages,leadingDocument(batch).pages);
      await writeFile(join(out,'leading-auto.op'),JSON.stringify(auto,null,2)+'\n');
      await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      const since=events.length;
      await menu(/^Open file/i);
      const chooser=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'real reopen chooser');
      await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
      await until(async()=>!await by(2000),'reopen clears selection');
      const downloads=join(dirname(file),'reopened');await mkdir(downloads);
      await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
      await menu(/^Save$/);
      const content=await until(async()=>{
        const name=(await readdir(downloads)).find(p=>p.endsWith('.op'));
        return name&&readFile(join(downloads,name),'utf8');
      },'detached Save of actual reopened document');
      const reopened=JSON.parse(content);
      assert.deepEqual(reopened.pages,auto.pages);
      await writeFile(join(out,'leading-reopened.op'),content);
      await record({stage:'persistence',env,saveHttp:[200,200],explicit:textFor(explicit,n.id),undoAndReopen:textFor(reopened,n.id),
        unchangedPage:reopened.pages[1].id});
    }
  }));
}finally{await rm(scratch,{recursive:true,force:true});}
