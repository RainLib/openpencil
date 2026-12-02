#!/usr/bin/env node
// Only private daemons on ephemeral loopback ports, from an existing package.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {button,canvasInk,get,screenPng,sha,stable,tap,ui,until,withChrome,withDaemon}
  from '../r107-move-selection/browser-lib.mjs';
import {add,blurWithHeldMouse,center,finalDelta,firstDelta,geometry,installPointerAudit,mouseFurther,
  mouseHeld,movedInk,nearGeometry,originalGeometry,outside,points,resized,snapshot,translated,views}
  from './observe.mjs';

const [mode,out,bundle,daemon,digest]=process.argv.slice(2);
assert(['baseline','candidate'].includes(mode)&&out&&bundle&&daemon&&/^[a-f0-9]{64}$/.test(digest),
  'Usage: node replay.mjs baseline|candidate OUT EXISTING_PACKAGE EXISTING_DAEMON EXPECTED_WASM_SHA256');
process.env.OPENPENCIL_REPLAY_DAEMON=resolve(daemon);
const binary=join(bundle,'op_host_web_bg.wasm');
const assets=['op_host_web_bg.wasm','op_host_web.js'];
const expected=Object.fromEntries(await Promise.all(assets.map(async p=>[p,sha(await readFile(join(bundle,p)))])));
assert.equal(expected[assets[0]],digest,'caller pins the existing package');
const fixture=fileURLToPath(new URL('../r107-move-selection/rectangles.op',import.meta.url));
const fixtureBytes=await readFile(fixture);
const roots=d=>d.pages[0].children;
const original=roots(JSON.parse(fixtureBytes));
assert.deepEqual(geometry(original),originalGeometry);
const candidate=mode==='candidate';

async function load(b,base,view) {
  assert.equal(new URL(base).hostname,'127.0.0.1');
  assert.notEqual(new URL(base).port,'4310');
  for(const [asset,hash] of Object.entries(expected)) {
    const response=await fetch(base+'/pkg/'+asset);
    assert(response.ok);
    assert.equal(sha(Buffer.from(await response.arrayBuffer())),hash,'private daemon serves the pinned '+asset);
  }
  await b.size(...view);
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','*/api/ai/*','*/api/image/*']});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'})).errorText);
  await b.cdp('Page.bringToFront');
  await until(()=>b.js('document.documentElement.getAttribute("data-op-smoke")==="ok"'),'scratch editor ready',25000);
}

for(const [lane,view] of Object.entries(views)) {
  const dir=resolve(out,mode,lane), [w,h]=view, savedPath=join(dir,'saved.op');
  const report={mode,lane,view,expected,fixtureSha:sha(fixtureBytes),scenarios:{}};
  await mkdir(dir,{recursive:true});
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    await load(b,base,view);
    report.browser=await b.cdp('Browser.getVersion');
    report.privateOrigin=base;
    const doc=()=>get(base,'/api/mcp/document');
    const selection=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
    const readAuthor=async()=>{
      const {document,version}=await doc();
      return {nodes:roots(document),version,selection:await selection(),diskSha:sha(await readFile(file))};
    };
    const initial=await readAuthor();
    assert.deepEqual(initial.nodes,original);
    assert.equal(initial.diskSha,report.fixtureSha);
    const take=(tag,settle)=>snapshot(b,dir,tag,view,'op',readAuthor,settle);
    const waitCount=n=>until(async()=>(await selection()).length===n,'mirrored selection '+n);
    const waitDoc=expected=>until(async()=>{
      const {document,version}=await doc();
      return JSON.stringify(roots(document))===JSON.stringify(expected)?{version}:null;
    },'exact geometry publication',12000);
    const waitGeometry=want=>until(async()=>{
      const {document,version}=await doc();
      const seen=geometry(roots(document));
      return seen.every((node,i)=>node.every((v,j)=>Math.abs(v-want[i][j])<.001))?{version}:null;
    },'released author geometry '+JSON.stringify(want),12000);

    if((await button(b,'Sidebar')).pressed==='false')await tap(b,'Sidebar');
    await until(async()=>(await ui(b)).rows.some(n=>n.label==='R107 Box A'),'private fixture mounted');
    await tap(b,'Sidebar');
    await until(async()=>(await button(b,'Sidebar')).pressed==='false','left sidebar collapsed');
    await b.key('1','Digit1',8);await stable(b,150);
    if((await button(b,'43510')).label!=='100%') {
      await tap(b,'43510');await tap(b,'Zoom to 100%','menuitem');
    }
    await until(async()=>(await button(b,'43510')).label==='100%','100% zoom');
    await b.key('v','KeyV');await b.key('Escape','Escape');
    const ink=async()=>canvasInk(screenPng(await b.shot()),view).rectangles;
    await stable(b,140);
    const [a0]=await ink();
    assert(a0,'original fill before camera calibration');
    const pan=[Math.round(w/2)-170-a0[0],Math.round(h/2)-132-a0[1]];
    const from=[Math.round((w-230)*.6),Math.round(h*.54)];
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    await space('rawKeyDown');await b.drag(from,add(from,pan));await space('keyUp');await stable(b,150);
    const originalInk=await ink(), at=points(originalInk);
    assert.deepEqual(originalInk.map(([x,y,r,z])=>[r-x,z-y]),[[100,60],[58,40]]);
    report.at=at;
    report.originalInk=originalInk;
    await installPointerAudit(b);
    const pair=async()=>{
      await b.click(outside);await waitCount(0);
      await b.click(center(originalInk[0]));await waitCount(1);
      await b.click(center(originalInk[1]),{modifiers:8});await waitCount(2);
    };
    const undo=()=>b.key('z','KeyZ',2);
    const ephemeralBefore=(before,next)=>{
      assert.deepEqual(next.nodes,before.nodes,'no document edit while the pointer is held');
      assert.equal(next.version,before.version,'no document publication while held');
      assert.equal(next.diskSha,before.diskSha,'no private file write while held');
    };
    const checkDisk=async before=>assert.equal(sha(await readFile(file)),before.diskSha);

    for(const intent of ['blank','corner'])for(const control of ['release','escape','blur',
      ...(candidate?['escape-blur','escape-press',...(intent==='blank'?['escape-return']:[])]:[])]) {
      const tag=intent+'-'+control;
      await pair();
      const s={before:await take(tag+'-before')};
      const first=control==='escape-press'?[0,0]:firstDelta;
      const last=control==='escape-return'?[0,0]:finalDelta;
      const start=at[intent], initial=await mouseHeld(b,start,first);
      s.held=await take(tag+'-held');
      ephemeralBefore(s.before,s.held);
      assert.equal(movedInk(s.held.rectangles,originalInk),control!=='escape-press','real held draft paint');
      assert.deepEqual(s.held.selection,['a','b']);
      const hasEscape=control.startsWith('escape');
      const hasBlur=control.endsWith('blur');
      let end=initial;
      if(hasEscape) {
        await b.key('Escape','Escape');
        await waitCount(candidate?0:2);
        s.afterEscape=await take(tag+'-after-escape');
        ephemeralBefore(s.before,s.afterEscape);
        assert.equal(movedInk(s.afterEscape.rectangles,originalInk),candidate&&control!=='escape-press');
        if(candidate) {
          assert.equal(s.afterEscape.chrome.chipBlue,0);
          assert(s.afterEscape.chrome.whiteAtCorners.every(pixels=>pixels===0));
          if(intent==='corner') assert.equal(s.afterEscape.canvas,'nwse-resize');
        }
      }
      if(hasBlur) {
        s.blurred=await blurWithHeldMouse(b,async()=>({n:await b.js('r114.length'),
          focus:await b.js('document.hasFocus()'),...await readAuthor()}));
        s.refocused=await take(tag+'-refocused-still-held');
        ephemeralBefore(s.before,s.refocused);
        assert(!movedInk(s.refocused.rectangles,originalInk),'true window blur drops the draft');
      }
      if(hasEscape||!hasBlur) {
        end=await mouseFurther(b,start,last,first);
        s.afterFurther=await take(tag+'-further-still-held');
        ephemeralBefore(s.before,s.afterFurther);
        const hasDraft=!hasBlur&&(!hasEscape||candidate&&!['escape-press','escape-return'].includes(control));
        assert.equal(movedInk(s.afterFurther.rectangles,originalInk),hasDraft);
        if(control==='release'||candidate&&control==='escape') {
          assert.equal(movedInk(s.afterFurther.rectangles,s.held.rectangles),
            control==='release'||intent==='blank','only translation follows farther after Escape');
          if(candidate&&control==='escape'&&intent==='corner') assert.equal(s.afterFurther.canvas,'nwse-resize');
        }
      }
      await b.up(end);
      const changed=control==='release'||(candidate&&control==='escape');
      const want=intent==='blank'?translated(finalDelta):resized(hasEscape?firstDelta:finalDelta);
      if(changed)await waitGeometry(want);
      else await stable(b,550);
      await waitCount(candidate&&hasEscape?0:2);
      s.released=await take(tag+'-released');
      if(candidate&&intent==='corner'&&hasEscape&&!hasBlur)assert(!s.released.canvas.endsWith('-resize'));
      if(changed) {
        nearGeometry(geometry(s.released.nodes),want);
        assert.equal(s.released.version,s.before.version+1,'exactly one document publication on release');
      } else ephemeralBefore(s.before,s.released);
      await checkDisk(s.before);
      if(candidate&&intent==='corner'&&control==='escape') {
        const mark=b.events.length;
        await tap(b,'43540');await tap(b,'Save','menuitem');
        const receipt=await until(()=>b.events.slice(mark).find(e=>e.method==='Network.responseReceived'&&
          e.params.response.status===200&&e.params.response.url===base+'/api/file/save'),'private explicit File → Save HTTP 200');
        const bytes=await readFile(file), disk=JSON.parse(bytes);
        assert.deepEqual(roots(disk),s.released.nodes);
        assert(!('selection' in disk)&&!('selectedIds' in disk));
        await writeFile(savedPath,bytes);
        report.save={status:receipt.params.response.status,sha256:sha(bytes),nodes:roots(disk)};
      }
      if(changed) {
        await undo();await waitDoc(original);
        await waitCount(hasEscape?0:2);
        s.undo=await take(tag+'-undo');
        assert(!movedInk(s.undo.rectangles,originalInk));
        assert.equal(s.undo.diskSha,candidate&&intent==='corner'&&control==='escape'?
          report.save.sha256:s.before.diskSha,'Undo does not rewrite file bytes');
      }
      report.scenarios[tag]=s;
      console.log(mode,lane,tag,'selection',Object.values(s).map(p=>p.selection.length),'release version',s.released.version);
    }

    for(const [tag,delta,shift,wantSelection] of [['click',[0,0],false,0],['small',[4,0],false,0],
      ['gap',[3,3],false,2],['shift-click',[0,0],true,2],['translate',[5,0],false,2]]) {
      await pair();
      const before=await readAuthor();
      await b.drag(at.blank,add(at.blank,delta),{modifiers:shift?8:0});
      await waitCount(wantSelection);
      if(tag==='translate')await waitGeometry(translated(delta));
      else await stable(b,550);
      const after=await readAuthor();
      if(tag==='translate') {
        await undo();await waitDoc(original);
      } else ephemeralBefore(before,after);
      (report.thresholds??={})[tag]={delta,shift,before,after};
    }
    report.events=await b.js('r114');
    assert(report.events.every(e=>e.trusted));
    for(const intent of ['blank','corner']) {
      const e=report.scenarios[intent+'-escape'];
      const during=report.events.slice(e.held.n,e.afterFurther.n);
      assert(during.some(e=>e.t==='keydown'&&e.key==='Escape')&&during.some(e=>e.t==='pointermove'&&e.buttons===1));
      assert(during.every(e=>!['pointercancel','pointerup','blur'].includes(e.t)));
    }
    const seen=b.events.filter(e=>e.method==='Network.responseReceived'&&e.params.response.url===base+'/pkg/'+assets[0]);
    assert(seen.length&&seen.every(e=>e.params.response.status===200),'Chrome itself requested the pinned package');
  }),fixture);
  if(candidate)await withDaemon(bundle,false,base=>withChrome(async b=>{
    await load(b,base,view);
    const {document}=await get(base,'/api/mcp/document');
    const selection=(await get(base,'/api/mcp/selection')).selectedIds;
    assert.deepEqual(roots(document),report.save.nodes);
    assert.deepEqual(selection,[]);
    report.reopened={privateOrigin:base,nodes:roots(document),selection};
  }),savedPath);
  assert.equal(sha(await readFile(binary)),digest,'package stays fixed through the captures');
  await writeFile(join(dir,'observations.json'),JSON.stringify(report,null,2)+'\n');
}
