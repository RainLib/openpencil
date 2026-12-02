// Exercise the actual staged editor with pointer/keyboard input, no seeded
// Browser markers, no external services, and a disposable bound .op file.
import assert from 'node:assert/strict';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';
import {browserSite, routes} from './site-fixture.mjs';

const [output, pack, server, lane = 'both'] = process.argv.slice(2);
assert(output && pack && server && ['both','wide','narrow'].includes(lane),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER [both|wide|narrow]');
const out = resolve(output), pkg = await realpath(pack), daemon = await realpath(server);
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
const wasm = await hashFile(join(pkg,'op_host_web_bg.wasm'));
await mkdir(out);
const seed = join(out,'blank.op');
await writeFile(seed, JSON.stringify({version:'1.0.0',formatVersion:'1.2',children:[
  {type:'rectangle',id:'anchor',name:'Page anchor',x:0,y:0,width:96,height:96},
]}));
const site = await browserSite();
const report = {wasm, daemon:await hashFile(daemon), lanes:{}};
const roles = '[data-op-a11y-id]';
const browserRoot = '[data-op-live-browser]';
const matchLayer = doc => (doc.pages?.[0]?.children ?? doc.children)
  .find(layer=>layer.role==='openpencil:browser-layer:v1');
const center = ([l,t,r,b]) => [(l+r)/2,(t+b)/2];
const doc = async base => (await get(base,'/api/mcp/document')).document;

async function editor(b,base,width,height) {
  await b.size(width,height,2);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  const permit = localBoot(base);
  const gate = await guardNetwork(b,(u,m)=>permit(u,m) ||
    (u.origin===base && m==='POST' && ['/api/mcp/document','/api/file/save'].includes(u.pathname)) ||
    (u.origin===site.origin && m==='GET' && routes.has(u.pathname)));
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  const wasmUrl = base+'/pkg/op_host_web_bg.wasm';
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived' &&
    e.params.response.url===wasmUrl&&e.params.response.status===200),'candidate Wasm',14000);
  assert.equal(sha(Buffer.from(await (await fetch(wasmUrl)).arrayBuffer())),wasm);
  const module = await until(()=>b.events.find(e=>e.method==='Network.responseReceived' &&
    e.params.response.url.endsWith('/live_browser_overlay.js') &&
    e.params.response.url.startsWith(base+'/pkg/') && e.params.response.status===200),'packaged Browser overlay');
  const overlaySha = sha(Buffer.from(await (await fetch(module.params.response.url)).arrayBuffer()));
  const rows = () => b.js(`[...document.querySelectorAll('${roles}')].map(e=>({
    id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    box:e.dataset.opBounds?.split(',').map(Number)
  })).filter(n=>n.box?.length===4&&n.box[2]>n.box[0]&&n.box[3]>n.box[1])`);
  const lookup = async (id,role) => (await rows()).find(n=>
    (n.id===id||n.name===id)&&(!role||n.role===role));
  const find = (id,role) => until(()=>lookup(id,role),String(id),12000);
  const click = async (id,role) => b.click(center((await find(id,role)).box));
  const findDom = (selector,label) => until(()=>b.js(`(() => {
    const label=${JSON.stringify(label ?? null)};
    return [...document.querySelectorAll(${JSON.stringify(selector)})]
      .filter(e=>label===null||e.textContent===label||e.ariaLabel===label)
      .map(e=>e.getBoundingClientRect().toJSON()).find(r=>r.width>0&&r.height>0)
  })()`),label??selector,12000);
  const domClick = async (selector,label) => {
    const r=await findDom(selector,label);
    return b.click([r.left+r.width/2,r.top+r.height/2]);
  };
  const ime = () => until(()=>b.js("document.activeElement?.id==='op-ime-input'"),'URL/zoom keyboard focus');
  const type = text => b.cdp('Input.insertText',{text});
  const mod = await b.js('navigator.platform.includes("Mac")?4:2');
  const geometry = () => b.js(`(() => {
    const root=document.querySelector('${browserRoot}'), f=root?.querySelector('iframe');
    if(!f||f.parentElement.hidden)return null;
    const box=e=>{const r=e.getBoundingClientRect();return [r.left,r.top,r.width,r.height]};
    return {rect:box(f),clip:box(f.parentElement),viewport:[f.offsetWidth,f.offsetHeight],
      same:f===window.r275Frame, sandbox:f.getAttribute('sandbox'),credentialless:f.credentialless,
      modal:root.matches(':modal'), inert:f.parentElement.inert, toolbar:root.querySelector('[role="group"]').ariaLabel};
  })()`);
  const pageSample = () => b.js(`new Promise(resolve=>{
    const frame=document.querySelector('${browserRoot} iframe')?.contentWindow;
    if(!frame)return resolve(null);
    const id=crypto.randomUUID();
    const receive=event=>{
      if(event.source===frame&&event.data?.type==='r275:sample'&&event.data.id===id)finish(event.data);
    };
    const finish=value=>{removeEventListener('message',receive);clearTimeout(timer);resolve(value)};
    const timer=setTimeout(()=>finish(null),350);
    addEventListener('message',receive);
    frame.postMessage({type:'r275:inspect',id},'*');
  })`);
  const pageScroll = async () => (await pageSample())?.scroll;
  await find(4000);
  return {overlaySha, gate, lookup, find, click, findDom, domClick, ime, type, mod, geometry, pageScroll, pageSample};
}

try {
  for (const [name,w,h] of [['wide',1298,900],['narrow',760,760]]) {
    if (lane!=='both'&&lane!==name) continue;
    const folder=join(out,name);
    await mkdir(folder);
    const saved=join(folder,'saved.op');
    const receipt=report.lanes[name]={window:[w,h]};
    const start=site.events.length;
    await withDaemon(pkg,false,(base,boundFile)=>withChrome(async b=>{
      const {overlaySha,gate,lookup,find,click,findDom,domClick,ime,type,mod,geometry,pageScroll,pageSample}=await editor(b,base,w,h);
      receipt.overlaySha256=overlaySha;
      // Chrome can paint the Untitled shell before the daemon's bound
      // document is installed. Interact only once its witness layer exists.
      if (!await lookup(1000)) {
        if (!await lookup(1011)) await click(3010);
        await click(1011);
      }
      await find('Page anchor','treeitem');
      const shot=async name=>{
        await b.stable();
        const bytes=Buffer.from(await b.shot(),'base64');
        await writeFile(join(folder,name+'.png'),bytes);
        return sha(bytes);
      };
      const props=node=>JSON.parse(node.explain);
      const layer=()=>doc(base).then(matchLayer);
      const waitLayer=(test,label)=>until(async()=>{
        const node=await layer();
        return node&&test(props(node),node)&&node;
      },label,14000);
      const button=label=>domClick(browserRoot+' button',label);
      assert(!await layer());
      await click(1024);
      await find(1024);
      await until(()=>b.js(`document.activeElement?.getAttribute('aria-label')==='Browser sidebar address'`),'empty Sidebar address focus');
      assert.equal(site.events.length,start);
      assert.equal(await b.js(`document.querySelector('${browserRoot}').matches(':modal')`),false);
      await button('Close sidebar');

      if ((await find(4000)).box[0] > 2) await click(3010);
      const [l,t,r] = (await find(4000)).box;
      await click(71016);
      await b.stable();
      const point=[l+(r-l)*0.28, Math.max(142,t+42)];
      const railState = () => b.js(`(() => {
        const tool=document.querySelector('[data-op-a11y-id="71016"]');
        return {pressed:tool?.getAttribute('aria-pressed'), focused:document.activeElement?.id,
          hit:document.elementFromPoint(${point[0]},${point[1]})?.tagName,
          dialogs:[...document.querySelectorAll('[role="dialog"]')].map(e=>e.ariaLabel)};
      })()`);
      const beforePlace=await railState();
      await b.click(point);
      try {
        await find('Enter a URL','dialog');
        await waitLayer(p=>!p.url,'click inserts a selected, empty Browser');
      } catch (error) {
        const failure={point, beforePlace, afterPlace:await railState(), screenshot:await shot('placement-failed')};
        await writeFile(join(folder,'placement-failed.json'), JSON.stringify(failure,null,2)+'\n');
        throw error;
      }
      await ime();
      await type(site.origin+'/desk.html');
      receipt.prompt=await shot('01-url-prompt');
      await b.key('Enter');
      let created;
      try {
        created=await waitLayer(p=>p.url===site.origin+'/desk.html','Browser tool authors the layer');
      } catch (error) {
        const document=await doc(base);
        await writeFile(join(folder,'commit-failed.json'), JSON.stringify({
          ui:await railState(), document, network:gate.result(), snapshot:await shot('commit-failed'),
        },null,2)+'\n');
        throw error;
      }
      await until(()=>site.events.slice(start).some(e=>e.path==='/desk.html'),'committed URL opens the visible slot');
      assert.equal(created.name,'Browser');
      const firstLive = await until(async()=>{const g=await geometry();return g&&!g.inert&&g;},'new Browser is live');
      await b.key('Escape');
      const firstPassive = await until(async()=>{const g=await geometry();return g?.inert&&g;},'Escape reveals the passive Browser');
      assert.deepEqual(firstPassive.clip,firstLive.clip,'Escape does not move or refit the slot');
      receipt.passive=await shot('01b-passive-browser');

      if(name==='wide') {
        await b.js(`window.r275Frame=document.querySelector('${browserRoot} iframe'); true`);
        const mark=await findDom(browserRoot+' [data-browser-move-handle]');
        const grip=[mark.left+mark.width/2, mark.top+mark.height/2];
        await b.click(grip);
        assert((await geometry()).inert,'clicking the blue move grip does not interact');
        await b.drag(grip,[grip[0]+54,grip[1]+32],{steps:5});
        const moved=await waitLayer((_,node)=>node.x!==created.x||node.y!==created.y,'blue grip moves the authored slot');
        assert((await geometry()).inert,'moving does not interact');
        await b.key('z','KeyZ',mod);
        await waitLayer((_,node)=>node.x===created.x&&node.y===created.y,'one Undo reverts the grip move');
        const [left,top,width,height]=firstPassive.rect;
        const body=[left+58*width/firstPassive.viewport[0],top+70*height/firstPassive.viewport[1]];
        assert.equal((await pageSample()).taps,0);
        await b.click(body);
        assert((await geometry()).inert,'one click selects without activating the Browser');
        await b.click(body);
        const resumed=await until(async()=>{const g=await geometry();return g?.modal&&g;},'body double-click starts Browser Present');
        assert(resumed.same);
        const afterEntry=(await pageSample()).taps;
        assert.equal(afterEntry,0,'the entire double-click belongs to the editor');
        await b.click([resumed.rect[0]+58*resumed.rect[2]/resumed.viewport[0],
          resumed.rect[1]+70*resumed.rect[3]/resumed.viewport[1]]);
        const deliberateTap=await until(async()=>(await pageSample())?.taps===1,'the next click reaches the webpage');
        receipt.bodyEntry={afterEntry,deliberateTap};
        assert.equal(site.events.slice(start).filter(event=>event.path==='/desk.html').length,1);
        await button('Exit to design');
        await until(async()=>(await geometry())?.inert,'same page passive again');
        assert.deepEqual((await geometry()).clip,firstPassive.clip);
        await b.click(body);
        await until(async()=>{const g=await geometry();return g&&!g.modal&&!g.inert},'a single body click browses in place');
        await b.key('Escape');
        await until(async()=>(await geometry())?.inert,'in-place Browse exits to the same slot');
        receipt.grip={from:[created.x,created.y],to:[moved.x,moved.y],restoredSameGuest:true};
      }
      await b.key('z','KeyZ',mod);
      await waitLayer(p=>!p.url,'first Undo clears only the address');
      await b.key('z','KeyZ',mod);
      await until(async()=>!await layer(),'second Undo removes the empty Browser',14000);
      await b.key('z','KeyZ',mod|8);
      await waitLayer(p=>!p.url,'first Redo restores the slot');
      await b.key('z','KeyZ',mod|8);
      assert.equal((await waitLayer(p=>p.url===site.origin+'/desk.html','second Redo restores the source')).id,created.id);

      if (!await lookup(74600) && await lookup(2010)) await click(2010);
      await click(74600);
      await ime();
      await type(site.origin+'/edited.html');
      await b.key('Enter');
      await waitLayer(p=>p.url===site.origin+'/edited.html','focused URL edit committed');
      await click(74601);
      await find('Browser Device','dialog');
      await b.key('ArrowDown');
      await b.key('Enter');
      const phone=await waitLayer(p=>p.deviceId==='phone','keyboard Device choice');
      assert.deepEqual([phone.width,phone.height],[390,844],'the authored layer fits its phone viewport');
      assert.deepEqual([phone.x,phone.y],[created.x,created.y]);
      await click(74602);
      await ime();
      await type('125');
      await b.key('Enter');
      await waitLayer(p=>p.zoom===1.25,'keyboard Zoom edit');
      await b.key('z','KeyZ',mod);
      await waitLayer(p=>p.zoom===undefined&&p.deviceId==='phone','one Undo reverts only Browser zoom');
      await b.key('z','KeyZ',mod|8);
      const zoomedPhone=await waitLayer(p=>p.zoom===1.25,'Redo restores zoom');
      assert.deepEqual([zoomedPhone.width,zoomedPhone.height],[487.5,1055]);
      receipt.inspector=await shot('02-browser-properties');

      // Start low enough for activation to visibly fit in both window sizes.
      await b.key('0','Digit0',mod);
      await b.key('-','Minus',mod);
      await delay(230);
      await domClick(browserRoot+' [data-browser-activate]');
      await until(()=>site.events.slice(start).some(e=>e.path==='/edited.html'),'Browser area click loaded the site');
      const active=await until(geometry,'inline Browser frame');
      await b.js(`window.r275Frame=document.querySelector('${browserRoot} iframe'); true`);
      assert.deepEqual(active.viewport,[390,844]);
      assert(active.credentialless && active.sandbox==='allow-scripts allow-forms');
      const fit=active.clip[2]/zoomedPhone.width;
      assert(fit<=1.001 && fit>0.2 && (name==='wide' || fit<0.999));
      const pagePoint=(g,x,y)=>[g.rect[0]+x*g.rect[2]/g.viewport[0],g.rect[1]+y*g.rect[3]/g.viewport[1]];
      await delay(180);
      await b.click(pagePoint(active,60,70));
      await b.click(pagePoint(active,72,117));
      await type('R275-'+name);
      const [x,y]=pagePoint(active,138,210);
      await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:250});
      const scroll = receipt.scroll = await until(pageScroll,'wheel scroll reaches the inline page');
      await b.stable();
      receipt.inline={...active,canvasFit:fit,png:await shot('03-inline')};

      if(name==='wide') {
        await click(74603);
      } else {
        await button('Exit to design');
        await b.key('Enter','Enter',8);
      }
      const side=await until(async()=>{
        const g=await geometry();
        return g?.toolbar==='Browser sidebar controls'&&g;
      },'selected layer sidebar');
      assert(side.same&&!side.modal);
      assert.equal(await pageScroll(),scroll,'sidebar preserves the inline scroll position');
      receipt.sidebar={...side,png:await shot('04-sidebar')};
      await click(1021);
      const exit = await find('Exit preview', 'button');
      await until(() => b.js(`(() => {
        const root=document.querySelector('${browserRoot}');
        return root?.hidden && root.querySelector('iframe') === window.r275Frame;
      })()`), 'ordinary Play hides, but does not reload, the dock');
      assert(!(await lookup('div', 'button')), 'no raw authored layer names in Play chrome');
      receipt.playOverDock = await shot('04b-play-over-dock');
      await b.click(center(exit.box));
      await until(async()=>{
        const g=await geometry();
        return g?.same && g.toolbar==='Browser sidebar controls';
      },'exiting ordinary Play restores the same docked iframe');
      assert.equal(await pageScroll(),scroll,'ordinary Play preserves the docked scroll position');
      await button('Close sidebar');
      await b.key('p','KeyP',mod);
      await ime();
      await type('Present browser');
      await find('Present browser','option');
      await b.key('Enter');
      const stage=await until(async()=>{
        const g=await geometry();
        return g?.modal&&g;
      },'real Present browser command');
      assert(stage.same);
      assert.equal(await pageScroll(),scroll,'Present preserves the inline scroll position');
      await b.stable();
      await b.click(pagePoint(stage,64,166));
      const navigation=await until(()=>site.events.slice(start).find(e=>e.path==='/receipt.html'),'actual retained form receipt');
      const sent=new URLSearchParams(navigation.query);
      assert.equal(sent.get('label'),'R275-'+name);
      assert.equal(sent.get('taps'),'1');
      assert(Number(sent.get('scroll'))>0);
      assert.equal(site.events.slice(start).filter(e=>e.path==='/edited.html').length,1);
      receipt.present={...stage,navigation,png:await shot('05-receipt')};
      await button('Exit to design');

      const before=b.events.length;
      await click(43540);
      await click('Save','menuitem');
      const response=await until(()=>b.events.slice(before).find(e=>e.method==='Network.responseReceived'
        &&e.params.response.url===base+'/api/file/save'),'File > Save');
      assert.equal(response.params.response.status,200);
      const bytes=await readFile(boundFile);
      assert.deepEqual(props(matchLayer(JSON.parse(bytes))),
        {url:site.origin+'/edited.html',deviceId:'phone',zoom:1.25,responsiveSize:[1200,1200]});
      assert(!bytes.includes(Buffer.from('R275-'+name)), 'runtime form and navigation never enter the design');
      await writeFile(saved,bytes);
      receipt.saveSha=sha(bytes);
      assert(gate.result().delivered.every(([,origin])=>[base,site.origin].includes(origin)));
    }),seed);

    await withDaemon(pkg,false,base=>withChrome(async b=>{
      await editor(b,base,w,h);
      assert.deepEqual(matchLayer(await doc(base)),matchLayer(JSON.parse(await readFile(saved))));
      assert.equal(await b.js(`document.querySelector('${browserRoot} iframe')===null`),true);
      receipt.reopenedWithoutLoading=true;
    }),saved);
  }
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
  site.close();
}
