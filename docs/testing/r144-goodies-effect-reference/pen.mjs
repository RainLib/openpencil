import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { publicPenBoot } from '../r118-model-picker/network.mjs';
import { center, sha } from '../r124-gradient-inspector/browser.mjs';

const [out,widthArg='wide']=process.argv.slice(2);
assert(out&&['wide','narrow','both'].includes(widthArg),'Usage: node pen.mjs OUT [wide|narrow|both]');
await mkdir(out,{recursive:true});
const origin='https://app.pen.dev';
const source='ASCII Echo — Shader only';
const labels=['Use Shader Example','Add Shader Fill','Apply Shader Effect','Copy Fill'];
const boot=(url,method,type)=>publicPenBoot(url,method,type)||
  (method==='GET'&&url.origin===origin&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));
const font=(url,method,type)=>method==='GET'&&(
  url.origin==='https://fonts.googleapis.com'&&url.pathname==='/css2'&&type==='Stylesheet'||
  url.origin==='https://fonts.gstatic.com'&&/^\/s\/inter\/v20\/[\w-]+\.(?:woff2|ttf)$/.test(url.pathname));
// These are the public Shader only poster and shader requested by the
// documented tile itself. Nothing here admits the account or app APIs.
const publicEcho=(u,m,t)=>m==='GET'&&(
  u.origin===origin&&u.pathname==='/goodies/shader-library/assets/ascii-echo.glsl'&&t==='XHR'||
  u.origin==='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com'&&
  u.pathname==='/goodies/shader-library/images/87e9bb52d3d9d199ddf4.webp'&&t==='Image');
const allowed=(u,m,t)=>boot(u,m,t)||font(u,m,t)||publicEcho(u,m,t);

// Same request-stage default deny as R118. Closing a populated gallery can
// cancel image interceptions before Fetch.failRequest is delivered.
async function staticGate(b) {
  const admitted=[],blocked=[],pending=new Set(),canceled=[],errors=[];
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Fetch.requestPaused',({requestId,networkId,request,resourceType:type})=>{
    const u=new URL(request.url), pass=allowed(u,request.method,type);
    const row=[request.method,u.origin,u.pathname,type];
    (pass?admitted:blocked).push(row);
    const job=b.cdp(pass?'Fetch.continueRequest':'Fetch.failRequest',
      pass?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(e=>{
      if(e.message.includes('Invalid InterceptionId'))canceled.push(networkId);
      else errors.push(e.message);
    }).finally(()=>pending.delete(job));
    pending.add(job);
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return async()=>{
    await Promise.all(pending);
    assert.deepEqual(errors,[]);
    const responses=b.events.filter(e=>e.method==='Network.responseReceived').flatMap(({params:p})=>{
      const u=new URL(p.response.url);
      if(!['http:','https:'].includes(u.protocol))return [];
      assert(admitted.some(([m,o,route,type])=>allowed(u,m,type)&&o===u.origin&&route===u.pathname),
        'only allowlisted public asset responses');
      return [[u.origin,u.pathname,p.response.status,p.type]];
    });
    return {admitted,blockedCount:blocked.length,interceptionsCanceled:canceled.length,responses,
      serviceOrProviderResponses:0};
  };
}

function inspect(tileName, items) {
  const box=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));
  };
  const label=e=>e.getAttribute('aria-label')||e.title||e.innerText?.trim()||'';
  const shown=e=>{
    const [x,y,w,h]=box(e);
    return w>1&&h>1&&x+w>0&&x<innerWidth&&y+h>0&&y<innerHeight&&getComputedStyle(e).visibility==='visible';
  };
  const map=e=>e&&({tag:e.tagName,label:label(e),box:box(e),title:e.title||undefined,
    role:e.getAttribute('role'),selected:e.getAttribute('aria-selected'),expanded:e.getAttribute('aria-expanded'),
    level:e.getAttribute('aria-level'),disabled:e.disabled||e.getAttribute('aria-disabled')==='true',
    value:e.matches('input')?e.value:undefined,placeholder:e.getAttribute('placeholder'),bg:getComputedStyle(e).backgroundColor,
    radius:getComputedStyle(e).borderRadius,icon:e.querySelector('svg')?.getAttribute('class')??null,
    opacity:getComputedStyle(e).opacity,pointerEvents:getComputedStyle(e).pointerEvents,tabIndex:e.tabIndex,
    hasHit:document.elementFromPoint(...box(e).slice(0,2).map((v,i)=>v+box(e)[i+2]/2))?.closest('button')===e});
  const all=(q,root=document)=>[...root.querySelectorAll(q)].filter(shown);
  const buttons=all('button,[role=tab],input,[role^=menuitem]').map(map);
  const d=all('[role=dialog]').find(e=>e.innerText.includes('Goodies'));
  const exact=(query,n)=>[...document.querySelectorAll(query)].find(e=>e.getAttribute('aria-label')===n);
  const tile=exact('button','Use shader example: '+tileName);
  const actionNodes=items.map(n=>exact('button',n+': '+tileName));
  const menu=actionNodes[0]?.parentElement;
  const media=tile&&[...tile.querySelectorAll('video,img')].map(e=>({tag:e.tagName,src:e.currentSrc||e.src,
    ready:e.readyState,currentTime:e.currentTime,videoWidth:e.videoWidth,naturalWidth:e.naturalWidth}));
  const name=all('input').find(e=>{
    const [x,y]=box(e);return x>innerWidth-235&&y>52&&y<91&&e.value&&!e.closest('[role=dialog]');
  });
  const sectionLabels=['Fill','Stroke','Effects','Typography','Code'];
  const sections=Object.fromEntries(sectionLabels.flatMap(n=>{
    const leaf=all('span,div,label').find(e=>e.childElementCount===0&&e.innerText?.trim()===n
      &&box(e)[0]>innerWidth-235&&!e.closest('[role=dialog]'));
    if(!leaf)return [];
    let owner=leaf;
    for(let i=0;i<5&&owner.parentElement&&box(owner.parentElement)[3]<=36;i++)owner=owner.parentElement;
    return [[n,{heading:map(leaf),row:map(owner),buttons:all('button',owner).map(map)}]];
  }));
  const a=document.activeElement;
  const focus=a?.tagName==='BODY'?{tag:'BODY',label:null}:map(a);
  return {view:[innerWidth,innerHeight,devicePixelRatio],dark:matchMedia('(prefers-color-scheme:dark)').matches,
    buttons,dialog:map(d),tile:map(tile),menu:map(menu),menuParent:map(menu?.parentElement),
    actions:actionNodes.map(map),media,name:map(name),sections,
    layers:all('[role=treeitem]').map(map),focus,
    selectedText:a?.matches('input')&&a.selectionStart===0&&a.selectionEnd===a.value.length,
    toast:all('[data-sonner-toast] [data-title]').map(e=>e.innerText.trim()),
    body:document.body.innerText.trim().slice(0,6500),zoom:exact('button','Zoom level')?.innerText,
  };
}

function auditInput() {
  window.r144Inputs=[];
  function record(e) {
    if(!e.isTrusted)return;
    const target=e.target.closest?.('button,input,[role^=menuitem]');
    window.r144Inputs.push({kind:e.type,key:e.key??null,at:'clientX' in e?[e.clientX,e.clientY]:null,
      command:target?.getAttribute('aria-label')??target?.innerText?.trim()??null});
  }
  for(const type of ['pointerdown','pointerup','click','keydown','beforeinput'])addEventListener(type,record,true);
  // Virtual outgoing clipboard in this disposable tab only.
  window.r144Copies=[];
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    async write(items) {
      for(const item of items) if(item.types.includes('text/html'))
        window.r144Copies.push(await (await item.getType('text/html')).text());
    },
    async writeText() {},
  }});
}

function decodeCopy(html) {
  const matched=html.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
  assert(matched,'rich Copy reads the actual Pen node carrier');
  const {remoteData}=JSON.parse(Buffer.from(matched[1],'base64').toString('utf8'));
  assert.equal(remoteData.nodes.length,1);
  return remoteData.nodes[0];
}

async function lane(name,view) {
  const dir=join(out,name);
  await mkdir(dir);
  await withChrome(async b=>{
    await b.size(...view);
    await b.cdp('Emulation.setEmulatedMedia',{features:[
      {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:'no-preference'},
    ]});
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const network=await staticGate(b);
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${auditInput})()`});
    await b.cdp('Page.navigate',{url:origin+'/'});
    const guest=()=>b.js('location.origin==="https://app.pen.dev"&&location.pathname==="/"&&/Sign In/.test(document.body.innerText)&&/untitled[.]pen/i.test(document.body.innerText)');
    await until(()=>guest().catch(()=>false),'fresh signed-out Pen',24000);
    const read=()=>b.js(`(${inspect})(${JSON.stringify(source)},${JSON.stringify(labels)})`);
    const wait=(fn,n)=>until(async()=>fn(await read()),n,8500);
    const lookup=(label)=>wait(s=>s.buttons.find(n=>typeof label==='string'?n.label===label:label.test(n.label)),String(label));
    const click=async label=>b.click(center((await lookup(label)).box));
    assert.equal((await read()).layers.length,0,'fresh synthetic draft only');
    assert.deepEqual((await read()).view,view);
    assert((await read()).dark);
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    const report={view,browser:(await b.cdp('Browser.getVersion')).product,capturedAt:new Date().toISOString(),
      shots:{},cases:{}};
    const step=async(tag)=>{
      assert(await guest());
      await delay(240);await b.stable();
      const bytes=Buffer.from(await b.shot(),'base64');
      await writeFile(join(dir,tag+'.png'),bytes);
      return report.shots[tag]={...await read(),pngSha256:sha(bytes)};
    };
    const pause=async(ms=240)=>{await delay(ms);await b.stable();};
    const arrow=async(key,code,bits)=>{
      for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{type,key,code:key,
        modifiers:bits,windowsVirtualKeyCode:code});
    };
    const edit=async(field,value)=>{
      await b.click(center(field.box));await b.key('a','KeyA',mod);
      if(!(await read()).selectedText) {
        const n=(await read()).focus.value.length;
        for(let i=0;i<=n;i++)await arrow('ArrowRight',39,0);
        for(let i=0;i<n;i++)await arrow('ArrowLeft',37,8);
      }
      assert((await read()).selectedText,'real entire field selected');
      await b.cdp('Input.insertText',{text:String(value)});await b.key('Enter');
      await wait(s=>s.buttons.some(f=>f.value===String(value)),`applied actual field ${value}`);
    };
    const revealInspector=async()=>{
      let s=await read();
      if(!s.sections.Fill) {
        const toggle=s.buttons.find(n=>n.box[1]>=52&&n.box[1]<92&&n.icon?.includes('panel-right-open'));
        if(toggle)await b.click(center(toggle.box));
        await pause();
      }
      return read();
    };
    const showLayers=async()=>{
      let s=await read();
      if(!s.buttons.some(n=>n.label==='Layers')) {await click('Sidebar');await pause(280);}
      s=await read();
      if(!s.layers.length) {await click('Layers');await pause();}
      return wait(s=>s.layers.length&&s,'visible Layer rows');
    };
    const foldLayers=async()=>{
      if((await read()).buttons.some(n=>n.label==='Layers')) {
        await click('Sidebar');await pause(280);
      }
    };
    const selected=s=>s.layers.filter(n=>n.selected==='true').map(n=>n.label);
    const layer=async name=>{const s=await showLayers();return s.layers.find(n=>n.label===name);};
    const select=async(target)=>{
      const row=await layer(target);assert(row,`existing scratch layer ${target}`);
      await b.click(center(row.box));await wait(s=>selected(s).join('')===target,`actual selection ${target}`);
      await foldLayers();await revealInspector();
    };
    const copy=async target=>{
      const initial=await showLayers();
      assert.deepEqual(selected(initial),[target],'actual selected set before copying');
      const row=initial.layers.find(n=>n.label===target);
      const count=await b.js('r144Copies.length');
      await b.click([Math.min(197,center(row.box)[0]),center(row.box)[1]],{button:'right'});
      const item=await wait(s=>s.buttons.find(n=>n.role==='menuitem'&&/^Copy(?:\s+[⌘⌃].+)?$/.test(n.label)),'actual Copy action');
      await b.click(center(item.box));
      const html=await until(()=>b.js(`r144Copies.length>${count} && r144Copies.at(-1)`),'isolated rich Copy');
      const layers=(await read()).layers.map(({label,level,selected})=>({label,level,selected}));
      assert.deepEqual(selected({layers}),[target]);
      await foldLayers();
      return {node:decodeCopy(html),layers};
    };
    const wheel=async(x,y,dy)=>{
      await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:dy});
      await pause();
    };
    const good=async()=>{
      if((await read()).buttons.some(n=>n.label==='Goodies'))await click('Goodies');
      else {
        await click('Command palette');
        await b.cdp('Input.insertText',{text:'goodies'});
        await wait(s=>s.body.includes('Goodies…'),'public Goodies command');
        await b.key('Enter');
      }
      await click('Shaders');
    const s=await wait(s=>s.tile&&s.actions.every(Boolean)&&s.dialog&&s,'ASCII Echo tile and mounted action surface');
      const cap=s.dialog.box[1]+s.dialog.box[3]-72;
      const last=s.actions.at(-1).box[1]+s.actions.at(-1).box[3];
      if(last>cap)await wheel(s.dialog.box[0]+s.dialog.box[2]/2,cap,Math.ceil(last-cap));
      return read();
    };
    const backdrop=s=>[s.dialog.box[0]+28,s.dialog.box[1]+27];
    const hoverTile=async()=>{
      const {tile}=await read();
      const p=[tile.box[0]+tile.box[2]*.55,tile.box[1]+tile.box[3]*.17];
      await b.move(p);
      await pause();
      await wait(s=>s.menu?.opacity==='1'&&s.actions[2].hasHit,'real hover effect row is hit-testable');
      return p;
    };
    const closeGallery=async()=>{
      if(!(await read()).dialog)return;
      await b.key('Escape');
      await wait(s=>!s.dialog,'Goodies dismissed');
    };
    const spinFocus=async()=>{
      const trace=[];
      for(let i=0;i<40;i++) {
        const s=await read();
        trace.push([s.focus?.label,s.menu?.opacity,s.menu?.pointerEvents]);
        if(s.focus?.label==='Apply Shader Effect: '+source)break;
        await b.key('Tab');
      }
      return trace;
    };
    const targetA='R144 Frame', text='ECHO 144', vector='R144 Vector';
    try {
      await click('Frame');
      await b.drag([138,218],[456,493]);
      await revealInspector();
      await edit(await wait(s=>s.name,'actual Frame name'),targetA);
      const fill=await wait(s=>s.buttons.find(n=>n.tag==='INPUT'&&n.value==='FFFFFF'),'real solid Frame fill');
      await edit(fill,'E6DFD5');
      await click('Text');await b.click([172,267]);
      await b.cdp('Input.insertText',{text});await b.key('Escape');await pause();
      await select(text);
      const ty=await wait(s=>s.sections.Typography,'actual text typography');
      const y=ty.heading.box[1];
      const size=await wait(s=>s.buttons.find(n=>n.tag==='INPUT'&&n.box[0]>view[0]-150
        &&n.box[1]>=y+35&&n.box[1]<y+80&&/^\d+(?:\.\d+)?$/.test(n.value)),'actual text size');
      await edit(size,'42');
      await click('Rectangle');await b.drag([202,366],[405,448]);
      await revealInspector();
      await edit(await wait(s=>s.name,'actual vector name'),vector);
      await select(targetA);
      let effect=(await read()).sections.Effects;
      if(!effect) {
        await wheel(view[0]-85,view[1]-120,345);
        effect=await wait(s=>s.sections.Effects,'visible Effects section');
      }
      const add=effect.buttons.find(n=>n.icon?.includes('plus'));
      assert(add,'actual Effects add control');
      await b.click(center(add.box));await pause();
      const effectMenu=await read();
      const shadow=effectMenu.buttons.find(n=>/^Drop Shadow$/i.test(n.label));
      if(shadow)await b.click(center(shadow.box));
      else if(!effectMenu.body.includes('Drop shadow'))throw Error('No visible default or menu drop shadow');
      await pause();
      await b.key('Escape');
      await select(targetA);
      const before=await copy(targetA);
      assert.deepEqual(before.node.children.map(n=>n.type).sort(),['rectangle','text']);
      assert(before.node.effect,'real pre-existing effect for order control');
      report.fixture=before;

      await step('before-frame-effect');
      const g=await good();
      await b.move(backdrop(g));
      await step('idle');
      report.hoverPoint=await hoverTile();
      const hover=await step('hover');
      await b.move(center(hover.actions[2].box));
      await step('row-hover');
      await b.move(backdrop(g));
      await step('mouseleave');
      report.keyboard=await spinFocus();
      await step('keyboard-focus');
      await closeGallery();
      await step('escape');
      assert.deepEqual((await copy(targetA)).node,before.node,'gallery and Escape did not author an edit');

      async function exercise(tag,target,row,before) {
        const state=report.cases[tag]={before};
        await step('before-'+tag);
        await good();await hoverTile();
        const h=await step('menu-'+tag);
        const p=center(h.actions[row].box);
        state.clicked={label:h.actions[row].label,point:p};
        await b.click(p);
        await wait(s=>!s.dialog||s.toast.some(t=>/Failed to import/.test(t)),'successful gallery action or actual failure');
        const after=await step('after-'+tag);
        state.toast=after.toast;
        assert(!after.dialog,`public action failed: ${after.toast.join(', ')}`);
        assert(after.toast.some(t=>t.startsWith('Applied ASCII Echo')),`missing apply acknowledgment: ${after.toast.join(', ')}`);
        await pause(370);await step('moving-'+tag);
        state.after=await copy(target);
        if(tag==='frame-effect') {
          // The rendered shader-name badge is above the Frame's top right.
          // Inspect it without editing any uniform. The scene geometry is
          // identical in both lanes, registered by the original Frame drag.
          const point=[410.5,202.5];
          await b.click(point);
          await step('frame-badge-click');
          await b.key('Escape');
          await step('frame-badge-escape');
          await select(target);
          state.badge={point,copy:await copy(target)};
          assert.deepEqual(state.badge.copy.node,state.after.node,'inspecting the canvas badge is not an edit');
          await select(text);
          await step('effect-child-text-selected');
          state.childText=await copy(text);
          await select(vector);
          await step('effect-child-vector-selected');
          state.childVector=await copy(vector);
          await select(target);
        }
        await b.key('z','KeyZ',mod);await pause(350);
        await step('undo-'+tag);
        state.undo=await copy(target);
        assert.deepEqual(state.undo.node,before.node,`${tag}: one Undo restores the rich Copy exactly`);
      }
      await exercise('frame-effect',targetA,2,before);
      if(name==='wide') {
        await exercise('frame-fill-control',targetA,1,before);
        await select(text);
        await exercise('text-effect',text,2,await copy(text));
      }
    } catch(error) {
      report.error=error.message;
      await step('last').catch(()=>{});
      throw error;
    } finally {
      report.network=await network();
      report.events=await b.js('r144Inputs');
      await writeFile(join(dir,'receipt.json'),JSON.stringify(report,null,2)+'\n');
    }
  });
}
for(const [name,view] of [['wide',[1298,1029,2]],['narrow',[760,760,2]]])
  if(widthArg==='both'||widthArg===name)await lane(name,view);
