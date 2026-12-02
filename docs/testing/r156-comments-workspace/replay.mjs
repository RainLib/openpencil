// Use the real shareable canvas comment store with a disposable bound file.
import assert from 'node:assert/strict';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [output,pkg,daemon,phase='candidate']=process.argv.slice(2);
assert(output&&pkg&&daemon&&['baseline','candidate'].includes(phase));
const out=resolve(output),bundle=await realpath(pkg);
const bin=await realpath(daemon);
process.env.OPENPENCIL_REPLAY_DAEMON=bin;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out,{recursive:true});
const fixture=join(out,'comments.op');
const authored={version:'1.2',children:[
  {id:'greeting',name:'Review card',type:'rectangle',x:90,y:160,width:280,height:240,
    fill:[{type:'solid',color:'#e4e6eb'}]},
]};
const body='Check response';
await writeFile(fixture,JSON.stringify(authored,null,2)+'\n');
const fixtureSha=await hashFile(fixture),wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
const report={phase,bundleWasm:wasm,daemon:await hashFile(bin),lanes:{}};

function mirror(){
  return [...document.querySelectorAll('[data-op-a11y-id]')].flatMap(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return r>x&&b>y?[{id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),
      role:e.getAttribute('role'),expanded:e.getAttribute('aria-expanded'),
      selected:e.getAttribute('aria-selected'),box:[x,y,r-x,b-y]}]:[];
  });
}
const middle=([x,y,w,h])=>[x+w/2,y+h/2];

async function editor(b,base,view,dir,r){
  const local=localBoot(base);
  let saveAllowed=false;
  const net=await guardNetwork(b,(url,method)=>local(url,method)
    ||url.origin===base&&method==='POST'&&(url.pathname==='/api/mcp/document'
      ||saveAllowed&&url.pathname==='/api/file/save'));
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const w=base+'/pkg/op_host_web_bg.wasm';
  await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.url===w
    &&e.params.response.status===200),'actual Wasm');
  assert.equal(sha(Buffer.from(await (await fetch(w)).arrayBuffer())),wasm);
  const rows=()=>b.js(`(${mirror})()`);
  const lookup=async(label,role)=>(await rows()).find(n=>(n.name===label||n.id===label)&&(!role||n.role===role));
  const find=(label,role)=>until(()=>lookup(label,role),String(label),8000);
  const click=async(label,role)=>b.click(middle((await find(label,role)).box));
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const select=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const save=async path=>{
    saveAllowed=true;
    const start=b.events.length;
    try{
      await click('File menu');
      await click('Save');
      const e=await until(()=>b.events.slice(start).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/save'),'actual bound Save');
      assert.equal(e.params.response.status,200);
      const file=JSON.parse(await readFile(path,'utf8'));
      return {status:200,sha256:await hashFile(path),file};
    } finally {saveAllowed=false;}
  };
  const photo=async name=>{
    await b.stable();
    const data=await b.shot();
    await writeFile(join(dir,name+'.png'),Buffer.from(data,'base64'));
    r.photos??={};
    r.photos[name]=sha(Buffer.from(data,'base64'));
    return screenPng(data);
  };
  const layers=async()=>{
    if(!(await lookup(1000))){
      if(!(await lookup(1011)))await click(3010);
      await click(1011);
    }
    await find('Review card','treeitem');
  };
  await find(4000);
  return {lookup,find,click,doc,select,save,photo,layers,network:()=>net.result().delivered};
}

for(const [name,view] of [['wide',[1280,1130,2]],['narrow',[760,780,2]]]){
  const dir=join(out,name);
  await mkdir(dir,{recursive:true});
  const r=report.lanes[name]={view};
  const saved=join(dir,'saved.op');
  try{
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const ui=await editor(b,base,view,dir,r);
      const before=await ui.doc(), initial=await hashFile(file);
      await ui.layers();
      await ui.click('Review card','treeitem');
      await until(async()=>(await ui.select()).includes('greeting'),'pre-existing selection');
      if((await ui.find(4000)).box[0]>0&&name==='narrow') {
        await ui.click(3010);
        await until(async()=>(await ui.find(4000)).box[0]===0,'folded left sidebar');
      }
      const zoom=(await ui.find(43510)).name;
      await ui.photo('00-before');
      await b.key('c','KeyC');
      await b.stable();
      if(phase==='baseline'){
        assert.equal(await ui.lookup('Comments','group'),undefined);
        await ui.photo('01-no-dock');
        assert.equal(await hashFile(file),initial);
        r.legacyModeEntered=true;
        return;
      }
      const comments=await ui.find('Comments');
      const [x,y,w,h]=comments.box;
      const [W,H,d]=view;
      const span=Math.min(W*.36,280);
      for(const [actual,want] of [[x,W-span-8],[y,56],[w,span],[h,H-64]]){
        assert(Math.abs(actual-want)<.25,'measured dock geometry');
      }
      assert.equal(await ui.lookup(2000),undefined,'Comments replaces the Inspector');
      const empty=await ui.find('No comments yet');
      assert(empty.box[0]>=x&&empty.box[1]>y);
      await ui.click('Resolved','tab');
      await ui.find('No resolved comments');
      await ui.click('Open','tab');
      await ui.find('No comments yet');
      r.box=comments.box;
      await ui.photo('01-empty-dock');

      const camera=[(await ui.find(43510)).name,(await ui.find(4000)).box];
      const start=await ui.doc();
      await b.click([x+w*0.58,y+350]);
      await b.cdp('Input.insertText',{text:'This is not a comment'});
      await b.key('Enter');
      assert.deepEqual(await ui.doc(),start,'blank dock never posts a canvas comment');
      assert.deepEqual([(await ui.find(43510)).name,(await ui.find(4000)).box],camera);
      assert.equal(await hashFile(file),initial);

      const canvas=(await ui.find(4000)).box;
      const tip=[canvas[0]+50,335];
      assert(tip[0]+40<x,'actual point is on the unobstructed canvas');
      await b.click(tip);
      await b.stable();
      await b.cdp('Input.insertText',{text:body});
      await ui.photo('02-draft');
      await b.key('Enter');
      const entered=await until(async()=>((await ui.doc()).comments??[]).find(t=>t.messages[0]?.text===body),
        'actual authored comment',5000);
      assert.equal(entered.status??'pending','pending');
      assert((await ui.select()).includes('greeting'),'comment mode preserves real selection');
      await ui.find(body,'button');
      await b.key('Escape'); // Close only the posted thread.
      await ui.find('Comments');
      const [px,py]=[Math.round((tip[0]+8)*d),Math.round((tip[1]-12)*d)];
      const shown=(await ui.photo('03-open-pin')).pixel(px,py);
      await ui.click('Hide markers on canvas','button');
      await ui.find('Show markers on canvas','button');
      const hidden=(await ui.photo('04-hidden-pin')).pixel(px,py);
      assert.notDeepEqual([...shown],[...hidden],'marker control changes real painted pixels');
      await ui.click('Show markers on canvas','button');
      await ui.click(body,'button');
      await ui.photo('05-opened-from-list');
      // One short line gives a 43px message region. Use the actual
      // rendered card's 300px geometry, not a model mutation.
      const right=tip[0]+32;
      const expectedLeft=Math.max(canvas[0],Math.min(right+300<=x?right:tip[0]-308,Math.max(canvas[0],x-300)));
      await b.click([expectedLeft+43,tip[1]+105]);
      await until(async()=>(await ui.doc()).comments?.[0]?.status==='addressed','real Resolve action',8000);
      await ui.find('No comments yet');
      await ui.click('Resolved','tab');
      await ui.find(body,'button');
      await ui.photo('06-resolved');
      await b.key('Escape');
      if(await ui.lookup('Comments')){
        await ui.click('More actions','button');
        await ui.click('Close','button');
      }
      await until(async()=>!(await ui.lookup('Comments')),'dock dismissed');
      assert.equal((await ui.find(43510)).name,zoom);
      assert((await ui.select()).includes('greeting'),'restored original selection');
      assert.deepEqual((await ui.doc()).children,before.children,'no geometry changed');
      const result=await ui.save(file);
      assert.equal(result.file.comments[0].status,'addressed');
      await writeFile(saved,await readFile(file));
      Object.assign(r,{save:{status:200,sha256:result.sha256},comment:result.file.comments[0],
        markerPixels:{shown:[...shown],hidden:[...hidden]},network:ui.network()});
    }),fixture);
    if(phase==='candidate'){
      await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
        const ui=await editor(b,base,view,dir,r);
        await b.key('c','KeyC');
        await ui.click('Resolved','tab');
        await ui.find(body,'button');
        assert.deepEqual((await ui.doc()).comments,[r.comment]);
        assert.equal(await hashFile(file),r.save.sha256);
        await ui.photo('07-cold-resolved');
        r.cold=true;
      }),saved);
    }
    assert.equal(await hashFile(fixture),fixtureSha);
    console.log(phase,name,'passed');
  }catch(e){
    r.error=e.message;
    throw e;
  }finally{
    await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
  }
}
