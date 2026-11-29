import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {localBoot} from '../r118-model-picker/network.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

export const mediaHost='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
export const posterPaths=['b7c822417e3835c25310','87e9bb52d3d9d199ddf4']
  .map(x=>'/goodies/shader-library/images/'+x+'.webp');
export const moviePaths=['ed8b7b4603f0c9fcc2ea','7978c38bbae4571d449d']
  .map(x=>'/goodies/shader-library/videos/'+x+'.webm');
export const lanes={wide:[1298,900,2],compact:[820,760,2]};
export const stagedFixture=(out,file,doc)=>writeFile(join(out,file),JSON.stringify(doc)+'\n');

const snapshot=()=>Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'),e=>{
  const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
  return {id:e.dataset.opA11yId,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
    box:[x,y,r-x,b-y],pressed:e.getAttribute('aria-pressed'),expanded:e.getAttribute('aria-expanded'),
    disabled:e.disabled||e.getAttribute('aria-disabled')==='true',focus:e===document.activeElement};
}).filter(e=>e.box[2]>0&&e.box[3]>0);
export const mid=([x,y,w,h])=>[x+w/2,y+h/2];

async function network(b,base,allow) {
  const delivered=[], blocked=[], responses=[], faults=[], inFlight=new Set();
  const local=localBoot(base);
  let cancellations=0;
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Fetch.requestPaused',({requestId,request,resourceType:type})=>{
    const u=new URL(request.url),m=request.method;
    const accept=local(u,m,type)||u.origin===base&&m==='POST'&&
      ['/api/file/save','/api/mcp/document'].includes(u.pathname)||allow(u,m,type);
    const row={host:u.origin,path:u.pathname,m,type};
    (accept?delivered:blocked).push(row);
    const done=b.cdp(accept?'Fetch.continueRequest':'Fetch.failRequest',
      accept?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>{
      if(error.message.includes('Invalid InterceptionId'))cancellations++;
      else faults.push(error.message);
    }).finally(()=>inFlight.delete(done));
    inFlight.add(done);
  });
  b.listen('Network.responseReceived',({response,type})=>{
    const u=new URL(response.url);
    if(u.protocol!=='https:'&&u.protocol!=='http:')return;
    if(!delivered.some(row=>row.host===u.origin&&row.path===u.pathname)){
      faults.push('unallowed HTTP response');
    }
    if(u.origin!==base)responses.push({host:u.origin,path:u.pathname,type,status:response.status,mime:response.mimeType});
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return {delivered,blocked,responses,async finish(){
    await Promise.all(inFlight);assert.deepEqual(faults,[]);
    return {remote:responses,delivered:delivered.filter(row=>row.host!==base),cancellations};
  }};
}

export async function runLane({bundle,out,lane,fixture,allow,preload,reduced=false},run) {
  const wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    const [width,height,dpr]=lanes[lane];
    const media=reduce=>b.cdp('Emulation.setEmulatedMedia',{features:[
      {name:'prefers-color-scheme',value:'dark'},
      {name:'prefers-reduced-motion',value:reduce?'reduce':'no-preference'},
    ]});
    await b.size(width,height,dpr);
    await media(reduced);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const gate=await network(b,base,allow);
    if(preload)await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:preload});
    await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    const exact=await fetch(base+'/pkg/op_host_web_bg.wasm',{redirect:'error'});
    assert(exact.ok&&sha(Buffer.from(await exact.arrayBuffer()))===wasm);
    const read=()=>b.js('('+snapshot+')()');
    const lookup=async(label,role)=>(await read()).find(e=>e.label===label&&(!role||e.role===role));
    const find=(label,role)=>until(()=>lookup(label,role),label,13000);
    const click=async(label,role)=>b.click(mid((await find(label,role)).box));
    const doc=async()=>(await get(base,'/api/mcp/document')).document;
    const shot=async name=>{
      const image=await b.shot();
      await writeFile(join(out,lane+'-'+name+'.png'),Buffer.from(image,'base64'));
      return image;
    };
    const layer=async name=>{
      if(!(await lookup(name,'treeitem'))){
        const sidebar=(await read()).find(e=>e.id==='1022');
        if(sidebar&&(sidebar.pressed??sidebar.expanded)!=='true')await b.click(mid(sidebar.box));
        const tab=(await read()).find(e=>e.id==='1011');
        if(tab)await b.click(mid(tab.box));
      }
      return find(name,'treeitem');
    };
    const open=async()=>{
      await click('Goodies','button');
      await click('Shaders','tab');
      await find('Use shader example: ASCII Echo — Real usage scene','button');
    };
    const saved=async()=>{
      await click('File menu','button');
      const after=b.events.length;
      await click('Save','menuitem');
      const ack=await until(()=>b.events.slice(after).find(e=>e.method==='Network.responseReceived'&&
        e.params.response.url===base+'/api/file/save'),'real Save acknowledgement',10000);
      assert.equal(ack.params.response.status,200);
      return readFile(file);
    };
    const record={lane,wasm,view:lanes[lane],chrome:(await b.cdp('Browser.getVersion')).product};
    try {
      await run({b,base,media,gate,read,lookup,find,click,layer,open,doc,shot,saved,record,
        mod:await b.js('navigator.platform.includes("Mac")?4:2')});
    } catch(error) {
      record.failure=error.message;
      record.controls=(await read()).slice(0,80);
      await shot('failure');
      throw error;
    } finally {
      record.traffic=await gate.finish();
      await writeFile(join(out,lane+'-receipt.json'),JSON.stringify(record,null,2)+'\n');
    }
  }),fixture);
}
