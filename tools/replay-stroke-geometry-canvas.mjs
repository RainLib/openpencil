#!/usr/bin/env node
// R50 actual product canvas, mirrored inspector, and local file round trip.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile,mkdir,mkdtemp,readFile,readdir,rm,writeFile,realpath} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual} from 'node:util';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {corners,strokePixels} from './replay-stroke-geometry-pixels.mjs';
import {strokeFileOutputs} from './replay-stroke-file-output.mjs';

const [,,arg,bundleArg,mode='verify']=process.argv;
assert.ok(arg&&bundleArg&&['verify','observe'].includes(mode),
  'Usage: node tools/replay-stroke-geometry-canvas.mjs OUTPUT BUNDLE [observe|verify]');
const out=resolve(arg),bundle=await realpath(bundleArg);
const repo=fileURLToPath(new URL('..',import.meta.url));
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const fixture=join(repo,'docs/testing/fixtures/editor-stroke-join-geometry.op');
const children=d=>d.pages[0].children[0].children;
const target=d=>children(d).find(n=>n.id==='r50-join');
const center=e=>[(e.b[0]+e.b[2])/2,(e.b[1]+e.b[3])/2];
const entries=[];
const before=process.env.OPENPENCIL_R50_BASELINE_RECEIPT
  ? (await readFile(process.env.OPENPENCIL_R50_BASELINE_RECEIPT,'utf8')).trim().split('\n').map(s=>JSON.parse(s))
  : null;
await mkdir(out,{recursive:true});

async function withFile(use){
  const work=await mkdtemp(join(tmpdir(),'r50-stroke-'));
  const file=join(work,'geometry.op');
  let worker;
  try {
    await copyFile(fixture,file);
    if(process.env.OPENPENCIL_R52_PLAY==='deck'){
      const doc=JSON.parse(await readFile(file,'utf8'));
      doc.editorMeta.scenario='slides';
      await writeFile(file,JSON.stringify(doc));
    }
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(work,'config')],{
      cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
        OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,reject)=>{
      createInterface({input:worker.stdout}).once('line',line=>{
        try{ready(JSON.parse(line));}catch(error){reject(error);}
      });
      worker.once('error',reject);worker.once('exit',code=>reject(Error('daemon exit '+code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:'+port,file,work);
  } finally {
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1300)]);
    }
    await rm(work,{recursive:true,force:true});
  }
}

function marker(decoded,dpr,zoom,minX=390){
  const matches=(x,y)=> {
    const p=decoded.pixel(x,y);return p[0]===231&&p[1]===32&&p[2]===173;
  };
  let firstX=decoded.width,firstY=decoded.height,lastX=0,lastY=0;
  for(let y=70*dpr;y<decoded.height-64*dpr;y++){
    for(let x=minX*dpr;x<decoded.width;x++)if(matches(x,y)){
      firstX=Math.min(firstX,x);firstY=Math.min(firstY,y);lastX=Math.max(lastX,x);lastY=Math.max(lastY,y);
    }
  }
  assert.ok(lastX>0&&lastY>0,'authored marker painted inside the visible canvas');
  assert.ok(Math.abs(lastX-firstX+1-6*dpr*zoom)<=2&&Math.abs(lastY-firstY+1-6*dpr*zoom)<=2,
    'calibration dimensions match actual zoom and device scale');
  return {origin:[firstX/dpr-12*zoom,firstY/dpr-12*zoom],pixels:[firstX,firstY,lastX+1,lastY+1]};
}

function compareStages(stages){
  const [m,r,b]=['miter','round','bevel'].map(n=>stages[n].primary);
  if(mode==='observe'){
    assert.deepEqual(m.rows,r.rows);assert.deepEqual(m.rows,b.rows);
  }else{
    assert.ok(m.sum>r.sum&&r.sum>b.sum,JSON.stringify([m.sum,r.sum,b.sum]));
    assert.deepEqual([m,r,b].map(v=>[v.probes.miterOnly,v.probes.roundNotBevel]),[[255,255],[0,255],[0,0]]);
    assert.ok(r.partial>0&&b.partial>0,'actual anti-aliased pixels survive');
  }
  for(const n of ['round','undone','bevel','reopened'])assert.deepEqual(stages[n].legacy.rows,stages.miter.legacy.rows);
  assert.deepEqual(stages.undone.primary.rows,m.rows);
  assert.deepEqual(stages.reopened.primary.rows,b.rows);
}

for(const [width,height] of [[1298,1029],[820,700]])for(const dpr of [1,2]){
  if(process.env.OPENPENCIL_REPLAY_WIDTH&&width!==+process.env.OPENPENCIL_REPLAY_WIDTH)continue;
  if(process.env.OPENPENCIL_R50_DPR&&dpr!==+process.env.OPENPENCIL_R50_DPR)continue;
  const tag=width+'-'+dpr+'x';
  await withFile((url,file,work)=>withChrome(async b=>{
    const {cdp,js,size,click,move,key,stable,shot,events}=b;
    const trace={mode,width,height,dpr,stages:{},checks:{}};
    const {stages,checks}=trace;
    await size(width,height,dpr);
    await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
    const ui=()=>js("Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:e.dataset.opA11yId,n:e.getAttribute('aria-label'),r:e.getAttribute('role'),v:e.getAttribute('aria-description'),sel:e.getAttribute('aria-selected'),b:e.dataset.opBounds.split(',').map(Number)}))");
    const by=async id=>(await ui()).find(e=>e.id===String(id));
    const named=async (name,role)=>(await ui()).find(e=>e.n===name&&e.r===role);
    const row=name=>until(()=>named(name,'treeitem'),name,18000);
    const json=async path=>{
      const response=await fetch(url+path,{cache:'no-store'});assert.equal(response.status,200);return response.json();
    };
    const doc=async()=> (await json('/api/mcp/document')).document;
    const noSelection=async()=>(await ui()).filter(e=>e.r==='treeitem'&&e.sel==='true').length===0;
    const range=async()=>{
      await click(center(await row('Text')));
      await click(center(await row('Centered Join')),{modifiers:8});
      await until(async()=>{
        const names=(await ui()).filter(e=>e.r==='treeitem'&&e.sel==='true').map(e=>e.n).sort();
        return isDeepStrictEqual(names,['Centered Join','Text']);
      },'actual mixed selection');
    };
    const clear=async()=>{await key('Escape');await until(noSelection,'closed selector / no selection paint');};
    const capture=async(name,zoom=1)=>{
      await until(noSelection,'unselected canvas');await move([25,9]);await stable();
      const data=await shot(), decoded=screenPng(data);
      assert.deepEqual([decoded.width,decoded.height],[width*dpr,height*dpr]);
      const cal=marker(decoded,dpr,zoom),[x,y]=cal.origin;
      const p=corners(x+42*zoom,y+58*zoom,zoom);
      const [lx,ly]=[x+148*zoom,y+185*zoom];
      const legacy=zoom===1?strokePixels(decoded,dpr,[lx-8,ly-8,8,8],{}):null;
      const primary=strokePixels(decoded,dpr,p.box,p.points);
      stages[name]={cal,zoomTag:await by(43510),primary,legacy,
        interior:[...decoded.pixel(Math.floor((x+100*zoom)*dpr),Math.floor((y+103*zoom)*dpr))]};
      await writeFile(join(out,tag+'-'+name+'.png'),Buffer.from(data,'base64'));
      return primary;
    };
    const fit=async()=>{
      await key('1','Digit1',8);await stable();
      await until(async()=> (await by(43510))?.n?.includes('100%'),'100% canvas zoom');
    };
    const combo=async(name)=>{
      let e=await named(name,'combobox');
      if(!e){
        const panel=await by(2000);
        assert.ok(panel);
        await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-100,y:panel.b[1]+315,deltaX:0,deltaY:340});
        e=await until(()=>named(name,'combobox'),'scrolled '+name);
      }
      return e;
    };
    const edit=async name=>{
      await range();
      const e=await combo('Join');await click(center(e));
      const o=await until(()=>named(name,'option'),'Join '+name);
      await click(center(o));
      await until(async()=>{
        const node=await named('Join','combobox');
        return node?.v===name&&await js('document.activeElement.dataset.opA11yId')===node.id;
      },'genuine Join selection returns focus');
      checks[name+'Control']=await named('Join','combobox');
      await clear();
    };
    const paletteUndo=async()=>{
      await key('p','KeyP',4);
      await until(()=>by(43201),'Command palette actual input');
      await cdp('Input.insertText',{text:'Undo'});
      const disabled=await until(()=>js(`(()=>{
        const e=[...document.querySelectorAll('[role=option]')].find(e=>e.getAttribute('aria-label')==='Undo');
        return e?{off:e.getAttribute('aria-disabled')==='true'}:null;
      })()`),'visible Undo state');
      await key('Escape');await until(async()=>!await by(43201),'close Commands');
      return !disabled.off;
    };
    const compareDoc=async (base,value)=>{
      const expected=structuredClone(base.pages);expected[0].children[0].children[1].stroke.join=value;
      const d=await until(async()=>{const x=await doc();return isDeepStrictEqual(expected,x.pages)&&x;},'canonical stroke '+value,9000);
      return d;
    };
    const fileChoice=async expr=>{
      await click(center(await by(43540)));
      const node=await until(async()=> (await ui()).find(e=>e.r==='menuitem'&&expr.test(e.n??'')),'File '+expr);
      await click(center(node));
    };
    const outputs=process.env.OPENPENCIL_R52_FILE
      ? await strokeFileOutputs({b,width,height,dpr,tag,work,out,fileChoice,
        inEditor:()=>by(43540),calibrate:decoded=>marker(decoded,dpr,1,0)},process.env.OPENPENCIL_R52_FILE)
      : null;
    if(outputs)trace.fileOutputs=outputs.receipts;
    await row('Centered Join');await fit();
    trace.env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches})');
    assert.deepEqual(trace.env,{width,height,dpr,dark:true});
    await js("(()=>{window.r50Input=[];for(const t of ['pointerdown','wheel','keydown','focusin'])document.addEventListener(t,e=>window.r50Input.push({type:t,key:e.key??null,shift:e.shiftKey??null,trusted:e.isTrusted,x:e.clientX??null,y:e.clientY??null,element:e.target.id||e.target.tagName}),true);})()");
    try {
      const original=await doc();
      assert.equal(target(original).stroke.join,'miter');
      assert.equal(await paletteUndo(),false);await capture('miter');
      await outputs?.page('miter',stages.miter);
      await edit('Round');await compareDoc(original,'round');await capture('round');
      await outputs?.page('round',stages.round);
      if(outputs){await click(center(await row('Centered Join')));await outputs.local();await clear();}
      assert.equal(await paletteUndo(),true);await key('z','KeyZ',2);
      await compareDoc(original,'miter');assert.equal(await paletteUndo(),false);await clear();await capture('undone');
      await edit('Bevel');const bevel=await compareDoc(original,'bevel');await capture('bevel');
      await outputs?.page('bevel',stages.bevel);
      assert.equal(await paletteUndo(),true);

      const since=events.length;
      await fileChoice(/^Save$/);
      const saved=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'&&
        new URL(e.params.response.url).pathname==='/api/file/save'),'actual File Save');
      assert.equal(saved.params.response.status,200);
      const disk=JSON.parse(await readFile(file,'utf8'));assert.deepEqual(disk.pages,bevel.pages);
      await copyFile(file,join(out,tag+'-saved.op'));

      await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      const openSince=events.length;
      await fileChoice(/^Open file/i);
      const picker=await until(()=>events.slice(openSince).find(e=>e.method==='Page.fileChooserOpened'),'browser file chooser');
      await cdp('DOM.setFileInputFiles',{backendNodeId:picker.params.backendNodeId,files:[file]});
      await until(async()=>!await paletteUndo(),'reopened document with clean Undo',10000);
      await fit();await capture('reopened');
      await outputs?.page('reopened',stages.reopened);

      const dl=join(work,'downloads');await mkdir(dl);
      await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:dl});
      await fileChoice(/^Save$/);
      const {download,reopened}=await until(async()=>{
        const name=(await readdir(dl)).find(e=>e.endsWith('.op'));
        if(!name)return null;
        const download=join(dl,name);
        // Chrome can create the final path before the download is readable.
        try {
          return {download,reopened:JSON.parse(await readFile(download,'utf8'))};
        } catch(error) {
          if(error instanceof SyntaxError||error.code==='ENOENT')return null;
          throw error;
        }
      },'complete detached real Save');
      assert.deepEqual(reopened.pages,disk.pages);
      await copyFile(download,join(out,tag+'-reopened.op'));
      checks.file={status:200,undoBeforeAfter:[false,true,false],join:target(reopened).stroke.join,
        cap:children(reopened).find(n=>n.id==='r50-cap').stroke.cap,cleanReopen:true};
      compareStages(stages);
      if(before){
        const base=before.find(r=>r.width===width&&r.dpr===dpr);
        assert.ok(base&&base.mode==='observe','paired exact R44 baseline');
        assert.deepEqual(base.stages.miter.legacy.rows,stages.miter.legacy.rows);
        checks.exactBaselineUnsetJoinPixels=true;
      }
      if(width===1298&&mode==='verify'){
        await click(center(await by(43510)));
        const two=await until(()=>named('Zoom to 200%','menuitem'),'actual 200% menu item');
        await click(center(two));
        await until(async()=> (await by(43510))?.n==='200%','200% canvas zoom');
        // Wait for the closing menu's paint to settle before capturing.
        await delay(220);
        const scaled=await capture('zoom-200',2);
        assert.deepEqual([scaled.probes.miterOnly,scaled.probes.roundNotBevel,scaled.probes.band],[0,0,255]);
      }
      console.log(tag,mode,'miter/round/bevel coverage',...['miter','round','bevel'].map(k=>stages[k].primary.sum));
    }catch(error){
      await writeFile(join(out,tag+'-diagnostic.png'),Buffer.from(await shot(),'base64'));
      throw Error(error.message+' '+JSON.stringify({stages:Object.keys(stages),zoom:await by(43510),studio:(await ui()).filter(e=>e.r==='treeitem')}),{cause:error});
    }finally{
      trace.input=await js('r50Input');
      entries.push(trace);
      await writeFile(join(out,'canvas.ndjson'),entries.map(r=>JSON.stringify(r)).join('\n')+'\n');
    }
  }));
}
assert.ok(entries.length,'at least one viewport ran');
