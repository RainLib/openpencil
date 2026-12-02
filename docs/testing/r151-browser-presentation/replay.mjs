// Drive the real palette, canvas Browser and modal on a separately served site.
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
await mkdir(out,{recursive:true});

const desk=`<!doctype html><meta charset="utf-8"><title>Presentation desk</title>
<style>body{margin:0;color:#193146;background:#f3ecdc;font:20px system-ui}h1{margin:14px 36px;font-size:26px}
button,input{position:absolute;font:inherit;box-sizing:border-box;height:38px}
#count{left:40px;top:60px;width:140px}#label{left:40px;top:114px;width:230px}
#send{left:40px;top:168px;width:165px}</style>
<h1>Browser presentation desk</h1><form action="/receipt.html" method="get">
<button type="button" id="count">Count 0</button>
<input id="label" name="label" aria-label="Receipt label" autocomplete="off">
<input id="taps" type="hidden" name="taps" value="0">
<button id="send">Open receipt</button></form><script>
count.onclick=()=>{taps.value=Number(taps.value)+1;count.textContent='Count '+taps.value;};
</script>`;
const routes=new Set(['/index.html','/receipt.html','/edition.html']);
const siteEvents=[];
const site=createServer((req,res)=>{
  const u=new URL(req.url,'http://127.0.0.1');
  if(req.method!=='GET'||!routes.has(u.pathname)){res.writeHead(404).end();return;}
  siteEvents.push({path:u.pathname,query:u.search,cookie:Boolean(req.headers.cookie),
    referrer:Boolean(req.headers.referer)});
  const body=u.pathname==='/index.html'?desk:u.pathname==='/receipt.html'
    ?'<!doctype html><title>Receipt</title><body style="background:#bee7cc"><h1>Receipt received</h1>'
    :'<!doctype html><title>Second address</title><body style="background:#a2cbee"><h1 id="top">Second address</h1>';
  res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'}).end(body);
});
site.listen(0,'127.0.0.1');
await once(site,'listening');
const origin='http://127.0.0.1:'+site.address().port;
const start=origin+'/index.html';
const second=origin+'/edition.html?from=toolbar#top';
const fixture=JSON.parse(await readFile(new URL('../../../tools/r13-browser-host/browser.op',import.meta.url)));
Object.assign(fixture.children[0],{x:80,y:110,width:1000,height:420});
fixture.children[0].children[0].explain=start;
const source=join(out,'configured.op');
await writeFile(source,JSON.stringify(fixture,null,2)+'\n');
const fileSha=await hashFile(source);
const report={mode,wasm,daemon:await hashFile(daemon),fileSha,lanes:{}};

function state() {
  const root=document.querySelector('[data-op-live-browser]');
  const f=root?.querySelector('iframe'), clip=f?.parentElement;
  const box=e=>e?.getBoundingClientRect().toJSON();
  return {visible:Boolean(clip&&!clip.hidden),inert:clip?.inert,
    modal:root?.matches(':modal')??false,rootHidden:root?.hidden,
    rect:box(f),clip:box(clip),stage:box(document.querySelector('canvas#op')),
    width:f?.offsetWidth,height:f?.offsetHeight,same:Boolean(f&&f===window.r151Frame),
    opaque:Boolean(f&&f.contentDocument===null&&f.getAttribute('sandbox')==='allow-scripts allow-forms'),
    isolated:f?.credentialless,source:f?.getAttribute('src'),focus:document.activeElement?.id,
    frameHasFocus:document.activeElement===f,toolbar:root?.querySelector('[role="group"]')?.ariaLabel};
}
const close=(a,b)=>Math.abs(a-b)<.1;

try {
  for(const [name,view] of [['wide',[1298,900,2]],['narrow',[760,760,2]]]) {
    if(lane!=='both'&&name!==lane)continue;
    const r=report.lanes[name]={view};
    const folder=join(out,name);
    await mkdir(folder,{recursive:true});
    const range=siteEvents.length;
    await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
      const [w,h]=view;
      const delivered=localBoot(base);
      const network=await guardNetwork(b,(u,m)=>delivered(u,m)||
        m==='GET'&&u.origin===origin&&routes.has(u.pathname));
      await b.size(...view);
      await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
      await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
      await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
      const wasmUrl=base+'/pkg/op_host_web_bg.wasm';
      await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===wasmUrl&&e.params.response.status===200),'served exact Wasm',15000);
      assert.equal(sha(Buffer.from(await (await fetch(wasmUrl)).arrayBuffer())),wasm);
      const module=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url.startsWith(base+'/pkg/')
        &&e.params.response.url.endsWith('/live_browser_overlay.js')&&e.params.response.status===200),
      'actual packaged Browser module',10000);
      r.overlaySha256=sha(Buffer.from(await (await fetch(module.params.response.url)).arrayBuffer()));
      const rows=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
        id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
        box:e.dataset.opBounds?.split(',').map(Number)
      })).filter(n=>n.box?.length===4&&n.box[2]>n.box[0]&&n.box[3]>n.box[1])`);
      const lookup=async(label,role)=>(await rows()).find(n=>
        (n.id===label||n.name===label)&&(!role||n.role===role));
      const find=(label,role)=>until(()=>lookup(label,role),String(label),9000);
      const point=([l,t,r,b])=>[(l+r)/2,(t+b)/2];
      const click=async (label,role)=>b.click(point((await find(label,role)).box));
      const dom=selector=>b.js(`(() => {const e=document.querySelector(${JSON.stringify(selector)});
        return e?e.getBoundingClientRect().toJSON():null;})()`);
      const center=(r)=>[r.x+r.width/2,r.y+r.height/2];
      const byButton=label=>until(()=>b.js(`(() => {
        const e=[...document.querySelectorAll('[data-op-live-browser] button')]
          .find(e=>e.textContent===${JSON.stringify(label)}&&!e.disabled);
        const r=e?.getBoundingClientRect();return r?.width>0?r.toJSON():null;
      })()`),label,9000);
      const command=label=>byButton(label).then(box=>b.click(center(box)));
      const frame=()=>b.js(`(${state})()`);
      const doc=async()=>(await get(base,'/api/mcp/document')).document;
      const selected=async()=>((await get(base,'/api/mcp/selection')).selectedIds??[]).join(',');
      const zoom=async()=>(await find(43510)).name;
      const mod=await b.js('navigator.platform.includes("Mac")?4:2');
      const loads=(path)=>siteEvents.slice(range).filter(e=>e.path===path);
      const waitLoad=(path,n=0)=>until(()=>loads(path).length>n&&loads(path).at(-1),path,12000);
      const focusCanvas=()=>until(()=>b.js("document.activeElement?.id==='op'"),'focus returned to canvas');
      const shot=async label=>{
        await b.stable();
        const bytes=Buffer.from(await b.shot(),'base64');
        await writeFile(join(folder,label+'.png'),bytes);
        return sha(bytes);
      };
      const selectSlot=async()=>{
        await find(4000);
        if(!(await lookup(1000))) {
          if(!(await lookup(1011)))await click(3010);
          await click(1011);
        }
        await click('Web preview slot','treeitem');
        await until(async()=>await selected()==='browser-slot','Browser slot selected');
      };
      const filteredPalette=async()=>{
        await b.key('p','KeyP',mod);
        await until(()=>b.js("document.activeElement?.id==='op-ime-input'"),'real palette IME');
        await b.cdp('Input.insertText',{text:'Present browser'});
        await delay(230);
        await b.stable();
      };
      const launch=async pointer=>{
        await filteredPalette();
        await find('Present browser','option');
        if(pointer)await click('Present browser','option');
        else await b.key('Enter');
        const stage=await until(async()=>{
          const view=await frame();
          return view.modal&&view.visible&&view;
        },'native modal Browser stage',12000);
        assert(stage.clip.top>0&&close(stage.clip.bottom,h));
        assert(close(stage.clip.left,0)&&close(stage.clip.width,w));
        assert(close(stage.width,w)&&close(stage.height,stage.clip.height));
        assert(stage.opaque&&stage.isolated,'unchanged opaque credentialless policy');
        return stage;
      };
      const siteAt=async(x,y)=>{
        const f=await frame();
        assert(f.visible);
        await b.click([f.rect.left+x*f.rect.width/f.width,f.rect.top+y*f.rect.height/f.height]);
      };
      const address=async (url,keyboard=false)=>{
        const selector='input[aria-label="Presentation address"]';
        const box=await until(()=>dom(selector),'actual address field');
        await b.click(center(box));
        const key={key:'a',code:'KeyA',modifiers:mod,windowsVirtualKeyCode:65};
        await b.cdp('Input.dispatchKeyEvent',{type:'keyDown',commands:['SelectAll'],...key});
        await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',...key});
        await b.cdp('Input.insertText',{text:url});
        const field=await b.js(`(() => {
          const e=document.querySelector(${JSON.stringify(selector)});
          return {focus:document.activeElement===e,value:e?.value,valid:e?.validity.valid};
        })()`);
        assert.deepEqual(field,{focus:true,value:url,valid:true},'trusted edit replaces the presentation address');
        if(keyboard) {
          const enter={key:'Enter',code:'Enter',windowsVirtualKeyCode:13};
          await b.cdp('Input.dispatchKeyEvent',{type:'keyDown',text:'\r',...enter});
          await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',...enter});
        } else await command('Go');
      };
      const before=await doc();
      await selectSlot();
      assert.equal(siteEvents.length,range,'configured URL did not auto-load');

      if(mode==='before') {
        await filteredPalette();
        assert.equal(await lookup('Present browser','option'),undefined);
        r.before={paletteEntry:false,noSiteRequest:siteEvents.length===range,png:await shot('before-palette')};
        await b.key('Escape');
        assert.deepEqual(await doc(),before);
        return;
      }

      if(await lookup(2000))await click(2010);
      if((await find(4000)).box[0]>0)await click(3010);
      await delay(350);
      await command('Browse');
      const initial=await waitLoad('/index.html');
      assert(!initial.cookie&&!initial.referrer);
      await until(async()=>(await frame()).visible,'real inline frame');
      await delay(200);
      await b.js("window.r151Frame=document.querySelector('[data-op-live-browser] iframe')");
      await siteAt(82,82);
      await siteAt(117,132);
      await b.cdp('Input.insertText',{text:'R151-inline'});
      const initialCount=loads('/index.html').length;
      await command('Exit to design');
      await focusCanvas();
      const designToolbar='[aria-label="Browser layer controls"]';
      const originalPose={zoom:await zoom(),toolbar:await dom(designToolbar)};
      const stage=await launch(false);
      assert(stage.same&&loads('/index.html').length===initialCount,'Present must retain the opaque iframe');
      r.presented={...stage,png:await shot('01-presented')};

      await siteAt(124,132);
      assert((await frame()).frameHasFocus);
      await b.key('Escape');
      assert((await frame()).modal,'opaque page Escape is not editor-owned');
      await siteAt(126,187);
      const originalInput=await waitLoad('/receipt.html');
      assert.equal(originalInput.query,'?label=R151-inline&taps=1');
      r.actualSiteReceipt=originalInput;
      r.receiptPng=await shot('02-site-receipt');

      const outsideCount=siteEvents.length;
      await address(base+'/not-an-embedded-address');
      await until(()=>b.js("document.querySelector('[data-op-live-browser] [role=status]')?.textContent.includes('outside this editor')"),
        'same-origin address refused in the real toolbar');
      assert.equal(siteEvents.length,outsideCount);
      assert.equal((await frame()).source,start);
      await address(second,true);
      assert.equal((await waitLoad('/edition.html')).query,'?from=toolbar');
      const firstEditCount=loads('/edition.html').length;
      assert((await frame()).same);
      await command('Back');
      await waitLoad('/index.html',initialCount);
      await command('Forward');
      await waitLoad('/edition.html',firstEditCount);
      const forwardCount=loads('/edition.html').length;
      await command('Reload');
      await waitLoad('/edition.html',forwardCount);
      await until(async()=>(await frame()).source===second,'reload restores the entered URL fragment');
      r.toolbarHistory={siteRequests:siteEvents.slice(range),sameIframe:(await frame()).same};

      const addressBox=await dom('input[aria-label="Presentation address"]');
      await b.click(center(addressBox));
      await b.key('Escape');
      await until(async()=>!(await frame()).modal,'Escape closes the real toolbar stage');
      await focusCanvas();
      assert.equal(await selected(),'browser-slot');
      assert.equal(await zoom(),originalPose.zoom);
      const hidden=await frame();
      assert(hidden.same&&!hidden.visible&&hidden.inert);
      assert((await byButton('Resume browsing')).width>0);
      const toolbar=await dom(designToolbar);
      for(const key of ['x','y','width','height'])assert(close(toolbar[key],originalPose.toolbar[key]),
        'ordinary Canvas toolbar returned to its original pose');
      r.exit={zoom:await zoom(),selection:await selected(),sameIframe:hidden.same,focus:hidden.focus,
        toolbarUnchanged:true};
      r.returnPng=await shot('03-returned');

      // A live, unloaded source can also be presented at a zoom where the
      // on-canvas overlay cannot fit. Visible pointer Exit covers the second
      // command path without pretending to capture opaque-page keystrokes.
      await command('End session');
      await b.key('0','Digit0',mod);
      for(let i=0;i<3;i++)await b.key('-','Minus',mod);
      await until(async()=>(await frame()).rootHidden,'inline overlay unavailable at 12.5%');
      const small=await zoom();
      assert(['12%','13%'].includes(small),small);
      const newLoads=loads('/index.html').length;
      const fromHidden=await launch(true);
      await waitLoad('/index.html',newLoads);
      assert(!fromHidden.same,'End session is the explicit teardown path');
      await command('Exit to design');
      await focusCanvas();
      assert.equal(await zoom(),small);
      assert.equal(await selected(),'browser-slot');
      r.offscreen={zoom:small,pointerExit:true,selection:await selected()};
      assert.deepEqual(await doc(),before,'no authored URL, selection action, or camera write');
      assert.equal(await hashFile(file),fileSha);
      assert(!network.result().delivered.some(([m,_,p])=>m==='POST'&&p==='/api/mcp/document'));
      r.fileUnchanged=true;
    }),source);
    console.log('PASS',mode,name,'Browser presentation');
  }
} catch(error) {
  report.failure=error.message;
  throw error;
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
  site.close();
}
