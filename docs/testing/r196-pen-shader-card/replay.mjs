import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';

const [repoArg, outArg, lane='wide', mode='offline', reviewedArg, scope='all', catalogSample] = process.argv.slice(2);
assert(repoArg && outArg && ['wide','compact'].includes(lane) && ['offline','reviewed-static'].includes(mode)
  && ['all','gallery-fields','geometry-input','range-input','texture-controls','catalog','catalog-layout'].includes(scope),
  'Usage: node replay.mjs REPO OUTPUT wide|compact offline|reviewed-static [REVIEWED_STATIC_JSON] [gallery-fields|geometry-input|range-input|texture-controls|catalog SAMPLE|catalog-layout]');
const repo=resolve(repoArg), out=resolve(outArg);
const from=p=>import(pathToFileURL(join(repo,p)));
const {withChrome,until}=await from('tools/replay-layer-tree-browser.mjs');
const {screenPng}=await from('tools/replay-editor-pixels.mjs');
const {publicPenBoot}=await from('docs/testing/r118-model-picker/network.mjs');
const {sha,center}=await from('docs/testing/r124-gradient-inspector/browser.mjs');
const origin='https://app.pen.dev';
const view=lane==='wide'?[1298,900,2]:[820,760,2];
const [start,end]=lane==='wide'?[[460,230],[692,430]]:[[105,174],[330,350]];
const reviewed=reviewedArg?JSON.parse(await readFile(reviewedArg,'utf8')):[];
if(scope==='catalog')assert(mode==='reviewed-static'&&reviewed.some(a=>a.sample===catalogSample),'reviewed sample required');
for(const {origin:host,path,type} of reviewed) {
  const official=host===origin||host==='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
  assert(official && path.startsWith('/goodies/shader-library/') && !path.includes('?') &&
    !path.includes('..') && ['XHR','Image'].includes(type), 'explicit approved official static assets only');
}
await mkdir(out,{recursive:true});
const normalized=x=>(x??'').toLowerCase().replaceAll(/\s+/g,' ').trim();
const exact=(x,label)=>normalized(x.label)===normalized(label);
const textureProbe=scope==='texture-controls'?await from('docs/testing/r204-pen-shader-textures/inspect-pen.mjs'):null;
const echoAsset=reviewed.find(a=>a.sample==='ASCII Echo');
if(textureProbe)assert(mode==='reviewed-static'&&echoAsset?.origin===origin&&echoAsset.path==='/goodies/shader-library/assets/ascii-echo.glsl',
  'texture controls require the reviewed original ASCII Echo');

function watchInput() {
  const copies=window.r196Copies=[];
  const input=window.r196Input=[];
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    async write(items) {
      for(const item of items)
        if(item.types.includes('text/html')) copies.push(await (await item.getType('text/html')).text());
    },
    async writeText() {}
  }});
  for(const type of ['pointerdown','keydown','beforeinput'])
    addEventListener(type,e=>{
      if(e.isTrusted) input.push({type,key:e.key??null,data:e.data??null,
        target:e.target.closest?.('button,input,[role=menuitem],[role=option]')?.getAttribute('aria-label')??null,
        point:'clientX' in e?[e.clientX,e.clientY]:null});
    },true);
}

function inspect() {
  const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(x=>+x.toFixed(3));};
  const visible=e=>{
    const [x,y,w,h]=e.getBoundingClientRect().toJSON ?
      [e.getBoundingClientRect().x,e.getBoundingClientRect().y,e.getBoundingClientRect().width,e.getBoundingClientRect().height]:box(e);
    const p=getComputedStyle(e);
    return w>1&&h>1&&x+w>0&&y+h>0&&x<innerWidth&&y<innerHeight&&p.visibility==='visible';
  };
  const all=(query,root=document)=>[...root.querySelectorAll(query)].filter(visible);
  const label=e=>e?.getAttribute('aria-label')||e?.title||e?.innerText?.trim()||'';
  const map=e=>{
    if(!e)return null;
    const [x,y,w,h]=box(e), p=document.elementFromPoint(x+w/2,y+h/2);
    return {label:label(e),text:e.innerText?.trim().slice(0,180),box:[x,y,w,h],role:e.getAttribute('role'),tag:e.tagName,
      title:e.title||undefined,placeholder:e.getAttribute('placeholder')||undefined,
      inputType:e instanceof HTMLInputElement?e.type:undefined,
      fieldContext:e.matches('input,textarea')&&e.parentElement?.parentElement?.innerText.trim().slice(0,120)||undefined,
      readOnly:e.matches('input,textarea')?e.readOnly:undefined,
      value:e instanceof HTMLInputElement||e instanceof HTMLTextAreaElement?e.value:undefined,
      icon:e.querySelector('svg')?.getAttribute('class')??undefined,
      disabled:Boolean(e.disabled||e.getAttribute('aria-disabled')==='true'),
      expanded:e.getAttribute('aria-expanded'),selected:e.getAttribute('aria-selected'),
      pressed:e.getAttribute('aria-pressed'),state:e.getAttribute('data-state'),
      hit:Boolean(p&&e.contains(p)&&getComputedStyle(e).pointerEvents!=='none'),
      inputOwner:e.matches('input')&&p&&p!==e?{tag:p.tagName,label:label(p).slice(0,100),
        role:p.getAttribute('role'),owner:p.parentElement?.innerText.trim().slice(0,80)}:undefined};
  };
  const selector='button,input,textarea,[role=tab],[role=option],[role^=menuitem],[role=combobox],[role=slider],[role=radio],[contenteditable=true],a[href]';
  const buttons=all(selector).map(map);
  const effects=all('span,label,div').find(e=>!e.childElementCount&&e.innerText?.trim()==='Effects'&&
    box(e)[0]>innerWidth-244&&!e.closest('[role=dialog]'));
  let effect=effects;
  while(effect?.parentElement&&box(effect)[3]<=36)effect=effect.parentElement;
  const boxes=all('[role=dialog]').filter(e=>{
    const [x,,w,h]=box(e);
    return x+w<innerWidth-207 && w>=230&&w<=318&&h>=44&&h<=innerHeight&&
      all('[role=combobox]',e).some(c=>/^(Inner Shadow|Drop Shadow|Shader)$/.test(label(c)));
  }).sort((a,b)=>box(b)[3]-box(a)[3]);
  const card=boxes[0];
  const dialogs=all('[role=dialog]').map(e=>({label:label(e).slice(0,4600),box:box(e)}));
  const media=all('img,video').filter(e=>e.closest('[role=dialog]')&&e.closest('button')).map(e=>({
    label:label(e.closest('button')),tag:e.tagName,naturalWidth:e.naturalWidth,videoWidth:e.videoWidth,
    state:e.readyState,src:(()=>{try{const u=new URL(e.currentSrc||e.src);return u.origin+u.pathname;}catch{return null;}})()
  })).filter(e=>e.src?.startsWith('https://')).slice(0,40);
  const layers=all('[role=treeitem]').map(map);
  const uploads=[...document.querySelectorAll('input[type=file]')].map(e=>({accept:e.accept,multiple:e.multiple}));
  return {view:[innerWidth,innerHeight,devicePixelRatio],online:navigator.onLine,
    dark:matchMedia('(prefers-color-scheme:dark)').matches,buttons,
    effect:effect&&{text:effect.innerText.trim(),controls:all(selector,effect).map(map)},
    card:card&&{box:box(card),text:card.innerText.trim(),controls:all(selector,card).map(map),
      numbers:all('div,span',card).filter(e=>!e.childElementCount&&/^-?\d+(?:\.\d+)?$/.test(e.innerText.trim())).map(map)},
    dialogs,layers,uploads,media,focus:map(document.activeElement),body:document.body.innerText.trim().slice(0,8500)};
}

async function staticGate(b) {
  let phase='boot', permit=[];
  const editFailures=['net::ERR_BLOCKED_BY_CLIENT.Inspector','net::ERR_INTERNET_DISCONNECTED'];
  const allowed=[], blocked=[], errors=[], pending=new Set(), requests=new Map();
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Fetch.requestPaused',({requestId,request,resourceType:type})=>{
    const u=new URL(request.url), m=request.method;
    const boot=publicPenBoot(u,m,type)||m==='GET'&&u.origin===origin&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(u.pathname);
    const asset=m==='GET'&&!u.search&&permit.some(x=>x.origin===u.origin&&x.path===u.pathname&&x.type===type);
    const pass=phase==='boot' ? boot : phase==='reviewed' && asset;
    (pass?allowed:blocked).push({phase,method:m,origin:u.origin,path:u.pathname,type});
    const job=b.cdp(pass?'Fetch.continueRequest':'Fetch.failRequest',
      pass?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(e=>{
        if(!e.message.includes('Invalid InterceptionId'))errors.push(e.message);
      }).finally(()=>pending.delete(job));
    pending.add(job);
  });
  b.listen('Network.requestWillBeSent',({requestId,request,type})=>{
    if(phase==='boot')return;
    const u=new URL(request.url);
    if(!['http:','https:'].includes(u.protocol))return;
    requests.set(requestId,{phase,method:request.method,origin:u.origin,path:u.pathname,type});
  });
  b.listen('Network.loadingFailed',({requestId,errorText,blockedReason})=>{
    const row=requests.get(requestId);
    if(row)Object.assign(row,{errorText,blockedReason});
  });
  b.listen('Network.responseReceived',({requestId,response})=>{
    const row=requests.get(requestId);
    if(row)Object.assign(row,{status:response.status,mime:response.mimeType});
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return {allowed,blocked,async offline(){
    phase='offline';
    await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    assert.equal(await b.js('navigator.onLine'),false);
  }, async reviewed(list) {
    assert.equal(mode,'reviewed-static');
    permit=list;assert(permit.length&&permit.every(x=>reviewed.includes(x)));phase='reviewed';
    await b.cdp('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  },async result(){
    await Promise.all(pending);
    assert.deepEqual(errors,[]);
    const responses=b.events.filter(e=>e.method==='Network.responseReceived').flatMap(({params:p})=>{
      const u=new URL(p.response.url);
      if(!['http:','https:'].includes(u.protocol))return [];
      assert(allowed.some(a=>a.origin===u.origin&&a.path===u.pathname&&a.method==='GET')
        ,'observed only allowlisted public GET response');
      return [{origin:u.origin,path:u.pathname,status:p.response.status,mime:p.response.mimeType,type:p.type}];
    });
    assert(allowed.every(a=>a.method==='GET'));
    assert([...requests.values()].filter(a=>a.method!=='GET').every(a=>!a.status&&editFailures.includes(a.errorText)));
    return {allowed,blocked,responses,editRequests:[...requests.values()],serviceOrProviderResponses:0};
  }};
}

const report={lane,mode,scope,view,rect:[start,end],steps:{},inputs:[],clipboard:{},network:null};
await withChrome(async b=>{
  await b.size(...view);
  await b.cdp('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:'no-preference'}
  ]});
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('DOM.enable');
  await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
  const fileEvents=[];
  b.listen('Page.fileChooserOpened',async({mode,backendNodeId})=>{
    const row={mode};fileEvents.push(row);
    if(backendNodeId)try{
      const {node}=await b.cdp('DOM.describeNode',{backendNodeId});
      const attrs=node.attributes??[];
      row.accept=attrs.includes('accept')?attrs[attrs.indexOf('accept')+1]:null;
      row.inputType=attrs.includes('type')?attrs[attrs.indexOf('type')+1]:null;
    }catch(error){row.probe=error.message;}
  });
  const gate=await staticGate(b);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+watchInput+')()'});
  await b.cdp('Page.navigate',{url:origin+'/'});
  const read=()=>b.js('('+inspect+')()');
  const find=(f,label,time=5000)=>until(async()=>f(await read()),label,time);
  const choose=(label,f=()=>true)=>find(s=>s.buttons.find(x=>x.hit&&!x.disabled&&exact(x,label)&&f(x)),label);
  const wheel=async([x,y],dy)=>{
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:dy});await settle();
  };
  const press=target=>b.click(center(target.box));
  const click=async(label,f)=>press(await choose(label,f));
  const settle=async(ms=200)=>{await delay(ms);await b.stable();};
  const isShader=s=>Boolean(s.card?.controls.some(x=>x.role==='combobox'&&exact(x,'Shader')));
  const cardShape=s=>s.card?.controls.find(x=>x.role==='combobox')?.label;
  const effectRow=n=>n.tag==='BUTTON'&&/pen-icon/.test(n.icon??'')&&n.text;
  const rows=s=>s.effect?.controls.filter(effectRow).map(n=>n.text)??[];
  const waitForCard=()=>find(s=>isShader(s)&&s.card,'floating Shader card');
  const record=async(name)=>{
    await settle();
    const shot=await b.shot(), s=await read();
    if(!textureProbe||name==='stopped')await writeFile(join(out,name+'.png'),Buffer.from(shot,'base64'));
    report.steps[name]={rows:rows(s),effect:s.effect,card:s.card,dialogs:s.dialogs,uploads:s.uploads,media:s.media,
      body:s.body,focus:s.focus?.tag==='BODY'?{tag:'BODY'}:s.focus,online:s.online,
      controls:s.buttons.filter(x=>/\b(?:use file|apply shader effect|shader gallery|shader source|link|uniform|color|input|copy|frost|layers|radius|background|object|backdrop|sign in|browse|upload|choose)\b/i.test(x.label)).slice(0,45),
      screenshotSha:sha(Buffer.from(shot,'base64'))};
    return {shot,s};
  };
  const cardButton=async(label)=>find(s=>s.card?.controls.find(x=>exact(x,label)&&x.hit&&!x.disabled),'card '+label);
  const diff=(a,z)=>{
    const x=screenPng(a), y=screenPng(z);
    assert.deepEqual([x.width,x.height],view.slice(0,2).map(v=>v*view[2]));
    const cut=(left,top,right,bottom)=>{
      let changed=0, count=0,max=0;
      for(let v=top*2;v<bottom*2;v+=2)for(let u=left*2;u<right*2;u+=2){
        const c=x.pixel(u,v), d=y.pixel(u,v);
        const delta=Math.max(...c.map((v,i)=>Math.abs(v-d[i])));
        max=Math.max(max,delta);if(delta>2)changed++;count++;
      }
      return {changed,count,largestChannelDelta:max};
    };
    return {inside:cut(start[0]+48,start[1]+22,end[0]-20,end[1]-22),
      outside:cut(end[0]+14,start[1]+28,end[0]+32,start[1]+92)};
  };
  const openRow=async kindName=>{
    if(!isShader(await read())||kindName!=='Shader'){
      const sameRow=x=>x.hit&&x.tag==='BUTTON'&&(exact(x,kindName)||normalized(x.text??'')===normalized(kindName));
      const item=await find(s=>s.effect?.controls.find(sameRow)||
        s.buttons.find(x=>sameRow(x)&&x.box[0]>=view[0]-248),kindName+' Inspector row',2400);
      await press(item);
      await settle();
    }
    return read();
  };
  const copy=async(name)=>{
    const n=await b.js('r196Copies.length');
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    let s=await read();
    if (!s.focus||!['INPUT','TEXTAREA'].includes(s.focus.tag)) await b.key('c','KeyC',mod);
    let s1=await until(()=>b.js('r196Copies['+n+']'),'isolated outgoing clipboard',1600).catch(()=>null);
    if(!s1){
      if(isShader(s)||s.dialogs.length)await b.key('Escape');
      s=await read();
      if(!s.buttons.some(x=>exact(x,'Layers')&&x.hit)) await click('Sidebar');
      s=await read();
      if (!s.layers.some(x=>x.selected==='true')) await click('Layers').catch(()=>{});
      const selected=await find(s=>{const l=s.layers.filter(x=>x.selected==='true');return l.length===1&&l[0];},'exact single selected scratch rectangle',3500).catch(()=>null);
      if(!selected){report.clipboard[name]={observed:false,reason:'no single scratch treeitem exposed'};return null;}
      await b.click(center(selected.box),{button:'right'});
      const menu=await find(s=>s.buttons.find(x=>x.hit&&x.role==='menuitem'&&/^Copy(?:\s|$)/.test(x.label)),'actual Copy command',2800).catch(()=>null);
      if(menu)await press(menu);
      s1=await until(()=>b.js('r196Copies['+n+']'),'isolated outgoing clipboard',2200).catch(()=>null);
    }
    const encoded=s1?.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/)?.[1];
    if(!encoded){report.clipboard[name]={observed:false,reason:'no rich test-node payload delivered'};return null;}
    const {remoteData}=JSON.parse(Buffer.from(encoded,'base64').toString('utf8'));
    if(remoteData.nodes.length!==1||! /^(rectangle|rect)$/i.test(remoteData.nodes[0].type)){
      report.clipboard[name]={observed:false,reason:'not exactly the synthetic rectangle'};return null;
    }
    const node=remoteData.nodes[0];
    const effect=JSON.parse(JSON.stringify(node.effect??node.effects??null,(_key,v)=>
      typeof v==='string'?v.replace(/^file:\/\/\/[^/]+\//,'file:///<scratch-doc>/'):v));
    report.clipboard[name]={observed:true,effect};
    return report.clipboard[name];
  };
  try {
    await until(()=>b.js('location.origin==="https://app.pen.dev"&&location.pathname==="/"&&!!document.body&&/Sign In/.test(document.body.innerText)&&/untitled[.]pen/i.test(document.body.innerText)&&!!document.querySelector("canvas")'),'fresh signed-out untitled Pen',23000);
    await choose('Command palette');
    const boot=await read();
    assert.deepEqual(boot.view,view);
    assert(boot.dark);
    assert.equal(boot.layers.length,0,'fresh anonymous scene');
    await gate.offline();
    if (lane==='compact'&&boot.buttons.some(x=>exact(x,'Layers')&&x.hit)) await click('Sidebar').catch(()=>{});
    await click('Rectangle');
    await b.drag(start,end);
    let s=await read();
    if(!s.effect?.controls.length){
      const right=s.buttons.find(x=>x.hit&&x.icon?.includes('panel-right-open'));
      if(right)await press(right);
    }
    const baseline=await record('rectangle');
    const plus=()=>find(s=>s.effect?.controls.find(x=>x.hit&&x.icon?.includes('plus')),'Effects plus');
    await press(await plus());
    await record('effects-add-menu');
    let direct=await find(s=>s.buttons.find(x=>x.hit&&exact(x,'Shader')&&/option|menuitem/.test(x.role??'')),'Shader in Effects plus',1600).catch(()=>null);
    if(direct){
      await press(direct);
      report.route='Effects + → Shader';
    } else {
      const inner=await choose('Inner Shadow');
      await press(inner);
      const shadow=await find(s=>cardShape(s)==='Inner Shadow'&&s.card,'actual Inner Shadow card');
      await press(shadow.controls.find(x=>x.role==='combobox'&&exact(x,'Inner Shadow')));
      direct=await find(s=>s.buttons.find(x=>x.hit&&exact(x,'Shader')&&x.role==='option'),'Shader type option');
      await press(direct);report.route='Effects + → Inner Shadow → type Shader';
    }
    await settle();
    report.immediateCard=isShader(await read());
    if(!report.immediateCard)await openRow('Shader');
    await waitForCard();
    const empty=await record('empty-card');
    report.emptyVsFlat=diff(baseline.shot,empty.shot);
    const mod=await b.js('navigator.platform.includes("Mac")?4:2');
    const tryCopy=name=>copy(name).catch(error=>{report.clipboard[name]={observed:false,reason:error.message};});
    const openShader=async()=>{
      if(!isShader(await read()))await openRow('Shader');
      return waitForCard();
    };
    const undo=async()=>b.key('z','KeyZ',mod);
    const redo=async()=>b.key('Z','KeyZ',mod|8);
    const ensureShader=async()=>{
      if(isShader(await read()))return;
      if(await openShader().catch(()=>null))return;
      await press(await plus());
      const opt=await find(s=>s.buttons.find(x=>x.hit&&exact(x,'Shader')&&/option|menuitem/.test(x.role??'')),'Shader in Effects plus');
      await press(opt);
      await openShader();
    };
    const probe=scope==='range-input'?await from('docs/testing/r203-shader-range/inspect-pen.mjs'):
      scope==='geometry-input'?await from('docs/testing/r202-shader-interaction/inspect-pen.mjs'):null;
    if(probe) report.emptyAnchor=await probe.inspectAnchor(b,empty.s.card.box);
    if(scope==='all'){
    const candidates=async()=>(await waitForCard()).controls.filter(x=>x.hit&&!x.disabled&&/^Apply .* shader$/i.test(x.label));
    const verifiedFor=button=>reviewed.find(r=>r.sample&&button.label.startsWith('Apply '+r.sample+' —'));
    let buttons=await candidates(), sample=buttons.find(verifiedFor);
    if(mode==='reviewed-static'&&!sample) {
      for(let i=0;i<8&&!sample;i++){
        await b.key('Escape');await settle(95);
        if(isShader(await read()))break;
        await openShader();buttons=await candidates();sample=buttons.find(verifiedFor);
      }
    }
    sample??=buttons.find(x=>/^Apply Frost —/i.test(x.label))??buttons[0];
    assert(sample,'rendered quick-sample button');
    report.sampleLabel=sample.label;
    const sampleAsset=verifiedFor(sample);
    if(mode==='reviewed-static'&&sampleAsset)await gate.reviewed([sampleAsset]);
    const samplePrior=await record('sample-prior');
    await press(sample);
    await settle(900);
    const applied=await record('sample-click');
    const sampleLater=await record('sample-later');
    report.sampleDelta=diff(samplePrior.shot,applied.shot);
    report.sampleMotion=diff(applied.shot,sampleLater.shot);
    report.reviewedQuickAssetMatch=Boolean(sampleAsset&&mode==='reviewed-static');
    report.sampleError=applied.s.body.split('\n').find(t=>t.includes('Failed to import'))??null;
    if(mode==='reviewed-static'&&sampleAsset)await gate.offline();
    await undo();
    const undone=await record('sample-undo');
    report.sampleUndo={keptCard:isShader(undone.s),deltaFromPrior:diff(samplePrior.shot,undone.shot)};
    await tryCopy('sample-undo');
    await redo();
    const redone=await record('sample-redo');
    report.sampleRedo={keptCard:isShader(redone.s),deltaFromApplied:diff(applied.shot,redone.shot)};
    await tryCopy('sample-redo');
    if(lane==='compact'){
      report.scope='empty card, quick sample, one Undo/Redo';
      report.complete=true;
      return;
    }
    if (!report.sampleError) {
      await undo();await settle();
    }
    await ensureShader();
    let sourceCard=await openShader();
    const input=sourceCard?.controls.find(x=>x.placeholder==='Shader path or URL'&&x.hit);
    assert(input,'real focused source text input');
    await press(input);
    const sourceFocus=await record('source-entry-click');
    assert.equal(sourceFocus.s.focus?.placeholder,'Shader path or URL');
    if(sourceFocus.s.focus.value.length) await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text:'shaders/r196-missing.glsl'});
    await record('source-entry-edit');
    await b.key('Enter');
    const sourceCommit=await record('source-entry-enter');
    report.sourceEntryDelta=diff(empty.shot,sourceCommit.shot);
    const findFiles=(await read()).card?.controls.find(x=>x.hit&&x.icon?.includes('lucide-folder-search'));
    if(findFiles) {
      await press(findFiles);
      await record('source-folder');
      await b.key('Escape');await settle();
    }
    await tryCopy('source-enter');
    await undo();
    const sourceUndo=await record('source-entry-undo');
    report.sourceUndo={keptCard:isShader(sourceUndo.s),deltaFromPrior:diff(empty.shot,sourceUndo.shot)};
    await tryCopy('source-undo');
    await ensureShader();
    const echo=reviewed.find(a=>a.sample==='ASCII Echo');
    if(mode==='reviewed-static'&&echo){
      const editInput=(await waitForCard()).controls.find(x=>x.placeholder==='Shader path or URL'&&x.hit);
      await gate.reviewed([echo]);
      await press(editInput);
      if((await read()).focus?.value)await b.key('a','KeyA',mod);
      await b.cdp('Input.insertText',{text:echo.origin+echo.path});
      await b.key('Enter');await settle(700);
      const official=await record('source-official-url');
      report.officialUrlDelta=diff(empty.shot,official.shot);
      await gate.offline();
      await tryCopy('source-url');
      await undo();await record('source-url-undo');await tryCopy('source-url-undo');
      await ensureShader();
    }
    sourceCard=await openShader();
    const upload=sourceCard.controls.find(x=>x.hit&&!x.disabled&&x.icon?.includes('lucide-upload'));
    if(upload) {
      await press(upload);
      await record('source-chooser-open');
      await b.key('Escape');
      await record('source-chooser-escape');
    }
    await ensureShader();
    }
    const gallery=await cardButton('Shader Gallery...');
    if(mode==='reviewed-static'&&!textureProbe)await gate.reviewed(reviewed.filter(a=>a.type==='Image'));
    await press(gallery);
    const goodDialog=s=>s.dialogs.find(d=>/Goodies/.test(d.label)&&(d.box[2]>318||!isShader(s)));
    await find(s=>goodDialog(s),'actual Goodies gallery');
    const galleryOpen=await record('gallery-open');
    report.galleryState={opened:true,dialog:goodDialog(galleryOpen.s).box};
    if(scope==='catalog-layout') {
      const {observePenGallery}=await from('docs/testing/r208-goodies-gallery/observe-pen.mjs');
      report.catalogLayout=await observePenGallery({b,out,settle,until});
      await gate.offline();
      report.complete=true;
      return;
    }
    const family=scope==='catalog'?catalogSample:'ASCII Echo';
    const byFamily=s=>{
      const known=x=>exact(x,'Use shader example: '+family+' — Shader only');
      return s.buttons.find(known)??(scope==='catalog'?s.buttons.find(x=>x.label.startsWith('Use shader example: '+family+' —')&&x.hit):null);
    };
    let tileName, tileLabel, actionLabel;
    const modelGallery=async()=>{
      let cur=await read(), tile=byFamily(cur), dialog=goodDialog(cur);
      assert(dialog,'Goodies remains open');
      if(scope==='catalog'&&!tile?.hit) {
        const target=await b.js(`(()=>{
          const prefix=${JSON.stringify('Use shader example: '+family+' —')};
          const all=[...document.querySelectorAll('[role=dialog] button[aria-label]')];
          const matches=all.filter(e=>e.getAttribute('aria-label').startsWith(prefix));
          const match=matches.find(e=>e.getAttribute('aria-label')===prefix+'Shader only')??matches[0];
          if(!match)return {catalogButtons:all.length,endLabels:all.slice(-20).map(e=>e.getAttribute('aria-label'))};
          const b=match.getBoundingClientRect();
          return {label:match.getAttribute('aria-label'),box:[b.x,b.y,b.width,b.height]};
        })()`);
        report.catalogTarget=target;
        if(target.box) {
          const [x,y,w,h]=dialog.box;
          await wheel([x+w*.57,y+h*.73],target.box[1]-y-200);
          cur=await read();tile=byFamily(cur);dialog=goodDialog(cur);
        }
      }
      for(let i=0;i<(scope==='catalog'?56:12)&&(!tile||!tile.hit);i++){
        const [x,y,w,h]=dialog.box;
        await wheel([Math.round(x+w*.57),Math.round(y+h*.73)],tile&&tile.box[1]<y+100?-280:430);
        cur=await read();tile=byFamily(cur);dialog=goodDialog(cur);
        if(!dialog)break;
      }
      assert(tile?.hit,'real '+family+' tile is visible and hittable');
      tileLabel=tile.label;
      tileName=tileLabel.slice('Use shader example: '.length);
      actionLabel='Apply Shader Effect: '+tileName;
      const [x,y,w,h]=tile.box;
      await b.move([x+w*.55,y+h*.17]);await settle();
      let action=await find(s=>s.buttons.find(x=>x.hit&&!x.disabled&&exact(x,actionLabel)),actionLabel,2400).catch(()=>null);
      if(!action){
        const [,y0,,h0]=dialog.box,[x0,,w0]=dialog.box;
        await wheel([x0+w0/2,y0+h0-75],190);
        tile=(await read()).buttons.find(x=>exact(x,tileLabel));
        if(tile)await b.move([tile.box[0]+tile.box[2]*.55,tile.box[1]+tile.box[3]*.17]);
        action=await choose(actionLabel);
      }
      return action;
    };
    let action;
    try {
      action=await modelGallery();
    } catch(error) {
      report.galleryState.interactionError=error.message;
    }
    if(action) {
      const hover=await record('gallery-hover');
      report.galleryState.hoverActions=hover.s.buttons.filter(x=>x.hit&&x.label.includes(tileName)).map(x=>x.label);
      report.galleryState.tileMedia=hover.s.media.filter(m=>m.label===tileLabel);
      if(mode==='reviewed-static')await gate.reviewed([reviewed.find(a=>a.sample===family)]);
      await press(action);
      await settle(900);
      const galleryApplied=await record('gallery-apply');
      report.galleryState.closedAfterApply=!goodDialog(galleryApplied.s);
      if(report.galleryState.closedAfterApply) {
        if(mode==='reviewed-static')await gate.offline();
        report.galleryDelta=diff(empty.shot,galleryApplied.shot);
        if(textureProbe) {
          report.textureControls=await textureProbe.inspectTextures({b,out,lane,view,rect:report.rect,read,settle,tryCopy,undo,redo,mod,echoAsset});
          report.complete=true;
          return;
        }
        if(scope==='catalog') {
          const later=await record('catalog-later');
          const fields=(galleryApplied.s.card?.controls??[]).filter(x=>x.inputType==='text');
          // The loaded card owns focus. Return to the selected scratch
          // rectangle so clipboard shortcuts cannot edit an inspector input.
          await b.key('Escape');
          await b.key('v','KeyV');
          await b.click([start[0]+31,start[1]+35]);
          await settle();
          report.catalog={sample:tileName,applied:report.galleryState.closedAfterApply,
            reference:fields.find(x=>x.placeholder==='Shader path or URL')?.value,
            fields:fields.filter(x=>x.placeholder!=='Shader path or URL')
              .map(x=>({name:x.fieldContext??x.label??'',value:x.value})),
            motion:diff(galleryApplied.shot,later.shot),wire:await copy('catalog-applied')};
          report.complete=true;
          return;
        }
        if(probe) {
          const populated=await find(s=>s.card?.controls.some(c=>c.fieldContext==='Rows')&&s.card,'loaded shader with Rows',6500);
          report.loadedAnchor=await probe.inspectAnchor(b,populated.box);
          report.scrub=await probe.inspectScrub({b,settle,record,waitForCard,undo,mod,copy});
          report.geometryAndInputComplete=true;
          report.complete=true;
          return;
        }
        await undo();
        const galleryUndone=await record('gallery-undo');
        report.galleryUndo={keptCard:isShader(galleryUndone.s),deltaFromPrior:diff(empty.shot,galleryUndone.shot)};
        await tryCopy('gallery-undo');
        await redo();await settle();
        await tryCopy('gallery-applied');
        const loaded=await find(s=>s.effect?.controls.find(x=>x.hit&&/ascii.echo/i.test(x.text??x.label)), 'ASCII Echo Effects row',2300).catch(()=>null);
        const current=await read();
        if(loaded&&!current.card?.controls.some(f=>f.inputType&&f.value?.endsWith('/ascii-echo.glsl')))await press(loaded);
        const loadedStep=await record('gallery-applied-card');
        const rowsInput=loadedStep.s.card?.controls.find(x=>x.inputType&&x.fieldContext==='Rows')
          ??loadedStep.s.card?.numbers.find(x=>x.hit&&/^68(?:\.\d+)?$/.test(x.text));
        if(rowsInput){
          await press(rowsInput);
          if(!(await read()).focus?.inputType)await b.click(center(rowsInput.box),{clickCount:2});
          if(!(await read()).focus?.inputType){
            // The slider can keep its text field behind a real hit layer until Tab focus.
            const key=await b.js('document.activeElement?.tagName');
            if(key==='INPUT')await b.key('Tab');
          }
          if((await read()).focus?.fieldContext==='Rows')await b.key('a','KeyA',mod);
          const selected=(await read()).focus?.fieldContext==='Rows'&&await b.js('document.activeElement.matches("input") && ((document.activeElement.selectionStart===0 && document.activeElement.selectionEnd===document.activeElement.value.length) || document.activeElement.type==="number")');
          report.rowsEdit={selected,startFocus:(await read()).focus};
          if(selected) {
            await b.cdp('Input.insertText',{text:'34'});
            await b.key('Enter');await settle(600);
            const edited=await record('gallery-rows-34');
            report.rowsDelta=diff(loadedStep.shot,edited.shot);
            await undo();
            const rowsUndo=await record('gallery-rows-undo');
            report.rowsUndo={keptCard:isShader(rowsUndo.s),values:rowsUndo.s.card?.controls.flatMap(x=>x.inputType?[x.value]:[])??[]};
            await tryCopy('rows-undo');
            await redo();await settle();await tryCopy('rows-34');
          }
        }
        const object=(await read()).card?.controls.find(x=>x.hit&&!x.disabled&&exact(x,'Object'));
        if(object){
          await press(object);await record('gallery-u-backdrop-object');await tryCopy('texture-object');
          await undo();await record('gallery-u-backdrop-undo');await tryCopy('texture-undo');
        }
      } else report.galleryError=galleryApplied.s.body.split('\n').find(t=>t.includes('Failed to import'))??null;
    }
    if(goodDialog(await read())) {
      await b.key('Escape');await record('gallery-escape');
    }
    if(mode==='reviewed-static')await gate.offline();
    assert(scope!=='catalog','the reviewed catalog sample was not applied');
    if(textureProbe)assert.fail(report.galleryState.interactionError??report.galleryError??'ASCII Echo did not reach the loaded card');
    report.complete=true;
  } catch(error) {
    report.error=error.message;
    await record('stopped').catch(()=>{});
  } finally {
    report.inputs=await b.js('window.r196Input?.slice(-120)??[]').catch(()=>[]);
    report.fileChooserEvents=fileEvents;
    report.network=await gate.result();
    report.browser=(await b.cdp('Browser.getVersion')).product;
    const receipt=textureProbe?textureProbe.compactJson(textureProbe.textureReceipt(report)):JSON.stringify(report,null,2);
    await writeFile(join(out,'receipt.json'),receipt+'\n');
  }
});
if(report.error){console.error(report.error);process.exitCode=1;}
console.log(JSON.stringify({out,route:report.route,steps:Object.keys(report.steps),complete:report.complete??false}));
