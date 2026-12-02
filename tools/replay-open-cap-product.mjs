#!/usr/bin/env node
// R56, actual CanvasKit input, local File downloads, Play and project reopen.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {captureCalibrated,directedCapEnd,strokePixels} from './replay-stroke-geometry-pixels.mjs';
import {actualFileDownloads,rasterizeDownloadedSvg} from './replay-file-image-download.mjs';
import {replayOpenCapInspector} from './replay-open-cap-inspector-product.mjs';
import {replayStrokeUpstream} from './replay-stroke-upstream-product.mjs';
import {replayOpenPathAlignment} from './replay-open-path-alignment-product.mjs';
import {replayOpenPathContext} from './replay-open-path-context-product.mjs';
import {observeOpenPathAppearance,replayOpenPathAppearance} from './replay-open-path-appearance-product.mjs';

const [,,target,bundleArg,mode='verify']=process.argv;
assert.ok(target&&bundleArg&&['observe','verify','inspector','inspector-reopen','upstream','alignment','alignment-reopen','context','context-reopen','appearance','appearance-reopen','appearance-layout'].includes(mode),
  'node tools/replay-open-cap-product.mjs OUTPUT BUNDLE [observe|verify|inspector|inspector-reopen|upstream|alignment|alignment-reopen|context|context-reopen|appearance|appearance-reopen|appearance-layout]');
const deck=process.env.OPENPENCIL_R56_PLAY==='deck';
const repo=fileURLToPath(new URL('..',import.meta.url));
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const baseline=process.env.OPENPENCIL_R56_BASELINE;
const authored=process.env.OPENPENCIL_R64_AUTHORED_DIR;
if(mode==='inspector-reopen')assert.ok(authored,'Set OPENPENCIL_R64_AUTHORED_DIR to the Inspector replay output');
const pathAuthored=process.env.OPENPENCIL_R71_AUTHORED_DIR;
if(mode==='alignment-reopen')assert.ok(pathAuthored,'Set OPENPENCIL_R71_AUTHORED_DIR to the alignment replay output');
const contextAuthored=process.env.OPENPENCIL_R74_AUTHORED_DIR;
if(mode==='context-reopen')assert.ok(contextAuthored,'Set OPENPENCIL_R74_AUTHORED_DIR to the context replay output');
const appearanceAuthored=process.env.OPENPENCIL_R75_AUTHORED_DIR;
if(mode==='appearance-reopen')assert.ok(appearanceAuthored,'Set OPENPENCIL_R75_AUTHORED_DIR to the appearance replay output');
const out=resolve(target),bundle=await realpath(bundleArg);
const isAppearance=mode.startsWith('appearance');
const customPath=mode.startsWith('alignment')||mode.startsWith('context')||isAppearance;
const sourceName=isAppearance?'editor-open-path-appearance.op':customPath?'editor-open-path-alignment.op':
  mode==='upstream'?'editor-open-stroke-upstream.op':'editor-open-cap-geometry.op';
const fixture=JSON.parse(await readFile(join(repo,'docs/testing/fixtures',sourceName),'utf8'));
const styles=['none','round','square'];
const widthFilter=Number(process.env.OPENPENCIL_REPLAY_WIDTH)||null;
const dprFilter=Number(process.env.OPENPENCIL_R56_DPR)||null;
const geometry={path:[[50,56],[192,56]],line:[[53,108],[158,176]]};
const controls={unset:[23,207,62,18],closed:[200,95,38,33],multi:[200,142,38,33],curve:[200,188,38,34]};
const expected={none:[0,0],round:[255,0],square:[255,255]};
const nodes=d=>d.pages[0].children[0].children;
const point=e=>[(e.b[0]+e.b[2])/2,(e.b[1]+e.b[3])/2];
const hash=v=>createHash('sha256').update(Buffer.from(v)).digest('hex');
const records=[];
await mkdir(out,{recursive:true});

function source(cap){
  const doc=structuredClone(fixture);
  if(mode==='upstream'||customPath)return doc;
  if(deck)doc.editorMeta.scenario='slides';
  for(const n of nodes(doc))if(n.id!=='r56-unset'&&n.stroke)n.stroke.cap=cap;
  return doc;
}

async function withApp(use){
  const work=await mkdtemp(join(tmpdir(),'r56-caps-'));
  const paths=Object.fromEntries(styles.map(s=>[s,join(work,s+'.op')]));
  let worker;
  try {
    await Promise.all(styles.map(s=>writeFile(paths[s],JSON.stringify(source(s)))));
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',paths.none,'--config-root',join(work,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((yes,no)=>{
      createInterface({input:worker.stdout}).once('line',line=>{try{yes(JSON.parse(line));}catch(e){no(e);}});
      worker.once('error',no);worker.once('exit',code=>no(Error('daemon exit '+code)));
    });
    assert.ok(port);await use({url:'http://127.0.0.1:'+port,work,paths});
  } finally {
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1300)]);
    }
    await rm(work,{recursive:true,force:true});
  }
}

function marker(img,dpr,zoom){
  let minX=img.width,minY=img.height,maxX=-1,maxY=-1;
  for(let y=60*dpr;y<img.height-46*dpr;y++)for(let x=0;x<img.width;x++){
    const [r,g,b]=img.pixel(x,y);
    if(r===231&&g===32&&b===173){minX=Math.min(minX,x);maxX=Math.max(maxX,x);minY=Math.min(minY,y);maxY=Math.max(maxY,y);}
  }
  assert.ok(maxX>0,'visible authored calibration marker');
  assert.ok(Math.abs(maxX-minX+1-6*zoom*dpr)<=2&&Math.abs(maxY-minY+1-6*zoom*dpr)<=2,'actual logical scale');
  return {origin:[minX/dpr-12*zoom,minY/dpr-12*zoom],marker:[minX,minY,maxX+1,maxY+1]};
}

function sample(img,dpr,origin,zoom=1){
  const at=([x,y])=>[origin[0]+x*zoom,origin[1]+y*zoom];
  const read=(box,points)=>{
    const {rows,...stats}=strokePixels(img,dpr,box,points);
    return {...stats,sha256:hash(rows.flat())};
  };
  const measured=Object.fromEntries(Object.entries(geometry).map(([name,[a,b]])=>[name,
    [[a,b],[b,a]].map(([p,q])=>{
      // The helper takes screen points and scales only the local probes.
      const region=directedCapEnd(at(p),at(q),zoom);
      return read(region.box,region.points);
    })]));
  const ignored=Object.fromEntries(Object.entries(controls).map(([name,[x,y,w,h]])=>[name,read([...at([x,y]),w*zoom,h*zoom],{})]));
  return {origin,zoom,measured,ignored,dimensions:[img.width,img.height]};
}

function probes(pixels,style){
  for(const ends of Object.values(pixels.measured))for(const {probes:p} of ends){
    assert.deepEqual([p.extension,p.corner,p.body,p.normal,p.white],[...expected[style],255,0,0]);
  }
}

const raw=p=>Object.fromEntries(Object.entries(p.measured).map(([k,v])=>[k,v.map(n=>n.sha256)]));
const negatives=p=>Object.fromEntries(Object.entries(p.ignored).map(([k,v])=>[k,v.sha256]));

for(const [width,height] of [[1298,1029],[820,700]])for(const dpr of [1,2]){
  if(widthFilter&&width!==widthFilter||dprFilter&&dpr!==dprFilter)continue;
  const tag=width+'-'+dpr+'x';
  await withApp(({url,work,paths})=>withChrome(async b=>{
    const {cdp,js,events,size,click,key,stable,shot,move}=b;
    const trace={mode,deck,width,height,dpr,stages:{}};
    const write=async(name,data)=>writeFile(join(out,tag+'-'+name+'.png'),Buffer.from(data,'base64'));
    const ui=()=>js("Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:e.dataset.opA11yId,n:e.getAttribute('aria-label'),r:e.getAttribute('role'),sel:e.getAttribute('aria-selected'),value:e.getAttribute('aria-description'),expanded:e.getAttribute('aria-expanded'),disabled:e.getAttribute('aria-disabled'),readonly:e.getAttribute('aria-readonly'),multiline:e.getAttribute('aria-multiline'),b:e.dataset.opBounds.split(',').map(Number)}))");
    const by=async id=>(await ui()).find(e=>e.id===String(id));
    const row=n=>until(async()=> (await ui()).find(e=>e.r==='treeitem'&&e.n===n),n,20000);
    const clear=async()=>{
      if((await ui()).some(e=>e.r==='treeitem'&&e.sel==='true'))await key('Escape');
      await until(async()=>!(await ui()).some(e=>e.r==='treeitem'&&e.sel==='true'),'page scope');
    };
    const fileChoice=async expr=>{
      await click(point(await until(()=>by(43540),'File')));
      await click(point(await until(async()=> (await ui()).find(e=>e.r==='menuitem'&&expr.test(e.n??'')),'File '+expr)));
    };
    const fit=async()=>{await key('1','Digit1',8);await until(async()=> (await by(43510))?.n==='100%','100% zoom');await stable();};
    const open=async path=>{
      const since=events.length;
      await fileChoice(/^Open file/i);
      const e=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'browser file chooser');
      await cdp('DOM.setFileInputFiles',{backendNodeId:e.params.backendNodeId,files:[path]});
      await delay(160);await row('Open Horizontal');await fit();
    };
    const capture=async (name,zoom=1)=>{
      await move([28,56]);
      const {data,img,cal}=await captureCalibrated(stable,shot,img=>marker(img,dpr,zoom));
      assert.deepEqual([img.width,img.height],[width*dpr,height*dpr]);
      await write(name,data);
      return {...sample(img,dpr,cal.origin,zoom),cal};
    };
    const play=async cap=>{
      await key('Enter','Enter',2);
      await until(async()=>!await by(43540),'actual Play');await delay(320);
      if(deck){await key('1','Digit1');await delay(320);}else await click([width/2+72,22]);
      const render=await capture('play-'+cap);
      await key('Escape');await until(()=>by(43540),'Esc returns to editor');
      await clear();await fit();
      return render;
    };
    const paletteUndo=async()=>{
      await key('p','KeyP',4);await until(()=>by(43201),'command palette');
      await cdp('Input.insertText',{text:'Undo'});
      const button=await until(()=>js(`(()=>{const e=[...document.querySelectorAll('[role=option]')]
        .find(e=>e.getAttribute('aria-label')==='Undo');return e?{disabled:e.getAttribute('aria-disabled')==='true'}:null;})()`),'real Undo state');
      await key('Escape');await until(async()=>!await by(43201),'closed command palette');
      return !button.disabled;
    };

    await size(width,height,dpr);
    await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
    await row('Open Horizontal');await fit();
    const env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches})');
    assert.deepEqual(env,{width,height,dpr,dark:true});trace.env=env;
    await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const download=await actualFileDownloads({b,width,height,dpr,tag,work,out,fileChoice});
    await js(`(()=>{window.capInputs=[];for(const type of ['pointerdown','keydown','focusin'])document.addEventListener(type,e=>window.capInputs.push({type,key:e.key??null,x:e.clientX??null,y:e.clientY??null,trusted:e.isTrusted,a11y:e.target.dataset?.opA11yId??null}),true);})()`);
    try {
      if(mode==='appearance-layout'){
        trace.appearanceLayout=await observeOpenPathAppearance({b,trace,paths,ui,by,row,open,clear,saveShot:write});
        console.log(tag,'actual Path layout and unchanged-scope probes PASS');
        return;
      }
      if(isAppearance){
        trace.appearance=await replayOpenPathAppearance({b,trace,fixture,paths,out,work,tag,ui,by,row,
          authored:mode==='appearance-reopen'?appearanceAuthored:null,open,clear,fileChoice,paletteUndo,
          capture,saveShot:write});
        console.log(tag,'real Path Appearance',mode,'PASS');
        return;
      }
      if(mode.startsWith('context')){
        trace.context=await replayOpenPathContext({b,trace,fixture,paths,out,work,tag,ui,by,row,
          authored:mode==='context-reopen'?contextAuthored:null,open,clear,fileChoice,paletteUndo,saveShot:write});
        console.log(tag,'real Path Context',mode,'PASS');
        return;
      }
      if(mode.startsWith('alignment')){
        trace.alignment=await replayOpenPathAlignment({b,trace,fixture,paths,out,work,tag,ui,by,row,
          authored:mode==='alignment-reopen'?pathAuthored:null,open,clear,fileChoice,paletteUndo,saveShot:write});
        console.log(tag,'real Path Alignment',mode,'PASS');
        return;
      }
      if(mode==='upstream'){
        trace.sections=await replayStrokeUpstream({b,trace,paths,open,ui,by,row,saveShot:write});
        console.log(tag,'real layer selection, rail fold, reopen and scroll PASS');
        return;
      }
      if(mode==='inspector-reopen'){
        const prior=(await readFile(join(authored,'canvas.ndjson'),'utf8')).trim().split('\n')
          .map(s=>JSON.parse(s)).find(r=>r.width===width&&r.dpr===dpr);
        assert.ok(prior,'corresponding authored replay');
        const path=resolve(authored,tag+'-authored.op');
        await open(path);
        await clear();
        assert.equal(await paletteUndo(),false);
        trace.stages.fresh=await capture('r64-cold-reopened');
        assert.deepEqual(raw(trace.stages.fresh),raw(prior.stages.both));
        assert.deepEqual(negatives(trace.stages.fresh),negatives(prior.stages.both));
        for(const name of ['Open Horizontal','Open Diagonal']){
          await click(point(await row(name)));
          if(!await by(2025)&&width<1000){
            await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-100,y:height-110,deltaX:0,deltaY:176});
          }
          await until(async()=> (await by(2025))?.value==='Square',name+' persisted Cap');
          await write(name.replace(' ','-').toLowerCase(),await shot());
        }
        trace.freshProfile=true;
        trace.noUndo=true;
        console.log(tag,'fresh Chrome profile, actual File Open, Cap and identical paint PASS');
        return;
      }
      if(mode==='inspector'){
        await replayOpenCapInspector({b,trace,fixture:source('none'),out,work,tag,paths,ui,by,row,clear,
          fileChoice,open,saveShot:write,capture,download,paletteUndo,expected,raw,negatives,sample,probes});
        console.log(tag,'CanvasKit Inspector pointer/keys, exact transaction, download/reopen PASS');
        return;
      }
      for(const cap of styles){
        if(cap!=='none')await open(paths[cap]);
        const stages=trace.stages[cap]={};
        stages.edit=await capture('edit-'+cap);
        stages.play=await play(cap);
        const png=await download(cap,'png',{saveDialog:cap==='none',inspectDocument:doc=>{
          for(const n of nodes(doc))if(n.stroke)assert.equal(n.stroke.cap,n.id==='r56-unset'?undefined:cap);
        }});
        stages.png={...sample(screenPng(png.raw),dpr,[0,0]),request:png.request};
        assert.deepEqual(stages.png.dimensions,[252*dpr,240*dpr]);
        const svg=await download(cap,'svg');
        const vector=svg.raw.toString();assert.ok(!/<image\b|data:image\//.test(vector));
        assert.equal(/<path id="r56-line"/.test(vector),mode==='verify');
        stages.svg=sample(await rasterizeDownloadedSvg(js,vector,dpr),dpr,[16,16]);
        assert.deepEqual(stages.svg.dimensions,[284*dpr,272*dpr]);
        for(const route of ['edit','play','png','svg']){
          if(mode==='verify')probes(stages[route],cap);
          if(cap!=='none'){
            assert.deepEqual(negatives(stages[route]),negatives(trace.stages.none[route]),'unchanged fallback '+route);
            if(mode==='observe')assert.deepEqual(raw(stages[route]),raw(trace.stages.none[route]),'baseline ignores authored caps');
          }
        }
      }
      await click(point(await row('Open Horizontal')));
      await write('property-path',await shot());
      trace.property=(await ui()).filter(e=>e.r==='combobox').map(e=>e.n);
      const local={};
      for(const format of ['png','svg']){
        const f=await download('square-local',format,{selected:'r56-path'});
        if(baseline)assert.deepEqual(f.raw,await readFile(join(baseline,`${tag}-file-square-local.${format}`)),'exact old selected '+format);
        local[format]={name:f.name,request:f.request,sha256:hash(f.raw)};
      }
      trace.local={...local,exactBaseline:!!baseline};
      assert.equal(await paletteUndo(),false);
      await click(point(await row('Open Horizontal')));
      await key('Backspace');
      await until(async()=> !(await ui()).some(e=>e.r==='treeitem'&&e.n==='Open Horizontal'),'real delete');
      const deleted=await capture('deleted');
      assert.equal(deleted.measured.path[0].probes.body,0);
      assert.equal(await paletteUndo(),true);
      await key('z','KeyZ',2);await row('Open Horizontal');await clear();
      assert.equal(await paletteUndo(),false);
      const undone=await capture('undone');
      assert.deepEqual(raw(undone),raw(trace.stages.square.edit));
      trace.undo={action:'Delete selected path then one undo',history:[false,true,false],before:raw(trace.stages.square.edit),deleted:raw(deleted),restored:raw(undone)};

      // After Open the product is detached, so its actual Save downloads .op.
      const saves=join(work,'saves');await mkdir(saves);
      await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:saves});
      await fileChoice(/^Save$/);
      const saved=await until(async()=>{
        const name=(await readdir(saves)).find(n=>n.endsWith('.op'));
        if(!name)return null;
        const data=await readFile(join(saves,name)).catch(()=>null);
        try{return {data,doc:JSON.parse(data),name};}catch{return null;}
      },'editable Save download');
      assert.deepEqual(saved.doc.pages.map(p=>p.id),fixture.pages.map(p=>p.id));
      for(const n of nodes(saved.doc))if(n.stroke)assert.equal(n.stroke.cap,n.id==='r56-unset'?undefined:'square');
      const savedPath=join(out,tag+'-saved.op');await writeFile(savedPath,saved.data);
      await open(savedPath);assert.equal(await paletteUndo(),false);
      const reopened=await capture('reopened');assert.deepEqual(raw(reopened),raw(trace.stages.square.edit));
      trace.save={name:saved.name,pages:saved.doc.pages.map(p=>p.id),cap:nodes(saved.doc).find(n=>n.id==='r56-path').stroke.cap,cleanHistory:true,after:raw(reopened)};
      if(width===1298&&dpr===2&&mode==='verify'&&!deck){
        await click(point(await by(43510)));
        await click(point(await until(async()=> (await ui()).find(e=>e.r==='menuitem'&&e.n==='Zoom to 200%'),'real 200% button')));
        await until(async()=> (await by(43510))?.n==='200%','200%');await delay(220);
        trace.zoom200=await capture('zoom200',2);
        probes(trace.zoom200,'square');
      }
      console.log(tag,mode,deck?'Deck':'Canvas','real Cap probes, downloads, undo and save/open PASS');
    } catch(error){
      await write('diagnostic',await shot());
      throw error;
    } finally {
      trace.input=await js('capInputs');
      records.push(trace);await writeFile(join(out,'canvas.ndjson'),records.map(x=>JSON.stringify(x)).join('\n')+'\n');
    }
  }));
}
assert.ok(records.length);
