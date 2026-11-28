#!/usr/bin/env node
// File-bound CanvasKit, trusted input, and the daemon's actual REST/MCP replies.
import assert from 'node:assert/strict';
import {copyFile, mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {photograph} from '../r48-deck-fallback/optics.mjs';

const [bundle, output, mode='verify']=process.argv.slice(2);
assert(bundle && output && ['verify','before'].includes(mode),
  'Usage: replay.mjs /bundle/pkg /output [verify|before]');
const before=mode==='before', out=resolve(output);
const primary=process.platform==='darwin'?4:2, shift=8;
const names=s=>'R48 '+s;
const originalIds=['r48-a','r48-c','r48-b'], reorderedIds=['r48-c','r48-a','r48-b'];
const center=([l,t,r,b])=>[(l+r)*0.5,(t+b)*0.5];
const equal=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
await mkdir(out,{recursive:true});

function network(events,base) {
  const requests=new Map();
  for(const {method,params:p} of events) {
    if(method==='Network.requestWillBeSent' && p.request.url.startsWith(base+'/')) {
      const url=new URL(p.request.url).pathname;
      if(!/^\/api\/(mcp\/(document|version|selection|sync-reset)|file\/(save|unbind)|export\/pdf)$/.test(url)) continue;
      const body=p.request.postData ? JSON.parse(p.request.postData) : null;
      requests.set(p.requestId,{
        id:p.requestId,path:url,method:p.request.method,time:p.wallTime*1000,stamp:p.timestamp,
        keys:body?Object.keys(body):null,baseVersion:body?.baseVersion ?? null,
        fileBoundEdit:body?.fileBoundEdit??null,selectedIds:body?.selectedIds??null,
        boards:body?.boards??null,
        order:body?.document?.pages?.[0]?.children?.map(n=>n.id)??null,
        docName:body?.document?.name??null,
      });
    }
    const request=requests.get(p?.requestId);
    if(method==='Network.responseReceived' && request) {
      request.status=p.response.status;
      request.responseTime=request.time+1000*(p.timestamp-request.stamp);
    }
  }
  return [...requests.values()];
}

async function replay(b,base,file,scratch,view) {
  const lane=view[0]>1000?'wide':'narrow', phases={}, external=[];
  const trace={mode,view:[...view,2],phases,external};
  const list=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    position:e.getAttribute('aria-posinset'),selected:e.getAttribute('aria-selected'),
    disabled:e.getAttribute('aria-disabled'),box:e.dataset.opBounds?.split(',').map(Number)}))`);
  const control=async (label,role)=> (await list()).find(e=>e.label===label&&(!role||e.role===role));
  const byId=async id=> (await list()).find(e=>e.id===id);
  const ready=(label,role)=>until(()=>control(label,role),label+' '+(role||'control'),12000);
  const click=async (label,role)=>b.click(center((await ready(label,role)).box));
  const rowAt=async letter=>center((await ready(names(letter),'treeitem')).box);
  const focus=()=>b.js(`({id:document.activeElement.id,label:document.activeElement.getAttribute('aria-label')})`);
  const painterNodes=async()=> (await list()).filter(e=>e.role==='treeitem');
  const selection=()=>get(base,'/api/mcp/selection');
  const document=()=>get(base,'/api/mcp/document');
  const writes=(path,after=0)=>network(b.events,base).filter(n=>n.method==='POST'&&n.path===path&&n.time>=after);
  const idsOf=doc=>doc.pages[0].children.map(n=>n.id);
  const waitOrder=(order,v)=>until(async()=>{
    const state=await document();
    return state.version>v&&equal(idsOf(state.document),order)&&state;
  },'daemon publishes '+order.join(','),9000);
  const waitSelected=ids=>until(async()=>{
    const selected=await selection(); return equal(selected.selectedIds,ids)&&selected;
  },'daemon selection '+ids.join(','),5000);
  const waitLocal=labels=>until(async()=>{
    const selected=(await painterNodes()).filter(n=>n.selected==='true').map(n=>n.label);
    return equal(selected,labels)&&selected;
  },'browser selection '+labels.join(','));
  const rpc=async (name)=>{
    const response=await fetch(base+'/mcp',{method:'POST',headers:{'content-type':'application/json'},
      body:JSON.stringify({jsonrpc:'2.0',id:name,method:'tools/call',params:{name,arguments:{}}})});
    assert(response.ok,name);
    const body=await response.json();
    assert(!body.error && !body.result?.isError,JSON.stringify(body));
    return JSON.parse(body.result.content[0].text);
  };
  async function record(tag,{shot=false}={}) {
    await b.stable();
    const time=Date.now(), [nodes,rest,tool,doc,active,disk]=await Promise.all([
      list(),selection(),rpc('get_selection'),document(),focus(),readFile(file),
    ]);
    const rows=nodes.filter(e=>e.role==='treeitem');
    const sel=rows.filter(e=>e.selected==='true').map(e=>e.label);
    const inspector=nodes.find(e=>e.id==='2000')??null;
    const zoom=nodes.find(e=>/^\d+(?:\.\d+)?%$/.test(e.label||''))?.label??null;
    const canvas=nodes.find(e=>e.id==='4000')?.box??null;
    const record={time,rest,tool:tool.selectedIds,toolNodes:tool.nodes?.map(n=>({id:n.id,name:n.name})),
      version:doc.version,order:idsOf(doc.document),diskOrder:idsOf(JSON.parse(disk)),rows,sel,inspector,zoom,canvas,active};
    if(shot) await writeFile(join(out,lane+'-'+tag+'.png'),Buffer.from(await b.shot(),'base64'));
    return phases[tag]=record;
  }
  async function mainState(tag,expected,opts) {
    const state=await record(tag,opts);
    assert.deepEqual(state.sel,[names('C')],tag+' actual browser row');
    assert.equal(state.inspector?.label,'Frame',tag+' actual Inspector');
    assert.deepEqual(state.rest.selectedIds,expected,tag+' REST selection');
    assert.deepEqual(state.tool,expected,tag+' MCP selection');
    assert.deepEqual(state.toolNodes?.map(n=>n.id),expected,tag+' resolves actual node');
    return state;
  }
  async function drag() {
    const a=await rowAt('A'), c=await rowAt('C');
    await b.drag(a,[c[0],c[1]+37],{mid:()=>record('drag-held')});
  }
  async function fileMenu(pattern) {
    await b.click(center((await until(()=>byId('43540'),'actual File menu trigger')).box));
    await until(()=>byId('43541'),'open File menu');
    const row=await until(async()=> (await list()).find(e=>e.role==='menuitem'&&pattern.test(e.label??'')),
      'File menu '+pattern);
    await b.click(center(row.box));
  }
  const undo=()=>b.key('z','KeyZ',primary);
  const redo=()=>b.key('z','KeyZ',primary|shift);
  async function openFile(path) {
    await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
    const from=b.events.length;
    await fileMenu(/^Open file/i);
    const picker=await until(()=>b.events.slice(from).find(e=>e.method==='Page.fileChooserOpened'),
      'actual open file chooser');
    await b.cdp('DOM.setFileInputFiles',{backendNodeId:picker.params.backendNodeId,files:[path]});
  }

  try {
    await b.size(...view,2);
    const nav=await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    assert(!nav.errorText);
    await ready('Sidebar');
    await b.js(`window.r68Input=[];for(const t of ['pointerdown','pointerup','keydown','focusin'])
      addEventListener(t,e=>r68Input.push({kind:t,trusted:e.isTrusted,time:performance.timeOrigin+e.timeStamp,
        key:e.key,mods:[e.ctrlKey,e.metaKey,e.shiftKey], x:e.clientX,y:e.clientY,
        focus:document.activeElement.getAttribute('aria-label')}),true)`);
    assert.equal((await get(base,'/api/mcp/server')).fileBound,true);
    if(!await control('Slides','button')) await click('Sidebar');
    await click('Slides','button');
    await ready(names('C'),'treeitem');
    const start=await record('open');
    assert.deepEqual(start.sel,[]);
    assert.deepEqual(start.rest.selectedIds,[]);
    const first=await document(), original=await readFile(file);
    assert.deepEqual(idsOf(first.document),originalIds);

    await click(names('C'),'treeitem');
    await waitSelected(['r48-c']);
    const picked=await mainState('selected',['r48-c']);
    assert.equal(picked.version,first.version,'selection only does not publish content');
    await drag();
    const held=phases['drag-held'];
    assert.deepEqual(held.sel,[names('C')]);
    assert.equal(held.version,picked.version,'held drag does not publish');
    const released=await record('released');
    assert.deepEqual(released.rows.map(row=>row.label),[names('C'),names('A'),names('B')]);
    assert.deepEqual(released.sel,[names('C')]);
    const afterDrag=await waitOrder(reorderedIds,picked.version);
    const expectation=before?[]:['r48-c'];
    const dragged=await mainState('drag',expectation,{shot:true});
    assert.deepEqual(dragged.diskOrder,originalIds,'not saved just by reordering');
    assert.deepEqual(dragged.canvas,picked.canvas);
    assert.equal(dragged.zoom,picked.zoom);

    await undo();
    const undone=await waitOrder(originalIds,afterDrag.version);
    assert.deepEqual(undone.document,first.document,'one Undo restores all canonical content');
    await mainState('undo',expectation);
    await redo();
    const redone=await waitOrder(reorderedIds,undone.version);
    assert.deepEqual(redone.document,afterDrag.document,'one Redo reproduces the same snapshot');
    const afterRedo=await mainState('redo',expectation);
    // Real Inspector input, not only the existence of its accessible group.
    const [px,py]=afterRedo.inspector.box;
    await b.click([px+74,py+20]);
    trace.inspectorIme=await until(async()=>{
      const active=await focus(); return active.id==='op-ime-input'&&active;
    },'Inspector name field');
    await b.key('Escape');
    await until(async()=> (await focus()).id!=='op-ime-input','Inspector releases focus');

    const downloads=join(scratch,'pdf'); await mkdir(downloads);
    await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
    await click('Export PDF','button');
    await click('Export selected slides (1)','menuitem');
    const leaf=await until(async()=> (await readdir(downloads)).find(s=>s.endsWith('.pdf')),'real PDF download',10000);
    const pdf=await readFile(join(downloads,leaf)), raw=pdf.toString('latin1');
    assert.equal([...raw.matchAll(/\/Type\s*\/Page\b/g)].length,1);
    const boxes=[...raw.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(m=>m[1].trim().split(/\s+/).map(Number));
    assert.deepEqual(boxes,[[0,0,500,260]]);
    assert(writes('/api/export/pdf').some(n=>n.status===200&&equal(n.boards,['r48-c'])));
    await writeFile(join(out,lane+'-selected.pdf'),pdf);
    trace.pdf={boxes,bytes:pdf.length};
    await click('Present','button');
    await ready('Exit presentation');
    await delay(700); await b.stable();
    const pixels=await photograph({call:b.cdp},join(out,lane+'-present.png'));
    assert.deepEqual(Object.keys(pixels),['C']);
    trace.stage=pixels;
    await b.key('Escape');
    await ready(names('C'),'treeitem'); await delay(700);
    const returned=await mainState('return',expectation);
    assert.deepEqual(returned.canvas,dragged.canvas);
    assert.equal(returned.zoom,dragged.zoom);

    // Prove Save itself preserves the live C mirror, regardless of whether
    // the preceding periodic publication already lost it on the stock build.
    if(before) {
      await click(names('A'),'treeitem'); await waitSelected(['r48-a']);
      await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    }
    await mainState('pre-save',['r48-c']);
    assert.deepEqual(await readFile(file),original);
    await fileMenu(/^Save$/);
    const saved=await waitOrder(reorderedIds,redone.version);
    const onDisk=await readFile(file);
    assert.notDeepEqual(onDisk,original);
    assert.deepEqual(idsOf(JSON.parse(onDisk)),reorderedIds);
    const disk=JSON.parse(onDisk);
    assert(!('selection' in disk) && !('selectedIds' in disk) && !('fileBoundEdit' in disk));
    assert.deepEqual(saved.document,redone.document);
    await until(()=>writes('/api/file/save').find(n=>n.status===200),'actual Save HTTP 200');
    await writeFile(join(out,lane+'-saved.op'),onDisk);
    await mainState('save',expectation,{shot:true});

    await undo();
    const backed=await waitOrder(originalIds,saved.version);
    assert.deepEqual(backed.document,first.document,'one Undo after Save restores the in-memory order');
    assert.deepEqual(await readFile(file),onDisk,'Undo changes memory, not the saved checkpoint');
    await mainState('undo-after-save',expectation);
    await undo(); await delay(2200);
    assert.equal((await document()).version,backed.version,'no duplicate history step');

    // A deliberate clear is a selection message, never a content POST.
    if(before) {
      await click(names('A'),'treeitem'); await waitSelected(['r48-a']);
      await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    }
    const clearTime=Date.now();
    await b.key('Escape');
    await waitLocal([]); await waitSelected([]);
    const clear=await record('user-clear');
    assert(!clear.inspector);
    assert.equal(clear.version,backed.version);
    assert(writes('/api/mcp/selection',clearTime).some(n=>equal(n.selectedIds,[])));
    await click('Export PDF','button');
    assert.equal((await ready('Export selected slides (0)','menuitem')).disabled,'true');
    await b.key('Escape');

    await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    await b.key('Backspace');
    await waitLocal([]); await waitSelected([]);
    const missing=await waitOrder(['r48-a','r48-b'],clear.version);
    const deleted=await record('delete');
    assert(!deleted.inspector && !deleted.rows.some(r=>r.label===names('C')));
    assert.deepEqual(deleted.tool,[]);
    await undo(); await waitOrder(originalIds,missing.version);
    await waitLocal([names('C')]);
    // The existing Undo restores C and its actual selection. Whichever
    // transport arrived first, its ID must resolve in the restored document.
    if(!before) await waitSelected(['r48-c']);
    await mainState('undo-delete',expectation);

    // An explicit REST clear is a mirror-only update, and the original
    // selection publisher is one-way: it does not change the browser's C.
    await click(names('A'),'treeitem'); await waitSelected(['r48-a']);
    await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    const extVersion=(await document()).version, clearMirrorTime=Date.now();
    const result=await fetch(base+'/api/mcp/selection',{method:'POST',headers:{'content-type':'application/json'},
      body:JSON.stringify({selectedIds:[],activePageId:'deck'})});
    assert(result.ok);
    external.push({action:'REST clear',time:clearMirrorTime,status:result.status,reply:await result.json()});
    await mainState('external-rest-clear',[]);
    assert.equal((await document()).version,extVersion);
    const a=await rowAt('A'), c=await rowAt('C');
    await b.drag(a,[c[0],c[1]+37]);
    const emptyPush=await waitOrder(reorderedIds,extVersion);
    await mainState('after-external-clear-push',[]);
    assert.equal(writes('/api/mcp/selection',clearMirrorTime).length,0,'no browser selection echo reasserts C');
    await undo(); await waitOrder(originalIds,emptyPush.version);

    // The JSON-RPC tool's existing versioned notification is a different
    // path: the browser applies the external update and clears selection.
    await click(names('A'),'treeitem'); await waitSelected(['r48-a']);
    await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    const mcpClearTime=Date.now(), v=(await document()).version;
    external.push({action:'MCP clear_selection',time:mcpClearTime,reply:await rpc('clear_selection')});
    await waitSelected([]); await waitOrder(originalIds,v); await waitLocal([]);
    await delay(2300);
    const readback=await record('external-mcp-clear');
    assert(!readback.inspector);
    assert.equal(readback.version,v+1);
    assert.equal(writes('/api/mcp/document',mcpClearTime).length,0,'no external document feedback write');

    // A different file with colliding IDs and page ID must not inherit C.
    await click(names('C'),'treeitem'); await waitSelected(['r48-c']);
    const different=JSON.parse(original);
    different.name='R68 other document';
    different.pages[0].children[1].name='R68 other C';
    different.pages[0].children[1].x+=40;
    const other=join(scratch,'r68-other.op');
    await writeFile(other,JSON.stringify(different));
    await openFile(other);
    await ready('R68 other C','treeitem');
    await until(async()=> (await document()).document.name===different.name,'other document publication',9000);
    const switched=await record('new-file',{shot:true});
    assert.deepEqual(switched.order,originalIds,'the two files deliberately reuse IDs');
    assert.deepEqual(switched.sel,[]);
    assert.deepEqual(switched.rest.selectedIds,[]);
    assert.deepEqual(switched.tool,[]);
    assert(!switched.inspector);
    assert.equal((await get(base,'/api/mcp/server')).fileBound,false);
    assert.deepEqual(await readFile(file),onDisk,'switching files does not overwrite the first');

    const pushes=writes('/api/mcp/document');
    const ordinary=pushes.filter(req=>req.baseVersion<switched.version-1);
    assert(ordinary.length>=6 && ordinary.every(req=>req.fileBoundEdit===(before?null:true)&&req.status===200));
    const replacement=pushes.filter(req=>req.docName===different.name);
    assert(replacement.length===1 && replacement[0].fileBoundEdit===null);
    const saveRequests=writes('/api/file/save');
    assert.equal(saveRequests.length,1);
    assert.equal(saveRequests[0].fileBoundEdit,before?null:true);
  } catch(error) {
    trace.error=String(error);
    trace.lastControls=await list().catch(()=>[]);
    throw error;
  } finally {
    trace.input=await b.js('window.r68Input ?? []').catch(()=>[]);
    trace.network=network(b.events,base);
    for(const req of trace.network.filter(r=>r.method==='POST' && r.status===200 && r.path!=='/api/export/pdf')) {
      const resp=await b.cdp('Network.getResponseBody',{requestId:req.id}).catch(()=>null);
      if(resp&&!resp.base64Encoded) req.reply=JSON.parse(resp.body);
    }
    await writeFile(join(out,lane+'.json'),JSON.stringify(trace,null,2)+'\n');
  }
}

// A separate bound daemon and headless product mount read the actual bytes
// that Save wrote. The first managed sync-reset loads its backing file.
async function reopenSaved(b,base,file,view,lane) {
  await copyFile(join(out,lane+'-saved.op'),file);
  await b.size(...view,2);
  await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
  const nodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'),box:e.dataset.opBounds?.split(',').map(Number)}))`);
  const find=async (n,role)=> (await nodes()).find(e=>e.label===n&&(!role||e.role===role));
  const click=async (n,role)=>b.click(center((await until(()=>find(n,role),n,17000)).box));
  await until(()=>find('Sidebar'),'reopened editor',17000);
  if(!await find('Slides','button')) await click('Sidebar');
  await click('Slides','button');
  const rows=await until(async()=>{
    const list=(await nodes()).filter(e=>e.role==='treeitem');
    return equal(list.map(e=>e.label),[names('C'),names('A'),names('B')])&&list;
  },'reopened real Slides order from disk');
  const [doc,sel,server]=await Promise.all([
    get(base,'/api/mcp/document'),get(base,'/api/mcp/selection'),get(base,'/api/mcp/server'),
  ]);
  assert(server.fileBound);
  assert.deepEqual(doc.document.pages[0].children.map(b=>b.id),reorderedIds);
  assert.deepEqual(sel.selectedIds,[]);
  assert(!rows.some(r=>r.selected==='true'));
  assert(!(await nodes()).find(e=>e.id==='2000'));
  const saved=JSON.parse(await readFile(file));
  assert.deepEqual(saved.pages,doc.document.pages);
  const result={view:[...view,2],version:doc.version,order:reorderedIds,selection:sel,rows};
  await writeFile(join(out,lane+'-reopened.json'),JSON.stringify(result,null,2)+'\n');
}

for(const view of [[1298,1029],[820,900]]) {
  const lane=view[0]>1000?'wide':'narrow';
  await withDaemon(bundle,false,(base,file,scratch)=>withChrome(b=>replay(b,base,file,scratch,view)));
  await withDaemon(bundle,false,(base,file)=>withChrome(b=>reopenSaved(b,base,file,view,lane)));
}
