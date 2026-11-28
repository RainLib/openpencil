import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';

export async function additional({out,bundle,r107}){
  const h=await import(pathToFileURL(join(r107,'browser-lib.mjs')));
  for(const fixture of ['rectangles','mixed'])await one(h,{out,bundle,r107,fixture});
}

async function one(h,{out,bundle,r107,fixture}){
  const {get,withDaemon,withChrome,until,button,tap,stable,screenPng,canvasInk,selectedTextBox,installAudit,cursorAt,sha,ui}=h;
  const dir=join(out,'additional',fixture), source=join(r107,fixture+'.op');
  await mkdir(dir,{recursive:true});
  const savedPath=join(dir,'saved.op');
  const viewport=[1298,1029,2];
  const [w,hh,d]=viewport;
  const mixed=fixture==='mixed';
  const report={fixture,viewport,threshold:[],cancel:[],cursors:{}};
  const load=async(b,base)=>{
    assert.equal(new URL(base).hostname,'127.0.0.1');
    assert.notEqual(new URL(base).port,'4310');
    await b.size(...viewport);
    assert(!(await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'})).errorText);
    await until(()=>b.js('document.documentElement.getAttribute("data-op-smoke")==="ok"'),'editor ready');
  };
  const capture=async (b,tag)=>{
    await stable(b);
    const png=await b.shot();
    if(tag) await writeFile(join(dir,tag+'.png'),Buffer.from(png,'base64'));
    return screenPng(png);
  };
  const doc=base=>get(base,'/api/mcp/document');
  const selection=async base=>(await get(base,'/api/mcp/selection')).selectedIds;
  const originalDoc=JSON.parse(await readFile(source,'utf8'));
  const roots=doc=>doc.pages[0].children;
  const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);

  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    await load(b,base);
    const opened=(await doc(base)).document;
    assert.deepEqual(roots(opened),roots(originalDoc));
    if((await button(b,'Sidebar')).pressed==='false')await tap(b,'Sidebar');
    await until(async()=>(await ui(b)).rows.some(n=>n.label==='R107 Box A'),'the fixture is loaded in the browser');
    await installAudit(b);
    await tap(b,'Sidebar');
    await until(async()=>(await button(b,'Sidebar')).pressed==='false','sidebar collapsed');
    await b.key('1','Digit1',8);await stable(b,150);
    await b.key('0','Digit0',2);await stable(b,160);
    if((await button(b,'43510')).label!=='100%') {
      await tap(b,'43510');
      await tap(b,'Zoom to 100%','menuitem');
    }
    assert.equal((await button(b,'43510')).label,'100%');
    await b.key('v','KeyV');
    await b.key('Escape','Escape');
    await stable(b,120);
    const initial=canvasInk(await capture(b,'before-pan'),viewport);
    assert(initial.rectangles.length,'authored rectangle fill before camera calibration');
    const a0=initial.rectangles[0];
    const pan=[479-a0[0],383-a0[1]], start=[645,590];
    const space=type=>b.cdp('Input.dispatchKeyEvent',{type,key:' ',code:'Space',windowsVirtualKeyCode:32});
    await space('rawKeyDown');await b.drag(start,[start[0]+pan[0],start[1]+pan[1]]);await space('keyUp');
    const ink=canvasInk(await capture(b,'unselected'),viewport);
    const a=ink.rectangles[0];
    assert.equal(Math.round(a[2]-a[0]),100);
    const mid=bb=>[(bb[0]+bb[2])/2,(bb[1]+bb[3])/2];
    const nodeA=mid(a), nodeB=mid(mixed?ink.textInk.box:ink.rectangles[1]);
    const waitCount=n=>until(async()=>(await selection(base)).length===n,'selection count '+n);
    await b.click(nodeB);await waitCount(1);
    const bBox=mixed?selectedTextBox(await capture(b),[a[0]+131,a[1]+80],d,'op'):ink.rectangles[1];
    const blank=[a[0]+112,a[1]+66], br=bBox.slice(2);
    const second=mixed?'t':'b';
    const pair=async()=>{
      await b.click([110,190]);await waitCount(0);
      await b.click(nodeA);await waitCount(1);
      await b.click(nodeB,{modifiers:8});await waitCount(2);
    };
    const keys=(key,code=key,mod=0)=>b.key(key,code,mod);
    async function move(point,delta,shift,tag,cancel=false){
      let held;
      const from=await b.js('r107.events.length');
      await b.drag(point,[point[0]+delta[0],point[1]+delta[1]],{modifiers:shift?8:0,steps:6,mid:async()=>{
        held={ ink:canvasInk(await capture(b,tag&&tag+'-held'),viewport),doc:(await doc(base)).document,selection:await selection(base)};
        if(cancel)await keys('Escape');
      }});
      const released=await capture(b,tag&&tag+'-released');
      return {from,to:await b.js('r107.events.length'),held,ink:canvasInk(released,viewport)};
    }
    const expectDoc=async expected=>until(async()=>{
      const current=await doc(base);return same(roots(current.document),expected)?current:null;
    },'exact authored document published',12000);
    const original=roots(opened);
    if(!mixed){
      await pair();
      const p=[(a[0]+br[0])/2,a[1]];
      for(const [tag,pt] of [['corner7',[br[0]+6.5,br[1]+6.5]],['corner9',[br[0]+9,br[1]+9]],
        ['edge7',[p[0],p[1]+6.5]],['edge9',[p[0],p[1]+9]]])report.cursors[tag]=await cursorAt(b,pt);
      assert.equal(report.cursors.corner7.canvas,'nwse-resize');
      assert.equal(report.cursors.edge7.canvas,'ns-resize');
      for(const c of [report.cursors.corner9,report.cursors.edge9])assert(!c.canvas.endsWith('-resize'));
      for(const [delta,shift,want] of [[[0,0],false,0],[[0,0],true,2],[[4,0],false,0],[[3,3],false,2],[[5,0],true,2]]){
        await pair();
        const sample=await move(blank,delta,shift,null);
        assert.deepEqual(roots(sample.held.doc),original);
        await waitCount(want);
        const expected=delta[0]===5?original.map(n=>({...n,x:n.x+5})):original;
        const authored=await expectDoc(expected);
        report.threshold.push({delta,shift,want,author:roots(authored.document),held:sample.held,events:[sample.from,sample.to]});
        if(delta[0]===5){await keys('z','KeyZ',2);await expectDoc(original);}
      }
    }
    for(const [tag,p] of [['blank',blank],['corner',br]]){
      await pair();
      const before=await doc(base);
      const sample=await move(p,[52,32],true,'cancel-'+tag,true);
      assert.deepEqual(roots(sample.held.doc),original);
      assert.equal(sample.held.selection.length,2);
      assert(sample.held.ink.rectangles.some((box,i)=>box.some((v,j)=>Math.abs(v-ink.rectangles[i][j])>4)),`held ${tag} actually painted its draft`);
      await stable(b,1150);
      const after=await expectDoc(original);
      assert.equal(after.version,before.version,`cancelled ${tag} caused no document publication`);
      await waitCount(2);
      report.cancel.push({tag,beforeVersion:before.version,afterVersion:after.version,...sample});
    }

    await pair();
    const moved=await move(br,[60,26],false,'save-resize');
    assert.deepEqual(roots(moved.held.doc),original);
    const changed=await until(async()=>{
      const value=await doc(base);
      return value.document.pages[0].children[0].width!==(original[0].width)?value:null;
    },'committed resize before Save',12000);
    assert.equal(roots(changed.document)[0].width,mixed?129:132);
    assert.deepEqual(await selection(base),['a',second]);
    const originalBytes=await readFile(file);
    assert.deepEqual(roots(JSON.parse(originalBytes)),original);
    const mark=b.events.length;
    await tap(b,'43540');
    await tap(b,'Save','menuitem');
    const receipt=await until(()=>b.events.slice(mark).find(e=>e.method==='Network.responseReceived'&&e.params.response.url===base+'/api/file/save'&&e.params.response.status===200),'real browser Save HTTP 200');
    const saved=await until(async()=>{const bytes=await readFile(file);return !bytes.equals(originalBytes)?bytes:null;},'actual file bytes');
    const disk=JSON.parse(saved);
    assert.deepEqual(roots(disk),roots(changed.document));
    assert(!('selection' in disk)&&!('selectedIds' in disk));
    await writeFile(savedPath,saved);
    report.save={receipt:{url:receipt.params.response.url,status:receipt.params.response.status},sha256:sha(saved),nodes:roots(disk)};
    await keys('z','KeyZ',2);await expectDoc(original);
    assert.deepEqual(await readFile(file),saved,'undo does not rewrite a saved checkpoint');
    report.events=await b.js('r107.events');
    assert(report.events.every(e=>e.trusted));
    await writeFile(join(dir,'checks.json'),JSON.stringify(report,null,2)+'\n');
  }),source);
  // Reopening uses the actual bytes written by the Save menu, not its API cache.
  await withDaemon(bundle,false,base=>withChrome(async b=>{
    await load(b,base);
    const reopened=(await doc(base)).document;
    assert.deepEqual(roots(reopened),report.save.nodes);
    assert.deepEqual(await selection(base),[]);
    await capture(b,'reopened');
    report.reopen={nodes:roots(reopened),coldDaemon:base};
  }),savedPath);
  await writeFile(join(dir,'checks.json'),JSON.stringify(report,null,2)+'\n');
}
