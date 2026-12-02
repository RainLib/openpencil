#!/usr/bin/env node
// Real CanvasKit mixed stroke inputs, transaction receipts, and local file picker.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFile,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual} from 'node:util';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {replayMixedStrokePaint} from './replay-mixed-stroke-paint.mjs';
import {replayMixedStrokeEdges} from './replay-mixed-stroke-edges.mjs';

const [,,dest,pkg,mode='verify']=process.argv;
assert.ok(dest&&pkg&&['observe','verify','paint','paint-observe','edges','edges-observe'].includes(mode),
  'Usage: replay-mixed-stroke.mjs OUTPUT BUNDLE [observe|verify|paint|paint-observe|edges|edges-observe]');
const out=resolve(dest), bundle=await realpath(pkg);
await mkdir(out,{recursive:true});
const repo=fileURLToPath(new URL('..',import.meta.url));
const fixture=join(repo,'docs/testing/fixtures/editor-mixed-stroke.op');
const noStroke=join(repo,'docs/testing/fixtures/editor-mixed-inspector.op');
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const labels={'studio-text':'Text','studio-rect':'Outline A','studio-outline-b':'Outline B','studio-plain':'Plain','studio-spare':'Untouched'};
const [T,A,B,P,U]=Object.keys(labels);
const center=e=>[(e.bounds[0]+e.bounds[2])/2,(e.bounds[1]+e.bounds[3])/2];
const children=doc=>doc.pages[0].children.find(n=>n.id==='panel-board').children;
const node=(doc,id)=>children(doc).find(n=>n.id===id);
const widths=doc=>[T,A,B,P,U].map(id=>node(doc,id).stroke?.thickness??null);
const sizes=[[1298,1029],[820,700]].filter(([w])=>!process.env.OPENPENCIL_REPLAY_WIDTH||w===+process.env.OPENPENCIL_REPLAY_WIDTH);
assert.ok(sizes.length,'OPENPENCIL_REPLAY_WIDTH must be 1298 or 820');

async function withDaemon(use){
  const work=await mkdtemp(join(tmpdir(),'op-r38-product-'));
  const file=join(work,'mixed-stroke.op');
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
    await use('http://127.0.0.1:'+port,file,work);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill(); await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);
    }
    await rm(work,{recursive:true,force:true});
  }
}

function signature(base64,[paneX,top,paneRight,paneBottom],rail){
  const {height,pixel}=screenPng(base64);
  const canvas=createHash('sha256'), panel=createHash('sha256');
  for(let y=124;y<height-280;y+=2)for(let x=Math.ceil(2*(rail[2]+8));x<2*(paneX-8);x+=2)canvas.update(pixel(x,y));
  for(let y=top*2+12;y<paneBottom*2-12;y+=4)for(let x=paneX*2+12;x<paneRight*2-12;x+=4)panel.update(pixel(x,y));
  return {canvas:canvas.digest('hex'),panel:panel.digest('hex')};
}

const all=[];
for(const [width,height] of sizes)await withDaemon((url,file,work)=>withChrome(async b=>{
  const {cdp,js,click,key,size,stable,shot,events}=b;
  const trace={width,height,dpr:2,mode,states:{},focus:{},checks:{}};
  const {states,focus,checks}=trace;
  const save=async name=>{
    await stable();const data=await shot();
    await writeFile(join(out,width+'-'+name+'.png'),Buffer.from(data,'base64'));
    return data;
  };
  const get=async path=>{
    const r=await fetch(url+path,{cache:'no-store'});assert.equal(r.status,200);return r.json();
  };
  const document=async()=> (await get('/api/mcp/document')).document;
  const ui=()=>js("Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:e.dataset.opA11yId,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),value:e.getAttribute('aria-description'),expanded:e.getAttribute('aria-expanded'),selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),bounds:e.dataset.opBounds.split(',').map(Number)}))");
  const by=async id=>(await ui()).find(e=>e.id===String(id));
  const named=async(label,role)=>(await ui()).find(e=>e.label===label&&e.role===role);
  const choose=async(id,modifiers=0)=>click(center(await until(()=>named(labels[id],'treeitem'),id)),{modifiers});
  const active=()=>js("(()=>{const e=document.activeElement,r=e.getBoundingClientRect();return {id:e.id||e.tagName,a11y:e.dataset.opA11yId||null,bounds:[r.x,r.y,r.width,r.height]};})()");
  const ime=(where=()=>true)=>until(async()=>{
    const f=await active();return f.id==='op-ime-input'&&where(f)&&f;
  },'actual Inspector IME field');
  const blur=()=>until(async()=>{const f=await active();return f.id!=='op-ime-input'&&f;},'release IME');
  const select=async(ids,tag,{bound=true,withPanel=true}={})=>{
    const want=ids.map(id=>labels[id]).sort();
    const current=await until(async()=>{
      const rows=(await ui()).filter(e=>e.role==='treeitem'&&e.selected==='true').map(e=>e.label).sort();
      const p=await by(2000);
      if(JSON.stringify(rows)!==JSON.stringify(want)||Boolean(p)!==withPanel)return false;
      return {ids,rows,pane:p??null,zoom:await by(43510)};
    },tag).catch(async err=>{
      await save('selection-miss');
      throw Error(err.message+' '+JSON.stringify({want,ui:(await ui()).filter(e=>e.role==='treeitem')}));
    });
    if(bound)current.daemonSelection=await get('/api/mcp/selection');
    if(withPanel)assert.equal(current.pane.label,ids.length+' items');
    states[tag]=current;
    return current;
  };
  const range=async(ids,tag,{bound=true}={})=>{
    await choose(ids[0]);await choose(ids.at(-1),8);return select(ids,tag,{bound});
  };
  const change=async value=>{await key('a','KeyA',2);await cdp('Input.insertText',{text:value});};
  const wheel=(x,y,deltaY)=>cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY});
  const undo=()=>key('z','KeyZ',2);
  const canUndo=async()=>{
    await key('p','KeyP',4);
    assert.equal((await ime(f=>f.a11y==='43201')).a11y,'43201');
    await cdp('Input.insertText',{text:'Undo'});
    const e=await until(()=>named('Undo','option'),'Undo command');
    await key('Escape');
    await until(async()=>!await by(43200),'Command palette closes');
    await blur();
    return e.disabled!=='true';
  };
  const waiting=(tag,predicate)=>until(async()=>{
    const d=await document();return predicate(d)&&d;
  },tag,7000);
  const openMenu=async()=>{await click(center(await by(43540)));await until(()=>by(43541),'File menu');};
  const menu=label=>until(async()=> (await ui()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),'File '+label);
  const saveBound=async expected=>{
    const since=events.length;
    await openMenu();await click(center(await menu(/^Save$/)));
    const response=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'&&
      new URL(e.params.response.url).pathname==='/api/file/save'),'real File Save response');
    assert.equal(response.params.response.status,200);
    const disk=await until(async()=>{
      const d=JSON.parse(await readFile(file,'utf8'));
      return isDeepStrictEqual(d.pages,expected.pages)&&d;
    },'real .op on disk with the authored pages');
    await copyFile(file,join(out,width+'-saved.op'));
    return disk;
  };
  const open=async path=>{
    await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const since=events.length;
    await openMenu();await click(center(await menu(/^Open file/i)));
    const picker=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'real local file chooser');
    await cdp('DOM.setFileInputFiles',{backendNodeId:picker.params.backendNodeId,files:[path]});
  };
  const download=async expected=>{
    const downloads=join(dirname(file),'downloads');
    await mkdir(downloads);await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await openMenu();await click(center(await menu(/^Save$/)));
    const downloaded=await until(async()=>{
      const name=(await readdir(downloads)).find(e=>e.endsWith('.op'));
      return name&&join(downloads,name);
    },'actual detached Save download');
    const readback=JSON.parse(await readFile(downloaded,'utf8'));
    assert.deepEqual(readback.pages,expected.pages);
    await copyFile(downloaded,join(out,width+'-reopened.op'));
    return readback;
  };

  await size(width,height);
  await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
  await until(()=>named('Text','treeitem'),'bound CanvasKit',18000);
  trace.env=await js('({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,dark:matchMedia("(prefers-color-scheme:dark)").matches,canvas:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
  assert.deepEqual(trace.env,{width,height,dpr:2,dark:true,canvas:[width*2,height*2]});
  await js("(()=>{window.r38Input=[];for(const t of ['pointerdown','wheel','keydown','beforeinput','focusin','focusout'])document.addEventListener(t,e=>window.r38Input.push({type:t,key:e.key??null,data:e.data??null,trusted:e.isTrusted,shift:e.shiftKey??null,x:e.clientX??null,y:e.clientY??null,deltaY:e.deltaY??null,target:e.target.id||e.target.tagName,t:+performance.now().toFixed(2)}),true);})()");
  const publish=async()=>{
    trace.input=await js('window.r38Input');
    assert.ok(trace.input.some(e=>e.type==='pointerdown'&&e.trusted&&e.shift));
    all.push(trace);
    await writeFile(join(out,'receipts.ndjson'),all.map(r=>JSON.stringify(r)).join('\n')+'\n');
  };
  const pair=[T,A], both=[...pair,B], partial=[...both,P];
  await choose(T);await key('1','Digit1',8);await stable();
  const pane=(await range(pair,'styledPair')).pane.bounds;
  const [x,y]=pane, rail=(await by(3000)).bounds;
  assert.equal(x,width-229);assert.equal(pane[2]-x,221);
  const orig=await document();
  assert.deepEqual(widths(orig),[null,1,3,null,4]);
  const probeScroll=()=>wheel(x+116,y+320,680);
  const top=async()=>{await wheel(x+116,y+320,-2000);await stable();};
  const pre=signature(await save('one-stroked-top'),pane,rail);
  await probeScroll();
  const post=signature(await save('one-stroked-scroll'),pane,rail);
  assert.equal(post.canvas,pre.canvas,'Inspector wheel does not pan the painted board');
  if(['verify','paint','edges'].includes(mode))assert.notEqual(post.panel,pre.panel,'actual scroll exposes the groups under Stroke');
  checks.scroll={wheel:680,pre,post};
  await top();
  const point=(isPartial=false)=>[x+133,y+(isPartial?613:621)];
  const strokeX=f=>Math.abs(f.bounds[0]-(x+124.5))<=.6;
  const fontX=f=>Math.abs(f.bounds[0]-(x+138.5))<=.6;
  const lineX=f=>Math.abs(f.bounds[0]-(x+40))<=.6;
  const hitWidth=async (isPartial=false)=>{
    await top();await click(point(isPartial));
    return ime(strokeX).catch(async err=>{
      await save('width-hit-miss');
      throw Error(err.message+' '+JSON.stringify({point:point(isPartial),active:await active(),pane}));
    });
  };
  const edgeFocus=async(label,role='combobox')=>until(async()=>{
    const [f,e]=await Promise.all([active(),named(label,role)]);
    return e&&f.a11y===e.id&&{...e,active:f};
  },'DOM focus on '+label);
  const tabToFont=async()=>{
    await key('Tab');
    const f=await until(async()=>{
      const f=await active();
      return ((f.id==='op-ime-input'&&fontX(f))||f.a11y==='2020')&&f;
    },'next actual Inspector stop');
    if(f.id==='op-ime-input')return f; // Replaying a pre-R44 bundle.
    await edgeFocus('Join');
    await key('Tab');await edgeFocus('Cap');
    await key('Tab');return ime(fontX);
  };
  const compareWidth=async(tag,changes)=>{
    const committed=await waiting(tag,d=>Object.entries(changes).every(([id,w])=>node(d,id).stroke?.thickness===w));
    const expected=structuredClone(orig);
    for(const [id,w] of Object.entries(changes))node(expected,id).stroke.thickness=w;
    assert.deepEqual(committed.pages,expected.pages,'only selected existing stroke widths changed');
    checks[tag]=widths(committed);
    return committed;
  };
  const checkUndo=async(tag)=>{
    assert.equal(await canUndo(),true);
    await undo();
    const restored=await waiting(tag,d=>JSON.stringify(widths(d))===JSON.stringify(widths(orig)));
    assert.deepEqual(restored.pages,orig.pages);
    assert.equal(await canUndo(),false,'exactly one width history entry');
    checks[tag]=widths(restored);
  };
  if(mode.startsWith('paint')){
    await replayMixedStrokePaint({mode,width,work,file,ids:[T,A,B,P,U],pane,orig,trace,node,save,
      range,select,top,active,ime,blur,click,key,stable,change,undo,canUndo,waiting,document,hitWidth,
      strokeX,lineX,saveBound,open,download,tabToFont});
    await publish();
    return;
  }
  if(mode.startsWith('edges')){
    await replayMixedStrokeEdges({mode,width,work,file,ids:[T,A,B,P,U],pane,orig,trace,node,save,
      ui,named,range,select,top,active,ime,blur,click,key,stable,change,undo,canUndo,waiting,document,
      hitWidth,fontX,lineX,saveBound,open,download,edgeFocus,probeScroll});
    await publish();
    return;
  }
  if(mode==='observe'){
    await click(point());
    assert.notEqual((await active()).id,'op-ime-input','exact baseline had no width hit at the reference row');
    await range(partial,'partialNoEditor');
    await save('partial-top');
    await publish();console.log(width,'exact baseline with authored strokes remains summary-only');return;
  }

  assert.equal(await canUndo(),false);
  focus.escapeStart=await hitWidth();
  await change('9');await key('Escape');
  focus.escapeEnd=await blur();
  assert.deepEqual((await document()).pages,orig.pages);
  await select(pair,'escapeKeepsSelection');
  await save('width-escape');
  assert.equal(await canUndo(),false);

  focus.pairWidth=await hitWidth();
  await change('6');focus.pairTab=await tabToFont();
  await compareWidth('pair6',{[A]:6});
  await select(pair,'pairEdited');
  await save('one-width-tab');
  await key('Escape');await blur();
  await checkUndo('pairUndone');

  await range(both,'twoStroked');
  await top();await save('two-stroked-top');
  await hitWidth();await key('Enter');await blur();
  assert.deepEqual((await document()).pages,orig.pages,'untouched mixed draft does not write');
  assert.equal(await canUndo(),false);
  focus.twoWidth=await hitWidth();
  await change('7');await key('Enter');await blur();
  await compareWidth('two7',{[A]:7,[B]:7});
  await select(both,'twoEdited');
  await save('two-width-enter');
  await checkUndo('twoUndone');

  await range(partial,'partiallyStyled');
  await top();await save('partial-top');
  focus.partialWidth=await hitWidth(true);
  assert.equal(focus.twoWidth.bounds[1]-focus.partialWidth.bounds[1],8);
  await change('8');await key('Enter');await blur();
  await compareWidth('partial8',{[A]:8,[B]:8});
  await select(partial,'partialEdited');
  await save('partial-width-enter');
  await checkUndo('partialUndone');

  await range(pair,'zeroPair');
  await hitWidth();await change('0');await key('Enter');await blur();
  await compareWidth('zeroKeepsAuthoredStyle',{[A]:0});
  await save('zero-width');
  await checkUndo('zeroUndone');

  await range(partial,'forSave');
  await hitWidth(true);await change('8');focus.savedFont=await tabToFont();
  await change('24');await key('Tab');
  focus.savedLeading=await ime(lineX);
  await change('150%');await key('Enter');await blur();
  const final=await waiting('stroke and R34 Typography authored',d=>node(d,A).stroke?.thickness===8&&
    node(d,B).stroke?.thickness===8&&node(d,T).fontSize===24&&node(d,T).lineHeight===1.5);
  const expect=structuredClone(orig);
  node(expect,A).stroke.thickness=8;node(expect,B).stroke.thickness=8;
  node(expect,T).fontSize=24;node(expect,T).lineHeight=1.5;
  delete node(expect,T).width;delete node(expect,T).height;
  assert.deepEqual(final.pages,expect.pages);
  await select(partial,'finalSelection');

  const disk=await saveBound(final);
  checks.saved={status:200,widths:widths(disk),fontSize:node(disk,T).fontSize,lineHeight:node(disk,T).lineHeight};

  await open(file);
  await select([],'openedClean',{bound:false,withPanel:false});
  assert.equal(await canUndo(),false,'reopened history is clean');
  await range(partial,'openedRange',{bound:false});
  focus.reopenedWidth=await hitWidth(true);
  focus.reopenedFont=await tabToFont();
  await key('Tab');focus.reopenedLeading=await ime(lineX);
  await key('Escape');await blur();
  await save('reopened');
  const readback=await download(disk);
  checks.reopened={widths:widths(readback),historyClean:true};

  // Use the original R34 no-stroke fixture through the same real picker.
  const originalR34=join(work,'r34-no-stroke.op');await copyFile(noStroke,originalR34);
  await open(originalR34);
  await until(()=>named('Rectangle','treeitem'),'actual original R34 document');
  const originalText=await named('Text','treeitem');
  await click(center(originalText));await click(center(await named('Rectangle','treeitem')),{modifiers:8});
  await until(async()=> (await by(2000))?.label==='2 items','actual no-stroke mixed card');
  states.noStroke={pane:await by(2000),zoom:await by(43510)};
  await top();await save('no-stroke');
  await click(point());await stable();
  assert.notEqual((await active()).id,'op-ime-input','no accidental width hit with no stroke targets');
  await publish();
  console.log(width,'actual scoped width, 0/Undo/Tab, retained text, file Save and reopen PASS');
}));
