// Exercise the on-canvas Browser and editor camera with trusted Chrome input.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';

const [output,pkg,server,mode='candidate',lane='both']=process.argv.slice(2);
assert(output&&pkg&&server&&['before','candidate'].includes(mode)&&['both','wide','narrow'].includes(lane),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER [candidate|before] [both|wide|narrow]');
const out=resolve(output),bundle=await realpath(pkg),daemon=await realpath(server);
const wasm=await hashFile(join(bundle,'op_host_web_bg.wasm'));
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out);

// A tiny real HTML page, independent of the editor and with fixed CSS hit
// targets at any responsive viewport. Requests are recorded on the server.
const siteEvents=[];
const desk=`<!doctype html><meta charset="utf-8"><title>Browser camera desk</title>
<style>body{margin:0;color:#192841;background:#f1eee2;font:20px system-ui}
h1{position:absolute;left:36px;top:10px;margin:0;font-size:25px}
button,input{position:absolute;font:inherit;box-sizing:border-box;height:38px}
#count{left:40px;top:60px;width:124px}#label{left:40px;top:114px;width:220px}
#send{left:40px;top:168px;width:140px}</style>
<h1>Browser camera desk</h1><form action="/receipt.html" method="get">
<button type="button" id="count">Count 0</button>
<input name="label" id="label" aria-label="Receipt label" autocomplete="off">
<input type="hidden" name="taps" id="taps" value="0">
<button id="send">Open receipt</button></form><script>
count.onclick=()=>{taps.value=Number(taps.value)+1;count.textContent='Count '+taps.value;};
</script>`;
const fixture=await readFile(new URL('../../../tools/r13-browser-host/browser.op',import.meta.url),'utf8');
const site=createServer((req,res)=>{
  const url=new URL(req.url,'http://127.0.0.1');
  if(req.method!=='GET'||!['/index.html','/receipt.html'].includes(url.pathname)) {
    res.writeHead(404).end();return;
  }
  siteEvents.push({path:url.pathname,query:url.search,credential:Boolean(req.headers.cookie),
    referrer:Boolean(req.headers.referer)});
  if(url.pathname==='/index.html')res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'}).end(desk);
  else res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'}).end(
    '<!doctype html><title>Receipt</title><body style="background:#bbf0cc;color:#15372e"><h1>Receipt</h1>Browser navigation succeeded.');
});
site.listen(0,'127.0.0.1');
await once(site,'listening');
const siteOrigin='http://127.0.0.1:'+site.address().port;
const beforeDoc=JSON.parse(fixture);
const [slot]=beforeDoc.children;
Object.assign(slot,{x:80,y:110,width:1000,height:420});
slot.children[0].explain=siteOrigin+'/index.html';
const source=join(out,'configured.op');
await writeFile(source,JSON.stringify(beforeDoc,null,2)+'\n');
const fileSha=await hashFile(source);
const report={mode,wasm,daemon:await hashFile(daemon),fileSha,lanes:{}};
const pref=JSON.stringify('openpencil-rust-web-settings::anon');
const preference=b=>b.js(`JSON.parse(localStorage.getItem(${pref})??'{}').fit_browser_on_activate ?? null`);
const close=(a,b,tol=.07)=>Math.abs(a-b)<=tol;
const positive=n=>Number.isFinite(n)&&n>0;

function frameGeometry(){
  const f=document.querySelector('[data-op-live-browser] iframe');
  if(!f||f.parentElement.hidden)return null;
  const b=f.getBoundingClientRect(), c=f.parentElement.getBoundingClientRect();
  return {rect:[b.left,b.top,b.width,b.height],clip:[c.left,c.top,c.width,c.height],
    doc:[f.offsetWidth,f.offsetHeight],same:f===globalThis.r148Frame,
    opaque:f.getAttribute('sandbox')==='allow-scripts allow-forms',isolated:f.credentialless};
}

try {
  for(const [name,view] of [['wide',[1298,900,2]],['narrow',[760,760,2]]]) {
    if(lane!=='both'&&name!==lane)continue;
    const record=report.lanes[name]={view};
    const folder=join(out,name);
    await mkdir(folder);
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const [w,h]=view;
      await b.size(...view);
      await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
      const local=localBoot(base);
      const network=await guardNetwork(b,(url,method)=>local(url,method) || (
        method==='GET'&&url.origin===siteOrigin&&['/index.html','/receipt.html'].includes(url.pathname)));
      await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
        if(window===top){globalThis.r148Clicks=[];addEventListener('click',e=>{
          if(e.isTrusted&&e.target.closest('[data-op-live-browser]')&&e.target.tagName==='BUTTON')
            r148Clicks.push(e.target.textContent);
        },true);}`});
      const route=base+'/?locale=en-US&theme=dark';
      assert(!(await b.cdp('Page.navigate',{url:route})).errorText);
      const url=base+'/pkg/op_host_web_bg.wasm';
      const response=await fetch(url,{cache:'no-store'});
      assert(response.ok&&sha(Buffer.from(await response.arrayBuffer()))===wasm);
      await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&e.params.response.url===url
        &&e.params.response.status===200),'exact Web artifact',15000);
      const doc=async()=>(await get(base,'/api/mcp/document')).document;
      const initial=await doc();
      assert.equal(initial.children[0].id,'browser-slot');
      const rows=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
        id:Number(e.dataset.opA11yId), name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
        box:e.dataset.opBounds?.split(',').map(Number)
      })).filter(n=>n.box?.length===4&&n.box[2]>n.box[0]&&n.box[3]>n.box[1])`);
      const lookup=async(label,role)=>(await rows()).find(n=>
        (n.id===label||n.name===label)&&(!role||n.role===role));
      const find=(label,role)=>until(()=>lookup(label,role),String(label),12000);
      const point=([l,t,r,bot])=>[(l+r)/2,(t+bot)/2];
      const click=async(label,role)=>b.click(point((await find(label,role)).box));
      const mod=await b.js('navigator.platform.includes("Mac")?4:2');
      const zoom=async()=>(await find(43510)).name;
      const waitZoom=z=>until(async()=>await zoom()===z,z,9000);
      const geom=()=>b.js(`(${frameGeometry})()`);
      const initialLoads=()=>siteEvents.filter(e=>e.path==='/index.html').length;
      const control=async label=>{
        const p=await until(()=>b.js(`[...document.querySelectorAll('[data-op-live-browser] button')].find(e=>
          e.textContent===${JSON.stringify(label)}&&e.getBoundingClientRect().width>0)?.getBoundingClientRect().toJSON()`),label,10000);
        await b.click([p.left+p.width/2,p.top+p.height/2]);
      };
      const prepare=async()=>{
        await find(4000);
        if(!(await lookup(1000))) {
          if(!(await lookup(1011)))await click(3010);
          await click(1011);
        }
        await delay(230);
        await click('Web preview slot','treeitem');
        await until(async()=>((await get(base,'/api/mcp/selection')).selectedIds??[]).join(',')==='browser-slot','selected slot');
        if(await lookup(2000))await click(2010);
        if((await find(4000)).box[0]>0)await click(3010);
        await b.key('0','Digit0',mod);
        await waitZoom('100%');
        await b.key('-','Minus',mod);
        await waitZoom('50%');
        await b.key('-','Minus',mod);
        await waitZoom('25%');
        await delay(350);
        await b.stable();
      };
      const shot=async file=>{
        await b.stable();
        const buf=Buffer.from(await b.shot(),'base64');
        await writeFile(join(folder,file+'.png'),buf);
        return sha(buf);
      };
      await prepare();
      record.beforeZoom=await zoom();
      const seenBefore=initialLoads();
      await control('Browse');
      await until(()=>initialLoads()>seenBefore,'actual site GET');
      const initialSite=siteEvents.filter(e=>e.path==='/index.html')[seenBefore];
      assert(!initialSite.credential&&!initialSite.referrer);
      const active=await until(async()=>{
        const current=await geom();
        if(current)record.lastActivation=current;
        return current&&(mode==='before'||(current.rect[2]>251
          &&current.rect.every((v,i)=>close(v,current.clip[i]))))&&current;
      },'visible site at settled activation pose',12000);
      record.active={...active,zoom:await zoom(),png:await shot('01-active')};
      assert.deepEqual(active.doc,[1000,420]);
      assert(active.opaque&&active.isolated);
      if(mode==='before') {
        assert(close(active.rect[2],250));
        assert.equal(record.active.zoom,'25%');
      } else {
        assert(active.rect.every((v,i)=>close(v,active.clip[i])),'entire Browser view fits without clipping');
        assert(active.rect[2]<=1000.07);
        assert(name==='wide'?close(active.rect[2],1000):active.rect[2]<999);
      }
      await b.js(`globalThis.r148Frame=document.querySelector('[data-op-live-browser] iframe'); true`);
      const inPage=async(x,y)=>{
        const {rect:[l,t,width,height],doc:[sw,sh]}=await geom();
        await b.click([l+x*width/sw,t+y*height/sh]);
      };
      // Create real transient state before asking the editor to move the iframe.
      await inPage(98,80);
      await inPage(100,132);
      await b.cdp('Input.insertText',{text:'R148-live'});
      if(mode==='candidate') {
        // Deliberately push the right edge past the unobscured part of the
        // canvas. A middle drag starts in the canvas outside the live page.
        const delta=Math.ceil(w-(active.rect[0]+active.rect[2])+66);
        assert(positive(delta)&&delta<w-130);
        const p=[91,h-100],q=[p[0]+delta,p[1]];
        await b.down(p,{button:'middle',buttons:4});
        await b.move(q,{button:'middle',buttons:4});
        await b.up(q,{button:'middle'});
        const displaced=await until(async()=>{
          const v=await geom();
          return v?.clip[2]<v?.rect[2]-20&&v;
        },'panned layer clipped by the same editor edge');
        assert(displaced.same);
        assert(close(displaced.rect[2],active.rect[2]));
        const right=displaced.clip[0]+displaced.clip[2];
        const loads=initialLoads();
        await control('Exit to design');
        await control('Resume browsing');
        const adjusted=await until(async()=>{
          const v=await geom();
          return v?.same&&close(v.rect[0]+v.rect[2],right)&&v;
        },'resume pans to the nearest fully visible pose');
        record.nearestTranslation={displaced,adjusted,png:await shot('02-resumed')};
        const [,top,,height]=displaced.rect;
        const [,clipTop,,clipHeight]=displaced.clip;
        const minimalTop=clipTop>top+.07 ? clipTop
          : clipTop+clipHeight<top+height-.07 ? clipTop+clipHeight-height : top;
        assert(close(adjusted.rect[1],minimalTop),JSON.stringify(record.nearestTranslation));
        assert(close(adjusted.clip[2],adjusted.rect[2]));
        assert.equal(initialLoads(),loads,'resume must not reload the embedded page');
      }
      const begin=siteEvents.length;
      await inPage(98,188);
      const navigation=await until(()=>siteEvents.slice(begin).find(x=>x.path==='/receipt.html'
        &&x.query==='?label=R148-live&taps=1'),'trusted form submits retained state after the camera handoff');
      assert(!navigation.credential);
      record.receipt=navigation;
      record.receiptPng=await shot('03-site-receipt');
      await control('Exit to design');
      assert.equal(await b.js('document.activeElement?.id'),'op');
      assert.deepEqual(await doc(),initial);
      assert.equal(await hashFile(file),fileSha,'camera gestures never write the bound file');

      if(mode==='candidate') {
        const [root,settings,child,open]=[71003,71256,71290,71294];
        await b.click([w-140,h-100],{button:'right'});
        await find(root);
        await b.key('End');
        await until(()=>b.js(`Number(document.activeElement?.dataset.opA11yId)===${settings}`),'Settings submenu focus');
        await b.key('ArrowRight');
        await find(child);
        await b.key('End');
        await until(()=>b.js(`Number(document.activeElement?.dataset.opA11yId)===${open}`),'System settings action focused');
        await b.key('Enter');
        await until(async()=>!(await lookup(root)),'context menu closed');
        await delay(230);
        for(let i=0;i<5;i++)await b.key('Tab');
        record.settingsPng=await shot('04-browser-preference');
        await b.key('Enter');
        await until(async()=>await preference(b)===false,'browser camera preference committed');
        await b.key('Escape');
        // Reopening the editor in the same profile must read the actual
        // persisted choice, not retain an in-memory test-only flag.
        const from=b.events.length;
        await b.cdp('Page.reload',{ignoreCache:true});
        await until(()=>b.events.slice(from).some(e=>e.method==='Page.loadEventFired'),'editor reload');
        await prepare();
        assert.equal(await preference(b),false);
        await control('Browse');
        const unchanged=await until(geom,'new session at the original 25% pose');
        assert(close(unchanged.rect[2],250));
        assert.equal(await zoom(),'25%');
        assert(!unchanged.same,'reload uses a new iframe');
        record.disabled={...unchanged,zoom:await zoom(),png:await shot('05-disabled')};
        await control('Exit to design');
        assert.deepEqual(await doc(),initial);
        assert.equal(await hashFile(file),fileSha);
      }
      record.input=await b.js('r148Clicks');
      assert(record.input.includes('Browse')&&record.input.includes('Exit to design'));
      assert(network.result().delivered.every(([,origin])=>[base,siteOrigin].includes(origin)));
      record.fileUnchanged=true;
    }),source);
    console.log(`PASS ${mode} ${name}: Browser camera, actual iframe input and preserved .op`);
  }
} finally {
  await new Promise(done=>site.close(done));
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
}
