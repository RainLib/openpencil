#!/usr/bin/env node
// The file-bound CanvasKit editor, trusted browser events, and actor receipts.
import assert from 'node:assert/strict';
import {mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {photograph} from '../r48-deck-fallback/optics.mjs';

const [bundle, output, mode='verify']=process.argv.slice(2);
assert(bundle && output && ['verify','before','r76'].includes(mode),'Usage: replay.mjs /bundle/pkg /output [verify|before|r76]');
const out=resolve(output), old=mode==='before', primary=process.platform==='darwin'?4:2;
const views=[[1298,1029],[820,900]];
const center=([x0,y0,x1,y1])=>[(x0+x1)*.5,(y0+y1)*.5];
const id=s=>'r48-'+s.toLowerCase();
const name=s=>'R48 '+s;
await mkdir(out,{recursive:true});

async function run(b,base,file,scratch,view,longer) {
  const lane=(view[0]>1000?'wide':'narrow')+(longer?'-scroll':'');
  const phases={}, trace={view:[...view,2],mode,phases};
  const list=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    pos:e.getAttribute('aria-posinset'),selected:e.getAttribute('aria-selected'),disabled:e.getAttribute('aria-disabled'),
    box:e.dataset.opBounds?.split(',').map(Number)
  }))`);
  const find=async(n,r)=> (await list()).find(e=>e.name===n&&(!r||e.role===r));
  const findRow=n=>find(n,'treeitem');
  const active=()=>b.js(`({label:document.activeElement.getAttribute('aria-label'),id:document.activeElement.id,
    node:document.activeElement.dataset.opA11yId,role:document.activeElement.getAttribute('role'),
    visible:document.activeElement.matches(':focus-visible')})`);
  const focusOn=label=>until(async()=> (await active()).label===label,'focus '+label);
  const selection=()=>get(base,'/api/mcp/selection');
  const document=async()=> (await get(base,'/api/mcp/document')).document;
  const currentRows=async()=> (await list()).filter(e=>e.role==='treeitem'&&e.pos);
  const order=async()=> (await document()).pages[0].children.map(e=>e.id);
  const hit=async (label, role)=>{
    const c=await until(()=>find(label,role),'control '+label);
    assert(c.box?.length===4,label+' hit bounds');
    await b.click(center(c.box));
    return c;
  };
  const target=async s=>center((await until(()=>findRow(name(s)),'row '+s)).box);
  const same=(a,c)=>JSON.stringify(a)===JSON.stringify(c);
  const waitSelected=expected=>until(async()=>{
    const value=(await selection()).selectedIds;
    return same(value,expected)&&value;
  },'actor selection '+expected.join(','));
  const wheel=dy=>b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:180,y:464,deltaX:0,deltaY:dy,modifiers:0});

  async function record(tag, expected, {shot=false,stage=false}={}) {
    await delay(180); await b.stable();
    if(expected) await waitSelected(expected);
    const nodes=await list(), selector=await selection(), focus=await active();
    const inspector=nodes.find(e=>e.id==='2000');
    const canvas=nodes.find(e=>e.id==='4000');
    const zoom=nodes.find(e=>/^\d+(?:\.\d+)?%$/.test(e.name||''))?.name ?? null;
    const mask=!stage&&canvas?.box ? {left:canvas.box[0]+1,right:canvas.box[2],top:52,bottom:view[1],strict:true}:null;
    const plates=await photograph({call:b.cdp},shot?join(out,lane+'-'+tag+'.png'):undefined,mask);
    const rows=nodes.filter(e=>e.role==='treeitem');
    return phases[tag]={selection:selector,rows,focus,inspector:inspector??null,
      camera:{zoom,plates,canvas:canvas?.box??null,stage},order:await order()};
  }
  function sameCamera(a,c, edgeTolerance=0) {
    if(!edgeTolerance) return assert.deepEqual(a.camera,c.camera);
    const {plates:x,...identity}=a.camera, {plates:y,...other}=c.camera;
    assert.deepEqual(identity,other);
    assert.deepEqual(Object.keys(x).sort(),Object.keys(y).sort());
    for(const key of Object.keys(x)) {
      assert(x[key].bounds.every((n,i)=>Math.abs(n-y[key].bounds[i])<=edgeTolerance),
        'same optical pose: '+JSON.stringify([x,y]));
    }
  }
  const localSelection=r=>r.rows.filter(e=>e.selected==='true').map(e=>e.name);
  const ids=s=>s?[id(s)]:[];

  await b.cdp('Page.enable'); await b.cdp('Network.enable'); await b.size(...view,2);
  const nav=await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
  assert(!nav.errorText,nav.errorText);
  await until(()=>find('Sidebar'),'file-bound CanvasKit editor',20000);
  await b.js(`window.r66Events=[];for(const kind of ['pointerdown','pointerup','keydown','focusin','wheel'])
    addEventListener(kind,e=>r66Events.push({kind,trusted:e.isTrusted,t:e.timeStamp,key:e.key,x:e.clientX,y:e.clientY,dy:e.deltaY,
      focus:document.activeElement.getAttribute('aria-label'),target:e.target.getAttribute?.('aria-label')}),true)`);
  if(!await find('Layers')) await hit('Sidebar');
  await until(()=>find('Layers'),'open left rail');
  const original=await document(), disk=await readFile(file);

  if(longer) {
    // Seed a prior selection independently so this is purely a scroll control.
    await hit(name('B'),'treeitem'); await waitSelected(ids('B'));
    await hit('Slides','button'); await until(()=>findRow(name('A')),'Slides');
    const before=await record('before',ids('B'));
    await wheel(620);
    await until(async()=> (await currentRows())[0]?.name!==name('A'),'actual scroller moved');
    const after=await record('after',ids('B'),{shot:true});
    sameCamera(before,after);
    assert.notDeepEqual(before.rows,after.rows);
    assert.deepEqual(await document(),original);
  } else {
    await hit('Slides','button'); await until(()=>findRow(name('A')),'Slides');
    await b.key('Escape');
    const start=await record('none',[],{shot:true});
    const a=await target('A'), c=await target('C');
    await b.move(a); sameCamera(start,await record('hover',[]));
    await b.down(a); sameCamera(start,await record('down',[])); await b.up(a);
    const opened=await record('release-a',old?[]:ids('A'),{shot:true});
    assert.notDeepEqual(opened.camera,start.camera);
    if(!old) {
      assert.equal(opened.inspector?.name,'Frame');
      assert.deepEqual(opened.rows.filter(e=>e.selected==='true').map(e=>e.name),[name('A')]);
    }
    await b.click(a);
    sameCamera(opened,await record('same-a',old?[]:ids('A')));
    if(old) {
      // R60 cannot seed A from the rail. Use the actual Layers action so
      // the second comparison starts with the same prior selection.
      await hit('Layers','button');
      const layer=await until(async()=>{
        const r=await findRow(name('A')); return r&&!r.pos&&r;
      },'real Layers tree before seeding A');
      await b.click(center(layer.box));
      await waitSelected(ids('A')); await hit('Slides','button');
      await until(async()=> (await findRow(name('A')))?.pos,'Slides tree restored');
    }
    const before=await record('prior-a',ids('A'));
    await b.move(c); await record('hover-c',ids('A'));
    await b.down(c); sameCamera(before,await record('down-c',ids('A')));
    // Horizontal drop outside the rail cancels without classifying as reorder.
    const outside=[407,c[1]];
    await b.move(outside,{buttons:1}); await b.up(outside);
    sameCamera(before,await record('cancelled',ids('A')));
    await b.click(c);
    const selected=old?'A':'C';
    const changed=await record('switch-c',ids(selected),{shot:true});
    assert(changed.camera.plates.C?.area>800,'camera shows C');
    assert.equal(changed.inspector?.name,'Frame');
    assert.deepEqual(changed.rows.filter(e=>e.selected==='true').map(e=>e.name),[name(selected)]);
    assert.equal(changed.focus.label,name('C'));
    assert.deepEqual(await document(),original,'click does not edit the document');

    await b.key('Tab'); await focusOn('Present'); sameCamera(changed,await record('tab-present',ids(selected)));
    await b.key('Tab'); await focusOn('Export PDF'); sameCamera(changed,await record('tab-export',ids(selected)));
    await b.key('Enter'); await focusOn('Export all slides');
    await record('pdf-open',ids(selected),{shot:!old});
    await b.key('Escape'); await focusOn('Export PDF');
    const closed=await record('esc-pdf',ids(selected));
    sameCamera(changed,closed);

    const dir=join(scratch,'download'); await mkdir(dir);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:dir});
    await hit('Export PDF','button');
    await hit('Export selected slides (1)','menuitem');
    const {pdf,bytes,raw}=await until(async()=>{
      const pdf=(await readdir(dir)).find(n=>n.endsWith('.pdf'));
      if(!pdf)return false;
      const bytes=await readFile(join(dir,pdf)).catch(()=>null);
      const raw=bytes?.toString('latin1');
      return raw?.startsWith('%PDF-')&&/%%EOF\s*$/.test(raw)&&{pdf,bytes,raw};
    },'completed selected PDF',13000);
    const boxes=[...raw.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(m=>m[1].trim().split(/\s+/).map(Number));
    assert.deepEqual(boxes,old?[[0,0,630,420]]:[[0,0,500,260]]);
    assert.equal([...raw.matchAll(/\/Type\s*\/Page\b/g)].length,1);
    await writeFile(join(out,lane+'-selected.pdf'),bytes);
    trace.pdf={file:pdf,bytes:bytes.length,boxes};

    await hit('Present','button');
    await until(()=>find('Exit presentation'),'actual deck stage');
    const stage=await record('present',undefined,{shot:true,stage:true});
    assert.deepEqual(Object.keys(stage.camera.plates),[selected],'explicit selected board wins');
    await b.key('Escape');
    await until(async()=>!(await find('Exit presentation')) && await find('Slides','button'),'returned editor');
    await delay(700);
    const returned=await record('return',ids(selected),{shot:true});
    // The editor's blue selection ink is close to C's fill. The
    // compositor mask can move by a stroke width while the camera is
    // unchanged. The native receipt asserts exact pan and zoom.
    if(!old) sameCamera(changed,returned,3);

    // This is the existing Inspector name field, not a separately read
    // model mirror. Focus it but do not type or commit a change.
    const [ix,iy]=returned.inspector.box;
    await b.click([ix+74,iy+20]);
    const ime=await until(async()=>{const f=await active();return f.id==='op-ime-input'&&f;},'actual Inspector edit input');
    trace.inspectorInput=ime;
    await b.key('Escape'); await until(async()=> (await active()).id!=='op-ime-input','Inspector releases focus');
    await record('inspector-esc',ids(selected));

    // R76 adds arrow selection but keeps Enter as semantic framing.
    // Check the expected result for the editor generation under test.
    await b.click(c);
    await b.key('ArrowUp','ArrowUp'); await focusOn(name('A'));
    const arrowSelection=mode==='r76'?'A':selected;
    await record('arrow-focus',ids(arrowSelection));
    await b.key('Enter','Enter');
    await record('keyboard-frame',ids(arrowSelection));
    assert.deepEqual(await document(),original);

    await b.click(c);
    if(mode==='r76')await delay(100); // let the independent R73 click finish before drag
    const from=await target('A'), to=await target('C'); to[1]+=37;
    const beforeDrag=await record('before-drag',ids(selected));
    await b.drag(from,to,{mid:()=>record('drag-held',ids(selected))});
    await until(async()=> (await order()).join()===['r48-c','r48-a','r48-b'].join(),'actual reordered deck');
    // The actor can reset its selection mirror after a wholesale document
    // upload. Check the live editor's selected row and retain both readings.
    const afterDrag=await record('after-drag',undefined,{shot:!old});
    assert.deepEqual(localSelection(afterDrag),[name(selected)]);
    sameCamera(beforeDrag,afterDrag,3);
    await b.key('z','KeyZ',primary);
    await until(async()=>same(await document(),original),'one Undo restores the document');
    const undone=await record('undo');
    assert.deepEqual(localSelection(undone),[name(selected)]);

    await b.click(await target('C'));
    await b.key('Escape');
    assert.deepEqual(localSelection(await record('esc-row',[])),[]);
    await hit('Export PDF','button');
    const disabled=await until(()=>find('Export selected slides (0)','menuitem'),'no selected slides PDF row');
    assert.equal(disabled?.disabled,'true');
    trace.emptyPdf=disabled;
    await b.key('Escape');
  }
  assert.deepEqual(await document(),original);
  assert.deepEqual(await readFile(file),disk,'no write to the scratch file');
  trace.events=await b.js('r66Events');
  assert(trace.events.some(e=>e.trusted&&e.kind==='pointerdown'));
  await writeFile(join(out,lane+'.json'),JSON.stringify(trace,null,2)+'\n');
}
for(const v of views) for(const longer of old?[false]:[false,true]) {
  await withDaemon(bundle,longer,(base,file,temp)=>withChrome(b=>run(b,base,file,temp,v,longer)));
}
