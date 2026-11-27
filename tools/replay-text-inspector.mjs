#!/usr/bin/env node
// Real CanvasKit input and saved file receipts. No provider or production host.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';

const [,,dest,pkg,mode='verify']=process.argv;
assert.ok(dest&&pkg&&['observe','verify'].includes(mode),'Usage: replay-text-inspector.mjs OUTPUT BUNDLE [observe|verify]');
const out=resolve(dest);
await mkdir(out,{recursive:true});
const repo=fileURLToPath(new URL('..',import.meta.url));
const fixture=join(repo,'docs/testing/fixtures/editor-text-inspector.op');
const bundle=await realpath(pkg);
const daemon=resolve(process.env.OPENPENCIL_REPLAY_DAEMON??'target/debug/op-host-web-server');
const labels={'studio-text':'Text','studio-rect':'Rectangle','studio-third':'Third layer'};
const root='panel-board', textId='studio-text', rectId='studio-rect', thirdId='studio-third';
const jsonEq=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
const center=(e)=>[(e.bounds[0]+e.bounds[2])/2,(e.bounds[1]+e.bounds[3])/2];
const node=(file,id)=>file.pages[0].children.find(n=>n.id===root).children.find(n=>n.id===id);
const blue=(image,x,y)=>image.pixel(x,y).every((c,i)=>Math.abs(c-[59,130,246][i])<28);

function whiteBounds(image,nodeBounds,toolbarBounds){
  const {width,height,pixel}=image;
  const minCssX=toolbarBounds[2]+8,maxCssX=nodeBounds[0]-8;
  let l=width,r=0,t=height,b=0;
  for(let y=121;y<height-72;y+=2) for(let x=Math.ceil(minCssX*2);x<maxCssX*2;x+=2) {
    if(!pixel(x,y).every(c=>c>=251))continue;
    l=Math.min(l,x); r=Math.max(r,x); t=Math.min(t,y); b=Math.max(b,y);
  }
  assert.ok(r-l>28 && b-t>26,'painted editable artboard');
  return [l/2,t/2,r/2,b/2];
}

function outlines(image,[l,t,r,b]){
  return [[textId,68,97,95],[rectId,287,130,126],[thirdId,160,242,92]].map(([id,x,y,w])=>{
    const edge=t+y*(b-t)/346;
    const hits=Array.from({length:8},(_,i)=>Math.round(2*(l+(x+w*(i+1)/9)*(r-l)/546)))
      .filter(x=>[-3,-2,-1,0,1,2,3].some(dy=>blue(image,x,Math.round(edge*2)+dy))).length;
    assert.ok(hits>=6,id+' CanvasKit outline agrees with the selected node');
    return {id,topCssY:edge,sampledPositions:8,bluePositions:hits};
  });
}

function textOutlineCenter(image,paneBounds,railBounds){
  const x0=Math.ceil((railBounds[2]+5)*2), x1=Math.floor((paneBounds[0]-5)*2);
  const rows=[];
  for(let y=120;y<image.height-80;y++){
    let start=x1,end=x0,count=0;
    for(let x=x0;x<x1;x++){
      if(!blue(image,x,y))continue;
      start=Math.min(start,x); end=x; count++;
    }
    if(count>30)rows.push({start,end,y,count});
  }
  const best=rows.sort((a,b)=>b.count-a.count)[0];
  assert.ok(best,'painted Text outline after Zoom selection');
  const edges=rows.filter(e=>e.count>best.count*.8&&Math.abs(e.start-best.start)<8&&Math.abs(e.y-best.y)<110);
  const ys=edges.map(e=>e.y);
  assert.ok(Math.max(...ys)-Math.min(...ys)>12,'distinct top and bottom outline at edit zoom');
  return [(.65*best.start+.35*best.end)/2,(Math.max(...ys)+Math.min(...ys))/4];
}

async function withDaemon(use){
  const work=await mkdtemp(join(tmpdir(),'op-r17-'));
  const scratch=join(work,'text-inspector.op');
  let worker;
  try{
    await copyFile(fixture,scratch);
    worker=spawn(daemon,['--serve-web','--managed','--port','0','--file',scratch,
      '--config-root',join(work,'config')],{cwd:repo,env:{...process.env,
      OPENPENCIL_WEB_BUNDLE_DIR:bundle,
      OPENPENCIL_CANVASKIT_DIR:join(repo,'crates/op-host-web/assets/canvaskit')},
      stdio:['pipe','pipe','inherit']});
    const {port}=await new Promise((ready,fail)=>{
      createInterface({input:worker.stdout}).once('line',line=>{
        try{ready(JSON.parse(line));}catch(e){fail(e);}
      });
      worker.once('error',fail);
      worker.once('exit',code=>fail(Error('Daemon exit '+code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:'+port,scratch);
  }finally{
    if(worker&&worker.exitCode===null&&!worker.signalCode){
      worker.kill();
      await Promise.race([new Promise(done=>worker.once('exit',done)),delay(1800)]);
    }
    await rm(work,{recursive:true,force:true});
  }
}

const receipts=[];
const sizes=[[1298,1029],[820,700]].filter(([w])=>
  !process.env.OPENPENCIL_REPLAY_WIDTH || +process.env.OPENPENCIL_REPLAY_WIDTH===w);
assert.ok(sizes.length,'OPENPENCIL_REPLAY_WIDTH must be 1298 or 820');
for(const [width,height] of sizes)await withDaemon((url,file)=>withChrome(async b=>{
  const {cdp,js,click,key,size,stable,shot,events}=b;
  const trace={width,height,dpr:2,states:{},actions:{}};
  const state=trace.states, action=trace.actions;
  const save=async label=>{
    await stable();
    const data=await shot();
    await writeFile(join(out,width+'-'+label+'.png'),Buffer.from(data,'base64'));
    return screenPng(data);
  };
  const get=async path=>{
    const reply=await fetch(url+path,{cache:'no-store'});
    assert.equal(reply.status,200);
    return reply.json();
  };
  const document=async()=> (await get('/api/mcp/document')).document;
  const selection=()=>get('/api/mcp/selection');
  const ui=()=>js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({
    id:e.dataset.opA11yId,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),selected:e.getAttribute('aria-selected'),
    disabled:e.getAttribute('aria-disabled'),bounds:e.dataset.opBounds.split(',').map(Number)
  }))`);
  const by=async id=>(await ui()).find(e=>e.id===String(id));
  const named=async (name,role)=>(await ui()).find(e=>e.label===name&&e.role===role);
  const row=id=>named(labels[id],'treeitem');
  const choose=async(id,modifiers=0)=>click(center(await row(id)),{modifiers});
  const focus=()=>js(`(()=>{const e=document.activeElement;const r=e.getBoundingClientRect();
    return {id:e.id||e.tagName,a11y:e.dataset.opA11yId||null,role:e.getAttribute('role'),
      name:e.getAttribute('aria-label'),value:e.matches('input,textarea')?e.value:null,
      bounds:[r.x,r.y,r.width,r.height]};})()`);
  const ime=()=>until(async()=>{const f=await focus();return f.id==='op-ime-input'&&f;},'actual browser IME');
  const fieldValues=async()=> {
    const doc=await document();
    const now=n=>({id:n.id,x:n.x,y:n.y,opacity:n.opacity??1,font:n.fontSize??null,
      lineHeight:n.lineHeight??null,content:n.content??null});
    return [now(node(doc,textId)),now(node(doc,rectId)),now(node(doc,thirdId))];
  };
  const expectSelection=async(ids,tag,{detached=false}={})=>{
    const expected=[...ids].sort();
    const actual=await until(async()=>{
      const rows=(await ui()).filter(e=>e.role==='treeitem'&&e.selected==='true');
      const uiIds=rows.map(e=>Object.keys(labels).find(id=>labels[id]===e.label));
      const s=detached?null:await selection();
      if((s&&!jsonEq([...s.selectedIds].sort(),expected))||
        !jsonEq([...uiIds].sort(),expected))return false;
      return {page:s?.activePageId??null,ids:s?.selectedIds??uiIds,
        source:detached?'detached accessibility tree':'bound document + accessibility tree',rows:rows.map(e=>e.label),
        pane:await by(2000),zoom:await by(43510)};
    },tag).catch(async error=>{
      await save('selection-miss');
      const elements=(await ui()).filter(e=>e.role==='treeitem'||e.id==='2000');
      throw Error(error.message+' '+JSON.stringify({expected,selection:await selection(),elements,
        inputs:await js('window.r17Inputs.slice(-12)')}));
    });
    if(!detached)assert.equal(actual.page,'inspector');
    state[tag]=actual;
    return actual;
  };
  const patchInput=async text=>{
    await key('a','KeyA',2);
    await cdp('Input.insertText',{text});
  };
  const wheel=(x,y,deltaY)=>cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY});
  const undo=()=>key('z','KeyZ',2);
  const canUndo=async()=>{
    await key('p','KeyP',4);
    const actual=await ime();
    assert.equal(actual.a11y,'43201','R7 real command input');
    await cdp('Input.insertText',{text:'Undo'});
    const c=await until(()=>named('Undo','option'),'real Undo row');
    await key('Escape');
    await until(async()=>!await by(43200),'command palette closes');
    return c.disabled!=='true';
  };
  const waitDoc=async(name,predicate)=>until(async()=>{
    const now=await fieldValues();return predicate(now)&&now;
  },name,7000);
  const finishChoice=async id=>{
    const current=(await ui()).find(e=>e.role==='treeitem'&&e.label===labels[id]&&e.selected==='true');
    if(!current)await choose(id);
  };

  await size(width,height);
  await cdp('Page.navigate',{url:url+'/?locale=en-US&theme=dark'});
  await until(async()=>{try{return await row(textId);}catch{return false;}},'file-bound CanvasKit',18000);
  const env=await js('({dpr:devicePixelRatio,w:innerWidth,h:innerHeight,dark:matchMedia("(prefers-color-scheme:dark)").matches,canvas:[document.querySelector("canvas").width,document.querySelector("canvas").height]})');
  assert.deepEqual(env,{dpr:2,w:width,h:height,dark:true,canvas:[width*2,height*2]});
  trace.environment=env;
  await js(`(()=>{
    window.r17Inputs=[];
    for(const t of ['pointerdown','keydown','beforeinput','compositionstart','compositionupdate','compositionend','focusin','focusout']) {
      document.addEventListener(t,e=>window.r17Inputs.push({type:t,key:e.key??null, trusted:e.isTrusted,
        target:e.target.id||e.target.tagName,modifier:e.shiftKey??null,
        x:e.clientX??null,y:e.clientY??null,inputType:e.inputType??null,
        data:e.data??null,composing:e.isComposing??null,t:+performance.now().toFixed(2)}),true);
    }
  })()`);
  await choose(textId);
  let text=await expectSelection([textId],'selectedText');
  assert.equal(text.pane.label,'Text');
  await key('1','Digit1',8);
  await stable();
  await save('text');
  const toggle=await until(()=>by(2010),'Inspector disclosure');
  await click(center(toggle));
  await until(async()=>!await by(2000),'Inspector body closes');
  const closed=await by(43510);
  assert.ok(closed);
  await save('closed');
  await click(center(await by(2010)));
  await until(()=>by(2000),'Inspector body reopens');
  text=await expectSelection([textId],'textReopened');
  assert.equal(text.pane.bounds[0],width-229);
  assert.ok(closed.bounds[0]>text.zoom.bounds[0],'Zoom follows Inspector side inset');
  state.disclosure={closed:closed.bounds,reopened:text.zoom.bounds,delta:closed.bounds[0]-text.zoom.bounds[0]};
  await choose(rectId,8);
  const mixed=await expectSelection([textId,rectId],'selectedMixed');
  assert.equal(mixed.pane.label,'2 items');
  await save('mixed');
  const [x,y,r,bottom]=mixed.pane.bounds;
  action.original=await fieldValues();
  const mixedX=[x+68,y+164], mixedW=[x+68,y+286], mixOpacity=[x+61,y+430];
  if(mode==='observe'){
    await click([x+55,y+101]); // existing v1 multi-position pill
    action.baselineMixedFocus=await focus();
    await key('Escape');
    await stable();
    await choose(rectId);
    await expectSelection([rectId],'baselineRectangle');
    await choose(textId);
    await expectSelection([textId],'textForScroll');
    await wheel(x+120,Math.min(bottom-43,y+568),180);
    await save('text-scroll');
    trace.inputs=await js('window.r17Inputs');
    receipts.push(trace);
    await writeFile(join(out,'receipts.ndjson'),receipts.map(r=>JSON.stringify(r)).join('\n')+'\n');
    console.log(width,'baseline captures');
    return;
  }

  assert.equal(await canUndo(),false,'selection and disclosure added no undo');
  await click(mixedW);
  assert.notEqual((await focus()).id,'op-ime-input','the incompatible size flag is not an input');
  await click(mixedX);
  action.mixedXFocus=await ime();
  await patchInput('111');
  await key('Enter');
  action.position=await waitDoc('same X applied to both and only both',s=>s[0].x===111&&s[1].x===111&&s[2].x===160);
  await save('mixed-x-committed');
  await undo();
  action.positionUndo=await waitDoc('one Undo restores each initial X',s=>s[0].x===68&&s[1].x===287);
  assert.equal(await canUndo(),false,'exactly one X transaction');

  await click(mixOpacity);
  action.mixedOpacityFocus=await ime();
  await patchInput('72');
  await key('Tab');
  action.opacity=await waitDoc('same opacity applied',s=>s[0].opacity===.72&&s[1].opacity===.72&&s[2].opacity===1);
  await undo();
  action.opacityUndo=await waitDoc('one Undo restores mixed opacity',s=>s[0].opacity===1&&s[1].opacity===.65);
  // R34 adds real typography fields after Opacity in the mixed panel.
  // Undo still works from its Tab successor. Release that draft before R7.
  if((await focus()).id==='op-ime-input') await key('Escape');
  assert.equal(await canUndo(),false,'exactly one opacity transaction');

  // Return through a genuine row selection and repeat the R12 range from
  // the first to the third sibling tab-stop. Verify both actual stores.
  await choose(thirdId);
  await expectSelection([thirdId],'thirdBeforeRange');
  await choose(textId);
  await expectSelection([textId],'textRangeOrigin');
  await choose(thirdId,8);
  const three=await expectSelection([textId,rectId,thirdId],'range');
  assert.equal(three.pane.label,'3 items');
  const rangeImage=await save('range');
  const railBounds=(await by(3000)).bounds;
  action.rangeCanvas=outlines(rangeImage,whiteBounds(rangeImage,three.pane.bounds,railBounds));
  await choose(rectId);
  await expectSelection([rectId],'rectBeforeText');
  await choose(textId);
  text=await expectSelection([textId],'textForTypography');
  const left=text.pane.bounds[0], top=text.pane.bounds[1];
  await wheel(left+116,top+320,-1500);
  await stable();
  const before=await save('text-before-scroll');
  const art=whiteBounds(before,text.pane.bounds,(await by(3000)).bounds);
  const scroll=width<1000?160:0;
  if(scroll)await wheel(left+116,top+318,scroll);
  const after=await save('text-before-input');
  const artAfter=whiteBounds(after,text.pane.bounds,(await by(3000)).bounds);
  assert.deepEqual(artAfter,art,'Inspector wheel does not pan the fitted canvas');
  const wheelShift=scroll?80:0;
  action.typographyScroll={wheelDeltaY:scroll,fieldShift:wheelShift,before:art,after:artAfter};

  // Offsets use the compact text plan (no component row) and the observed
  // real Inspector wheel delta. Subsequent operations are checked in the
  // document, not inferred from the focus ring or a pixel color.
  const sizePoint=[left+159,top+653-wheelShift];
  const setFont=async (value,exit)=>{await click(sizePoint);await ime();await patchInput(String(value));await key(exit);};
  await setFont(24,'Tab');
  action.font=await waitDoc('Tab commits original Font Size field',a=>a[0].font===24&&a[1].font===null);
  action.lineHeightAfterTab=await until(async()=>{
    const current=await focus();
    return current.id==='op-ime-input'&&current.bounds[0]<left+100&&current.bounds[1]>sizePoint[1]+46&&current;
  },'IME anchor follows Tab to the left-hand Line Height row');
  await save('typography-tab');
  await patchInput('180');
  await key('Escape');
  action.lineHeightEscapeFocus=await until(async()=>{const current=await focus();return current.id!=='op-ime-input'&&current;},'Esc releases the Inspector IME');
  assert.equal((await fieldValues())[0].lineHeight,1.2,'Esc discards the neighboring line height draft');
  await undo();
  action.fontUndo=await waitDoc('Font Size Undo restores original',s=>s[0].font===16);
  assert.equal(await canUndo(),false,'one font property transaction');
  await setFont(24,'Enter');
  await waitDoc('font persisted on Enter',s=>s[0].font===24);

  // Use the rendered board to locate the actual text box. Chrome CDP
  // composition is a mechanical browser path, not an OS IME candidate UI.
  // Use an interior point; the ends of a selected text box sit under its
  // eight-pixel resize handles and are intentionally not text-edit hits.
  let entry=[art[0]+(art[2]-art[0])*(108/546),art[1]+(art[3]-art[1])*(107/346)];
  if(width===820){
    await key('2','Digit2',8); // supported Zoom selection, not a CS/DOM transform
    entry=textOutlineCenter(await save('zoom-selection'),text.pane.bounds,railBounds);
    action.textEntryZoom={at:entry,zoom:await by(43510)};
  }
  const [px,py]=entry;
  const editText=async value=>{
    await click([px,py+68]);
    await click([px,py]);
    await click([px,py],{clicks:2});
    const f=await ime().catch(async error=>{
      await save('text-entry-miss');
      throw Error(error.message+' '+JSON.stringify({point:[px,py],art,f:await focus(),
        selection:await selection(),input:await js('window.r17Inputs.slice(-6)')}));
    });
    await key('a','KeyA',2);
    await cdp('Input.imeSetComposition',{text:'中文',selectionStart:2,selectionEnd:2});
    await stable();
    const during=await fieldValues();
    await cdp('Input.insertText',{text:value});
    await click([px,py+62]);
    await waitDoc('text edit is committed',s=>s[0].content===value);
    return {focus:f,preeditDocument:during[0].content,authored:value};
  };
  action.text=await editText('Studio 中文');
  await undo();
  action.textUndo=await waitDoc('text Undo restores original content only',s=>s[0].content==='Studio notes'&&s[0].font===24);
  await finishChoice(textId);
  action.finalText=await editText('Studio 中文');
  await choose(rectId);
  await expectSelection([rectId],'reselectedRectangle');
  await choose(textId);
  await expectSelection([textId],'reselectedText');
  await save('edited-text');

  const openFileMenu=async()=>{await click(center(await by(43540)));await until(()=>by(43541),'actual File menu');};
  const menu=(label)=>until(async()=>(await ui()).find(e=>e.role==='menuitem'&&label.test(e.label??'')),'file action '+label);
  let since=events.length;
  await openFileMenu();
  await click(center(await menu(/^Save$/)));
  const saved=await until(()=>events.slice(since).find(e=>e.method==='Network.responseReceived'
    &&new URL(e.params.response.url).pathname==='/api/file/save'),'file Save response');
  assert.equal(saved.params.response.status,200);
  const disk=await until(async()=>{
    const val=JSON.parse(await readFile(file,'utf8'));
    return node(val,textId).content==='Studio 中文'&&node(val,textId).fontSize===24&&val;
  },'real saved .op');
  const original=JSON.parse(await readFile(fixture,'utf8'));
  assert.deepEqual(disk.pages[1],original.pages[1]);
  assert.deepEqual(disk.pages[0].children[0].children.map(n=>n.id),[textId,rectId,thirdId]);
  for(const id of [rectId,thirdId]){
    const expected=node(original,id);
    for(const [name,val] of Object.entries(expected))assert.deepEqual(node(disk,id)[name],val,id+'.'+name);
  }
  action.persisted={status:saved.params.response.status,text:node(disk,textId),unchangedPage:disk.pages[1].id};

  await cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  since=events.length;
  await openFileMenu();
  await click(center(await menu(/^Open file/i)));
  const chooser=await until(()=>events.slice(since).find(e=>e.method==='Page.fileChooserOpened'),'real file picker');
  await cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
  await until(async()=>!(await by(2000)),'whole document reopens without stale Inspector');
  assert.equal(await canUndo(),false,'reopened history is clean');
  await choose(rectId);
  await expectSelection([rectId],'reopenedRectangle',{detached:true});
  await choose(textId);
  await expectSelection([textId],'reopenedText',{detached:true});
  await save('reopened');
  // The file picker is a detached browser document. Read its own Save
  // download, not the old daemon's copy of the page or selection.
  const downloads=join(dirname(file),'downloads');
  await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  await openFileMenu();
  await click(center(await menu(/^Save$/)));
  const readback=await until(async()=>{
    const name=(await readdir(downloads)).find(v=>v.endsWith('.op'));
    if(!name)return false;
    const path=join(downloads,name);
    return {path,doc:JSON.parse(await readFile(path,'utf8'))};
  },'reopened document Save download');
  assert.deepEqual(readback.doc.pages,disk.pages,'reopened host serialized the saved pages and edits');
  action.reopen={method:'detached Save download',text:node(readback.doc,textId),unchangedPage:readback.doc.pages[1].id,cleanUndo:true};
  trace.inputs=await js('window.r17Inputs');
  assert.ok(trace.inputs.some(e=>e.type==='compositionstart')&&trace.inputs.some(e=>e.type==='compositionend'),'actual browser composition events');
  await copyFile(file,join(out,width+'-saved.op'));
  await copyFile(readback.path,join(out,width+'-reopened.op'));
  receipts.push(trace);
  await writeFile(join(out,'receipts.ndjson'),receipts.map(r=>JSON.stringify(r)).join('\n')+'\n');
  console.log(width,'text, typography, mixed X/opacity, R12 range, one Undo per edit and reopened copy PASS');
}));
