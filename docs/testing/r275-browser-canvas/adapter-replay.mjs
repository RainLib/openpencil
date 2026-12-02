// Actual Chromium and the production JS controller, with a stub host.
// This does not exercise the Rust authoring/camera/selection path.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {sha} from '../r137-linear-box/model.mjs';
import {browserSite, routes} from './site-fixture.mjs';

const [out] = process.argv.slice(2);
assert.ok(out, 'Usage: node adapter-replay.mjs NEW_OUT');
await mkdir(out);
const js = await readFile(new URL('../../../crates/op-host-web/src/live_browser_overlay.js', import.meta.url));
const mask = await readFile(new URL('../../../crates/op-host-web/src/live_browser_mask.js', import.meta.url));
const site = await browserSite();
const editor = createServer((req, res) => {
  if (req.url === '/overlay.js') return res.writeHead(200, {'Content-Type':'text/javascript'}).end(js);
  if (req.url === '/mask.js') return res.writeHead(200, {'Content-Type':'text/javascript'}).end(mask);
  if (req.url !== '/') return res.writeHead(404).end();
  return res.writeHead(200, {'Content-Type':'text/html'}).end(`<!doctype html>
    <meta charset="utf-8"><style>canvas{position:fixed;inset:0;width:100%;height:100%;background:#e9eef7}</style>
    <canvas id="op" tabindex="0"></canvas><script type="module">
    import {createLiveBrowserOverlay,syncLiveBrowserOverlay} from '/overlay.js';
    import {installCanvasBrowserClip} from '/mask.js';
    const overlay=createLiveBrowserOverlay(document.querySelector('canvas'),(_key,command)=>{
      if (command==='expand') overlay.browse();
      return '';
    },location.origin);
    installCanvasBrowserClip(overlay);
    overlay.canvas.addEventListener('dblclick',() => overlay.present());
    window.update=(view=null,sidebarRequest=null,retained=null,scope='document:1:')=>syncLiveBrowserOverlay(
      overlay,JSON.stringify({view,retained,sidebarRequest,scope,sidebarAllowed:true,covered:false}));
    </script>`);
});
editor.listen(0,'127.0.0.1');
await once(editor,'listening');
const editorOrigin = 'http://127.0.0.1:' + editor.address().port;
const report = {scope:'production overlay JS with stub host, not editor authoring', overlaySha256:sha(js), lanes:{}};

try {
  for (const [name, width, height] of [['wide',1298,900],['narrow',760,760]]) {
    const firstEvent = site.events.length;
    await withChrome(async b => {
      await b.size(width,height,1);
      await b.cdp('Log.enable');
      const version = await b.cdp('Browser.getVersion');
      report.browser = version.product;
      const gate = await guardNetwork(b,(url,method) => method === 'GET' && (
        url.origin === editorOrigin && ['/', '/overlay.js', '/mask.js'].includes(url.pathname)
        || url.origin === site.origin && routes.has(url.pathname)));
      await b.cdp('Page.navigate',{url:editorOrigin+'/'});
      await until(()=>b.js("typeof window.update==='function'"),'actual overlay');
      const root = '[data-op-live-browser]';
      const sync = (view,req,retained,scope) => b.js(`update(${JSON.stringify(view)},${JSON.stringify(req ?? null)},${JSON.stringify(retained ?? null)},${JSON.stringify(scope)})`);
      const dom = selector => b.js(`(() => Array.from(document.querySelectorAll(${JSON.stringify(selector)}))
        .map(e=>e.getBoundingClientRect().toJSON()).find(r=>r.width>0&&r.height>0))()`);
      const press = async selector => {
        const rect = await until(()=>dom(selector),selector);
        return b.click([rect.left + rect.width / 2, rect.top + rect.height / 2]);
      };
      const frame = () => b.js(`(() => {
        const f=document.querySelector('${root} iframe');
        if(!f||f.parentElement.hidden)return null;
        const {left,top,width,height}=f.getBoundingClientRect();
        return {left,top,width,height,doc:[f.offsetWidth,f.offsetHeight],src:f.getAttribute('src'),
          same:f===window.leasedFrame,opaque:f.contentDocument===null&&f.credentialless,
          modal:f.closest('dialog').matches(':modal'),inert:f.parentElement.inert,pointer:f.style.pointerEvents};
      })()`);
      await sync(null,'toggle');
      assert.equal(await b.js(`document.activeElement.getAttribute('aria-label')`),'Browser sidebar address');
      assert.equal(await b.js(`document.querySelector('${root}').matches(':modal')`),false);
      assert.equal(site.events.length,firstEvent);
      await b.key('Escape');
      assert.equal(await b.js("document.activeElement.id"),'op');

      const rect = {left:68,top:142,width:Math.min(720,width-124),height:400};
      const pagePoint = (f,x,y) => [f.left+x*f.width/f.doc[0], f.top+y*f.height/f.doc[1]];
      const sample = () => b.js(`new Promise(resolve=>{
        const frame=document.querySelector('${root} iframe').contentWindow;
        const id=crypto.randomUUID(), receive=e=>{
          if(e.source===frame&&e.data?.id===id){removeEventListener('message',receive);resolve(e.data)}
        };
        addEventListener('message',receive);frame.postMessage({type:'r275:inspect',id},'*');
      })`);
      const view = {key:'document:1:0:browser',url:site.origin+'/desk.html',authored:true,
        authorable:true,configured:true,rect,clip:rect,documentWidth:720,documentHeight:450,
        logicalWidth:width,logicalHeight:height,toolbarTopLimit:65,pageZoom:1,device:null,
        moveHandle:{left:rect.left+rect.width/2-18,top:rect.top+rect.height/2-18,width:36,height:36}};
      await sync(view);
      assert.equal(site.events.length,firstEvent,'cold slot does not fetch until activated');
      await press(root+' [data-browser-activate]');
      await until(() => site.events.slice(firstEvent).some(e=>e.path==='/desk.html'),'direct layer activation made GET');
      const initial = await until(frame,'inline frame');
      await delay(180);
      const cutouts = [[rect.left+2,rect.top+70,36,120,18], [rect.left+11,rect.top+130,50,30,12]];
      await sync({...view,cutouts});
      const hits = await b.js(`[[14,12],[14,95],[24,145],[3,71],[14,250]].map(([x,y]) =>
        document.elementFromPoint(${rect.left}+x,${rect.top}+y)?.tagName)`);
      assert.deepEqual(hits,['IFRAME','CANVAS','CANVAS','IFRAME','IFRAME'],
        'only floating chrome captures hits, including overlapping controls and rounded corners');
      await writeFile(join(out,name+'-floating-chrome.json'),JSON.stringify({rect,cutouts,hits},null,2));
      await sync(view);
      await b.js(`window.leasedFrame=document.querySelector('${root} iframe'); true`);
      assert.equal(initial.inert,false);
      assert.equal(await b.js(`document.activeElement.ariaLabel`),'Exit to design');
      await b.key('Escape');
      const passive = await until(frame,'visible passive frame after Escape');
      assert(passive.same && passive.inert && passive.pointer==='none');
      assert.deepEqual([passive.left,passive.top,passive.width,passive.height],
        [initial.left,initial.top,initial.width,initial.height]);
      assert(await dom(root+' [data-browser-move-handle]'));
      assert.equal(await b.js(`document.elementFromPoint(${rect.left+rect.width/2},${rect.top+rect.height/2}).id`),'op');
      const [tapX,tapY] = pagePoint(passive,58,70);
      for (const count of [1,2]) {
        for (const type of ['mousePressed','mouseReleased']) {
          await b.cdp('Input.dispatchMouseEvent',{type,x:tapX,y:tapY,button:'left',clickCount:count});
          if (count === 1 || type === 'mousePressed') assert((await frame()).inert);
        }
      }
      assert((await frame()).modal,'the second release starts Browser Present');
      assert.equal((await sample()).taps,0,'none of the four entry events reached the button');
      await b.key('Escape');
      assert((await frame()).inert);
      const dragFrames = [];
      for (const [label,dx,dy,dw,dh] of [
        ['before',0,0,720,450], ['move-mid',25,16,720,450],
        ['move-end',54,32,720,450], ['resize-mid',54,32,632,430], ['resize-end',54,32,540,405],
      ]) {
        const moved={left:rect.left+dx,top:rect.top+dy,width:dw*rect.width/720,height:dh*rect.height/450};
        const handle={left:moved.left+(moved.width-36)/2,top:moved.top+(moved.height-36)/2,width:36,height:36};
        await sync({...view,rect:moved,clip:moved,documentWidth:dw,documentHeight:dh,moveHandle:handle});
        await b.stable();
        const measured=await frame(), page=await sample();
        assert(measured.same&&measured.inert);
        assert.deepEqual(page.viewport,[dw,dh]);
        assert.equal(page.labelTop,dw<=600?215:80);
        assert(Math.abs(measured.left-moved.left)<0.1&&Math.abs(measured.top-moved.top)<0.1);
        dragFrames.push({label,left:measured.left,top:measured.top,width:measured.width,height:measured.height,
          cssViewport:page.viewport,webLayoutLabelTop:page.labelTop,guestTaps:page.taps});
        if(name==='wide') await writeFile(join(out,'guest-'+label+'.png'),Buffer.from(await b.shot(),'base64'));
      }
      await writeFile(join(out,name+'-drag-frames.json'),JSON.stringify(dragFrames,null,2));
      await sync(view);
      await sync(null);
      assert.equal(await frame(),null,'another design page hides the Browser');
      assert(await b.js(`document.querySelector('${root} iframe')===window.leasedFrame`));
      await sync(null,null,view);
      const returned = await until(frame,'returning to the design page restores the passive guest');
      assert(returned.same && returned.inert);
      await sync(null,null,view);
      assert((await frame()).inert,'the visible last slot remains passive when deselected');
      await sync(null,null,{...view,clip:null});
      assert.equal(await frame(),null,'clipped guest is not visible or focusable');
      await sync(view,null,view);
      await press(root+' button[data-browser-activate]');
      assert((await frame()).same);
      const device = root+' select[aria-label="Browser preview device"]';
      await b.js(`(()=>{const menu=document.querySelector('${device}');menu.value='1';menu.dispatchEvent(new Event('change'));return true})()`);
      await sync({...view,device:[390,844],documentWidth:390,documentHeight:844});
      assert.deepEqual((await frame()).doc,[390,844]);
      await sync({...view,device:[390,844],documentWidth:457,documentHeight:844});
      assert.deepEqual((await frame()).doc,[457,844]);
      const resizedDevice = await until(async()=>{
        const page=await sample();return page.viewport[0]===457&&page;
      },'the website processes its fixed-preset frame resize');
      assert.deepEqual(resizedDevice.viewport,[457,844]);
      await b.js(`(()=>{const menu=document.querySelector('${device}');menu.value='0';menu.dispatchEvent(new Event('change'));return true})()`);
      await sync(view);
      // Wait for the out-of-process frame's input surface to settle after
      // changing its size twice. getBoundingClientRect updates synchronously.
      await delay(180);
      const restored = await frame();
      await b.click(pagePoint(restored,58,70));
      await b.click(pagePoint(restored,70,119));
      await b.cdp('Input.insertText',{text:'R275-'+name});
      const [x,y] = pagePoint(restored,170,215);
      await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:250});
      await b.stable();

      await sync({...view,cutouts});
      assert.notEqual(await b.js(`getComputedStyle(document.querySelector('${root}')).clipPath`),'none');
      await sync({...view,cutouts},'show');
      const sidebar = await until(frame,'layer iframe sidebar');
      assert(sidebar.same && !sidebar.modal && sidebar.opaque);
      assert.equal(await b.js(`getComputedStyle(document.querySelector('${root}')).clipPath`),'none');
      assert(sidebar.left>rect.left);
      assert.equal(await b.js(`document.activeElement.getAttribute('aria-label')`),'Browser sidebar address');
      await sync({...view,cutouts,presentationRequested:true});
      const present = await until(frame,'same iframe in Present');
      assert(present.same && present.modal && present.opaque);
      assert.equal(await b.js(`getComputedStyle(document.querySelector('${root}')).clipPath`),'none');
      assert.equal(present.width,width);
      await b.stable();
      await b.click(pagePoint(present,65,167));
      const receipt = await until(
        ()=>site.events.slice(firstEvent).find(e=>e.path==='/receipt.html'),'same page state via form receipt',
      ).catch(async error => {
        await writeFile(join(out,name+'-failure.png'),Buffer.from(await b.shot(),'base64'));
        throw new Error(error.message+' '+JSON.stringify({initial,sidebar,present,events:site.events.slice(firstEvent)}));
      });
      const params = new URLSearchParams(receipt.query);
      assert.equal(params.get('label'),'R275-'+name);
      assert.equal(params.get('taps'),'1','the re-entry double-click must not press the button under the pointer');
      assert(Number(params.get('scroll')) > 0,'scroll survived both surface changes');
      assert(!receipt.referrer && !receipt.cookie);
      const exit = await b.js(`Array.from(document.querySelectorAll('${root} button'))
        .find(e=>e.textContent==='Exit to design').getBoundingClientRect().toJSON()`);
      await b.click([exit.left+exit.width/2, exit.top+exit.height/2]);
      await press(root+' button[data-browser-activate]');
      const resumed = await until(frame,'same inline frame resumed');
      assert(resumed.same && !resumed.modal);
      assert.equal(site.events.slice(firstEvent).filter(e=>e.path==='/desk.html').length,1);
      await sync(null);
      await sync(null,null,null,'document:2:');
      assert(await b.js(`!document.querySelector('${root} iframe')`),'a new document tab cannot retain the previous guest');

      const blockedSource=site.origin+'/denied.html';
      const refusalFrom=b.events.length;
      await sync({...view,key:'document:2:0:refused',url:blockedSource},null,null,'document:2:');
      await press(root+' button[data-browser-activate]');
      await until(()=>site.events.slice(firstEvent).some(e=>e.path==='/denied.html'),'site denial response');
      const refusal=await until(()=>b.events.slice(refusalFrom).find(event=>
        event.method==='Page.frameNavigated' && event.params.frame.unreachableUrl===blockedSource
        || event.method==='Log.entryAdded' && /frame-ancestors|X-Frame-Options/.test(event.params.entry.text)
      ),'the browser enforces the fixture’s embedding policy');

      const secure = gate.result();
      assert(secure.delivered.every(([,origin])=>[editorOrigin,site.origin].includes(origin)));
      report.lanes[name] = {window:[width,height],initial,passive,sidebar,present,resumed,receipt,
        deskRequests:1,presentOnSecondRelease:true,entryPointerEvents:4,guestTapsAfterEntry:0,guestTapsIncludingOneDeliberateClick:1,
        fixedPresetResizedViewport:resizedDevice.viewport,restoredAfterPageSwitch:true,oldGuestReleasedOnNewDocument:true,
        focusedBlankAddress:true,canvasFocusAfterClose:true,embeddingRefusal:refusal.method};
    });
  }
  await writeFile(join(out,'adapter-receipt.json'),JSON.stringify(report,null,2)+'\n');
} finally {
  editor.close();
  site.close();
}
