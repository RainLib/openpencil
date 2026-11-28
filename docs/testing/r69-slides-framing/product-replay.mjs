#!/usr/bin/env node
// A managed, loopback-only editor using a synthetic deck copy and a fresh Chrome.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {fixture,get,repo} from '../r60-slides-rail/harness.mjs';
import {photograph} from './optics.mjs';
import {framingDraft,portraitFixture,sizes} from './matrix.mjs';
import {append,longFixture} from '../r76-slides-keyboard/long-draft.mjs';

const [bundleArg,dir,size,shape='original',lane='after',probe]=process.argv.slice(2);
assert(bundleArg&&dir&&sizes[size]&&(['original','portrait'].includes(shape)||shape==='long'&&['--r76','--r77'].includes(probe))&&
  ['before','after'].includes(lane)&&(!probe||['--r72','--r73','--r76','--r77','--r81','--r111','--r113'].includes(probe)),
  'Usage: product-replay.mjs /staged/pkg /new-output wide|narrow|holdout original|portrait|long before|after [--r72|--r73|--r76|--r77|--r81|--r111|--r113]');
const [w,h,dpr]=sizes[size];
const theme=probe==='--r77'&&process.env.R77_THEME==='light'?'light':'dark';
const bundle=await realpath(bundleArg),out=resolve(dir),spec=shape==='long'?append(framingDraft('original')):framingDraft(shape);
const rectMid=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const phase={};
await mkdir(out);
const scratch=await mkdtemp(join(tmpdir(),'op-r69-deck-'));
const file=join(scratch,'scratch.op');
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
let child;
try {
  const disk=await readFile(shape==='portrait'?portraitFixture:shape==='long'?longFixture:fixture);
  await writeFile(file,disk);
  child=spawn(daemon,['--serve-web','--managed','--port','0','--file',file,'--config-root',join(scratch,'config')],{
    cwd:repo,env:{...process.env,OPENPENCIL_WEB_BUNDLE_DIR:bundle,
      OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},stdio:['pipe','pipe','inherit'],
  });
  const {port}=await new Promise((ready,fail)=>{
    createInterface({input:child.stdout}).once('line',line=>{try {ready(JSON.parse(line));} catch(e) {fail(e);}});
    child.once('error',fail);
    child.once('exit',code=>fail(Error('daemon exited '+code)));
  });
  assert(port);
  const base='http://127.0.0.1:'+port;
  await withChrome(b=>run(b,base,disk));
} finally {
  if(child&&child.exitCode===null&&!child.signalCode) {
    child.kill();
    await Promise.race([new Promise(done=>child.once('exit',done)),delay(1300)]);
  }
  await rm(scratch,{recursive:true,force:true});
}

async function run(b,base,disk) {
  const write=(name,data)=>writeFile(join(out,name),JSON.stringify(data,null,2)+'\n');
  const list=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    pos:e.getAttribute('aria-posinset'),selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),
    box:e.dataset.opBounds?.split(',').map(Number)
  }))`);
  const find=async(name,role)=>(await list()).find(e=>e.name===name&&(!role||e.role===role));
  const hit=async(name,role)=>b.click(rectMid((await until(()=>find(name,role),name)).box));
  const target=async id=>rectMid((await until(()=>find('R48 '+id,'treeitem'),'row '+id)).box);
  const select=async id=>b.click(await target(id));
  const apiState=()=>get(base,'/api/mcp/document');
  const apiDocument=async()=>(await apiState()).document;
  const mirror=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const zoomNative=async()=> (await list()).find(e=>/^\d+(?:\.\d+)?%$/.test(e.name||''))?.name??null;
  const focus=()=>b.js(`({label:document.activeElement.getAttribute('aria-label'),id:document.activeElement.id,
    node:document.activeElement.dataset.opA11yId,visible:document.activeElement.matches(':focus-visible')})`);
  const trace={view:[w,h,dpr],shape,spec,lane,phases:phase};
  const same=(a,c,tolerance=0)=>{
    assert.equal(a.zoom,c.zoom);
    assert.deepEqual(Object.keys(a.plates).sort(),Object.keys(c.plates).sort());
    for(const id in a.plates)assert(a.plates[id].bounds.every((v,i)=>Math.abs(v-c.plates[id].bounds[i])<=tolerance),
      'same visible board envelopes: '+JSON.stringify([a.plates,c.plates]));
  };
  const wheel=(dx,dy,modifiers=0)=>b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:w>1000?802:516,y:h*.56,
    deltaX:dx,deltaY:dy,modifiers});
  async function record(name,want,{shot=false,stage=false,wait=380}={}) {
    await delay(wait);await b.stable();
    const nodes=await list(), canvas=nodes.find(e=>e.id==='4000'),inspector=nodes.find(e=>e.id==='2000');
    const rows=nodes.filter(e=>e.role==='treeitem'&&e.pos);
    const selected=rows.filter(e=>e.selected==='true').map(e=>e.name);
    if(want)assert.deepEqual(selected,want.map(id=>'R48 '+id),name+' live editor selection');
    const mask=!stage&&canvas?.box?{left:canvas.box[0]+1,right:inspector?.box?.[0]??w,top:52,bottom:h,strict:true}:null;
    const plates=await photograph(b.cdp,[w,h,dpr],mask,shot?join(out,name+'.png'):undefined);
    phase[name]={rows,selected,zoom:await zoomNative(),plates,mask,
      panel:{canvas:canvas?.box??null,inspector:inspector?.box??null},
      focus:await focus(),events:await b.js('r69.events.splice(0)'),stage,
      actorSelection:await mirror()};
    await write('partial.json',trace);
    return phase[name];
  }
  async function downloadSelected() {
    const downloads=join(scratch,'downloads');await mkdir(downloads);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await hit('Export PDF','button');
    await hit('Export selected slides (1)','menuitem');
    const leaf=await until(async()=> (await readdir(downloads)).find(x=>x.endsWith('.pdf')),'selected PDF',13000);
    const bytes=await readFile(join(downloads,leaf)),raw=bytes.toString('latin1');
    const boxes=[...raw.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(m=>m[1].trim().split(/\s+/).map(Number));
    assert.deepEqual(boxes,[[0,0,500,260]]);
    assert.equal([...raw.matchAll(/\/Type\s*\/Page\b/g)].length,1);
    await writeFile(join(out,'selected.pdf'),bytes);
    return {boxes,bytes:bytes.length};
  }
  async function finish(original) {
    // R76 also deliberately probes legacy fallthrough to canvas nudge.
    // Record an observed edit even when the actor has not mirrored its Undo.
    if(probe!=='--r76') {
      assert.deepEqual(await apiDocument(),original,'camera/input did not edit JSON');
    }
    assert.deepEqual(await readFile(file),disk,'file bytes unchanged');
    trace.contexts=await b.js('r69.contexts');
    assert(trace.contexts.some(c=>/^webgl2?$/.test(c.kind)&&c.ok),'real CanvasKit GL context');
    const transfers=b.events.filter(({method})=>method==='Network.responseReceived').map(e=>e.params.response.url);
    trace.wasm=transfers.filter(url=>/\.wasm(?:$|\?)/.test(url));
    assert(trace.wasm.some(url=>url.includes('canvaskit')),'actual CanvasKit module loaded');
    trace.browser=await b.cdp('Browser.getVersion');
    trace.trusted=Object.values(phase).flatMap(p=>p.events).filter(e=>e.trusted).length;
    assert(trace.trusted>35);
    await write('complete.json',trace);
  }
  try {
    const assetPin=probe==='--r113'?await import('../r113-fitted-slide-escape/asset-pin.mjs'):null;
    if(assetPin)await b.cdp('Network.setBlockedURLs',{urls:['https://*']});
    const pin=await assetPin?.start(base,bundle,out,daemon);
    if(probe==='--r73') {
      const raw=await readFile(join(repo,'docs/testing/r15-play-frame-owner/browser-probe.js'),'utf8');
      const {install}=await import('../r73-slides-camera/bridge-trace.mjs');
      await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:raw+'\n('+install+')('+JSON.stringify(spec.boards)+')'});
    }
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
      window.r69={contexts:[],events:[]};
      for(const kind of ['pointerdown','pointerup','click','keydown','focusin','wheel']) {
        addEventListener(kind,e=>r69.events.push({kind,trusted:e.isTrusted,stamp:e.timeStamp,at:performance.now(),
          x:e.clientX,y:e.clientY,key:e.key,dx:e.deltaX,dy:e.deltaY,focus:document.activeElement.getAttribute('aria-label'),
          target:e.target.getAttribute?.('aria-label')}),true);
      }
      const original=HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext=function(kind,...opts){
        const c=original.call(this,kind,...opts);
        r69.contexts.push({kind,ok:!!c,canvas:this.id});return c;
      };
    `});
    await b.size(w,h,dpr);
    if(theme==='light')await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
    const nav=await b.cdp('Page.navigate',{url:base+'/?theme='+theme+'&locale=en-US'});
    assert(!nav.errorText,nav.errorText);
    await until(()=>find('Sidebar'),'file-bound CanvasKit editor',20000);
    if(!await find('Layers'))await hit('Sidebar');
    await hit('Slides','button');await until(()=>find('R48 A','treeitem'),'actual Slides rail');
    const original=await apiDocument();
    if(probe) {
      const {exercise}=probe==='--r113'?await import('../r113-fitted-slide-escape/cases.mjs'):
        probe==='--r111'?await import('../r111-slides-easing/paired-optics.mjs'):
        probe==='--r81'?await import('../r81-canvas-wheel-pose/cases.mjs'):
        probe==='--r77'?await import('../r77-slide-card-visual/cases.mjs'):
        probe==='--r76'?await import('../r76-slides-keyboard/cases.mjs'):
        probe==='--r73'?await import('../r73-slides-camera/product-cases.mjs'):
          await import('../r72-slides-escape/product-cases.mjs');
      trace.measures=await exercise({b,out,base,lane,size,shape,spec,theme,view:[w,h,dpr],record,select,locate:target,hit,find,focus,wheel,
        mirror,apiState,downloadSelected});
      if(pin)await pin.finish(b.events);
      await finish(original);
      return;
    }
    await b.key('Escape');
    const initial=await record('initial-none',[],{shot:true});
    const a=await target('A'),c=await target('C');
    await b.move(a);await b.down(a);
    same(initial,await record('first-a-held',[]));
    await b.up(a);
    const opened=await record('first-a',['A'],{shot:true});
    await select('A');same(opened,await record('same-a',['A']));
    await b.move(c);await b.down(c);
    same(opened,await record('c-held',['A']));
    await b.up(c);
    const changed=await record('switch-c',['C'],{shot:true});
    await select('C');same(changed,await record('same-c',['C']));
    await wheel(28,-19);await wheel(31,14);
    const panned=await record('pan-c',['C'],{shot:true});
    assert.notDeepEqual(panned.plates,changed.plates,'trusted pan changed the visible scene');
    await select('C');same(changed,await record('refit-c',['C'],{shot:true}),1.5);
    if(shape==='original'&&changed.zoom!=='100%') {
      await hit(changed.zoom);
      await hit('Zoom to 100%');
      assert.equal((await record('zoom-c',['C'])).zoom,'100%');
      await select('C');same(changed,await record('refit-after-zoom',['C']),1.5);
    }
    await select('B');await record('switch-b',['B'],{shot:true});
    await select('C');const before=await record('before-collapse',['C']);
    // The Inspector disclosure's rendered 24px square in the Frame header.
    // Verify both the loss of the panel and the same control reopening it.
    const toggle=[w-34,72];
    assert(before.panel.inspector);
    await b.click(toggle);
    assert.equal((await record('inspector-toggle',['C'],{shot:true})).panel.inspector,null);
    await select('B');await record('b-with-hidden-inspector',['B'],{shot:true});
    await select('C');await record('c-with-hidden-inspector',['C'],{shot:true});
    await b.click(toggle);
    assert((await record('inspector-reopen',['C'],{shot:true})).panel.inspector);
    if(shape==='original')trace.pdf=await downloadSelected();
    async function play(prefix='') {
      const before=await record(prefix+'before-play',['C']);
      await hit('Present','button');
      await until(()=>find('Exit presentation'),'real Deck surface');
      const stage=await record(prefix+'play',null,{shot:!prefix,stage:true});
      assert.deepEqual(Object.keys(stage.plates),['C']);
      await b.key('Escape');
      await until(async()=>!(await find('Exit presentation'))&&await find('Slides','button'),'return to editing');
      same(before,await record(prefix+'return-c',['C'],{shot:true}),2.5);
    }
    await play();
    await wheel(48,41);
    await play('panned-');
    const ix=phase['panned-return-c'].panel.inspector;
    await b.click([ix[0]+74,ix[1]+20]);
    trace.editing=await until(async()=>{const f=await focus();return f.id==='op-ime-input'&&f;},'editable Frame name');
    await b.key('Escape');
    await until(async()=> (await focus()).id!=='op-ime-input','Editor IME closed');
    await select('C');await b.key('Escape');
    await record('esc-from-row',[],{shot:true});
    await select('A');await record('a-after-esc',['A'],{shot:true});
    await finish(original);
  } catch(error) {
    await write('failed.json',{error:String(error),nodes:await list().catch(()=>null)});
    throw error;
  }
}
