import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtemp, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const center = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const sourcePath = 'shaders/ascii-echo.glsl';
const missingPath = 'images/r204-missing.png';
const fixtureName = 'r204-synthetic-2x2.png';
const imagePath = `images/${fixtureName}`;
// Authored RGB pixels in row order: red, green, blue, yellow.
const fixture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFElEQVR4nGP4z8DAAMIM////ZwAAHu8E/KPItPcAAAAASUVORK5CYII=', 'base64');
const fixtureRgba = [255,0,0,255, 0,255,0,255, 0,0,255,255, 255,255,0,255];

function inspect() {
  const box = e => {
    const r = e.getBoundingClientRect();
    return [r.x, r.y, r.width, r.height].map(v => +v.toFixed(3));
  };
  const middle = ([x,y,w,h]) => [x+w/2,y+h/2];
  const visible = e => {
    const [x,y,w,h] = box(e);
    return w>1 && h>1 && x+w>0 && y+h>0 && x<innerWidth && y<innerHeight &&
      getComputedStyle(e).visibility==='visible';
  };
  const all = (root, q) => [...(root?.querySelectorAll(q)??[])].filter(visible);
  const label = e => e.getAttribute('aria-label') || e.title || e.innerText?.trim() || '';
  const describe = e => {
    if(!e)return null;
    const bounds = box(e), top = document.elementFromPoint(...middle(bounds));
    return {box:bounds, tag:e.tagName, role:e.getAttribute('role')||undefined,
      label:label(e).slice(0,100)||undefined, tip:e.title||undefined, hit:e.contains(top),
      pressed:e.hasAttribute('aria-pressed')?e.getAttribute('aria-pressed')==='true':undefined,
      expanded:e.hasAttribute('aria-expanded')?e.getAttribute('aria-expanded')==='true':undefined,
      state:e.dataset.state, placeholder:e.getAttribute('placeholder')||undefined,
      value:e.matches('input')?e.value:undefined,
      readOnly:e.matches('input')?e.readOnly:undefined,
      disabled:e.disabled||e.getAttribute('aria-disabled')==='true'||undefined};
  };
  const dialogs = all(document,'[role=dialog]');
  const card = dialogs.find(e=>e.innerText?.includes('Use paper colour')&&e.innerText.includes('u_backdrop'));
  const inputs = all(card,'input');
  const buttons = all(card,'button');
  const leaf = (root, text) => all(root,'div,span,p,label').find(e=>!e.childElementCount&&e.innerText?.trim()===text);
  const input = text => inputs.find(e=>e.placeholder===text);
  const source = input('Shader path or URL'), path = input('Image path or URL');
  const icon = (nodes,name) => nodes.find(e=>e.querySelector('.lucide-'+name));
  const near = e => e?buttons.filter(n=>Math.abs(box(n)[1]-box(e)[1])<1):[];
  const mode = name => buttons.find(e=>e.hasAttribute('aria-pressed')&&label(e)===name);
  const inkAndPaper = buttons.filter(e=>e.getAttribute('aria-haspopup')==='dialog'&&e.hasAttribute('aria-expanded'));
  const colors = Object.fromEntries(['Ink','Paper'].map((name,i)=>{
    const swatch = inkAndPaper[i];
    const hex = swatch&&inputs.find(e=>Math.abs(box(e)[1]+4-box(swatch)[1])<1);
    return [name,{swatch:describe(swatch), hex:describe(hex)}];
  }));
  const colorTrigger = inkAndPaper.find(e=>e.getAttribute('aria-expanded')==='true');
  const popup = colorTrigger&&document.getElementById(colorTrigger.getAttribute('aria-controls'));
  let popover = null;
  if(popup&&visible(popup)){
    const [x,y,w,h] = box(popup), [a,b,c,d] = box(card);
    const left = Math.max(x,a), top = Math.max(y,b);
    const overlap = [left,top,Math.max(0,Math.min(x+w,a+c)-left),Math.max(0,Math.min(y+h,b+d)-top)];
    const stack = document.elementsFromPoint(...middle(overlap));
    const popButtons = all(popup,'button');
    const regions = all(popup,'div,canvas').filter(e=>{
      const [,,width,height] = box(e);
      return width>=190&&width<=210&&(height>=170&&height<=185||height>=14&&height<=18);
    });
    const region = (isPlane)=>describe(regions.find(e=>e.contains(document.elementFromPoint(...middle(box(e))))&&(box(e)[3]>100)===isPlane));
    popover = {dialog:describe(popup), portalled:!card.contains(popup),
      side:popup.dataset.side, align:popup.dataset.align,
      centerOffsetFromSwatch:+(middle(box(popup))[0]-middle(box(colorTrigger))[0]).toFixed(3),
      gapAboveSwatch:+(box(colorTrigger)[1]-(y+h)).toFixed(3), overlap,
      overlapHit:popup.contains(stack[0]), shaderInOverlapStack:stack.some(e=>e===card||card.contains(e)),
      picker:region(true), hue:region(false), pipette:describe(icon(popButtons,'pipette')),
      format:describe(popButtons.find(e=>e.getAttribute('role')==='combobox')),
      channels:all(popup,'input').map(describe), options:all(document,'[role=option]').map(describe)};
  }
  const unavailable = leaf(card,"Couldn't load image"), noImage = leaf(card,'No image');
  const img = all(card,'img').find(e=>e.currentSrc.startsWith('blob:'));
  const preview = path?describe(img??(unavailable??noImage)?.parentElement):null;
  // Only report scoped sidebar state, not the signed-out chat suggestions.
  const nav = ['Chat','Layers','Libraries','Files'].map(name=>all(document,'button').find(e=>label(e)===name));
  const openNav = nav.filter(e=>e&&describe(e).hit).map(label);
  const active = document.activeElement;
  return {online:navigator.onLine, card:describe(card), dialogCount:dialogs.length,
    sidebar:{buttons:openNav, layers:all(document,'[role=treeitem]').filter(e=>describe(e).hit).length},
    source:{path:describe(source), locate:describe(icon(near(source),'folder-search')), upload:describe(icon(near(source),'upload')),
      used:describe(leaf(card,'Used in this file')), filename:describe(buttons.find(e=>label(e)==='ascii-echo.glsl'))},
    sampler:{label:describe(leaf(card,'u_backdrop')), modes:Object.fromEntries(['Image','Background','Object'].map(n=>[n,describe(mode(n))])),
      path:describe(path), locate:describe(icon(near(path),'folder-search')), upload:describe(icon(near(path),'upload')), preview,
      display:img?'blob':unavailable?'Couldn\'t load image':noImage?'No image':path?'unresolved':null,
      media:img?{size:[img.naturalWidth,img.naturalHeight],complete:img.complete,scheme:'blob',objectFit:getComputedStyle(img).objectFit}:null,
      pathRowButtons:near(path).map(describe)},
    colors, popover,
    focus:active===document.body?{tag:'BODY'}:describe(active)};
}

function locateTooltip([x,y]) {
  const walk = document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
  for(let n=walk.nextNode();n;n=walk.nextNode()){
    if(n.nodeValue.trim()!=='Show in folder')continue;
    let fallback=null;
    for(let e=n.parentElement,i=0;e&&i<5;e=e.parentElement,i++){
      const r=e.getBoundingClientRect(), style=getComputedStyle(e);
      if(r.width<40||r.width>200||r.height<12||r.height>60||style.visibility!=='visible'||
        Math.abs(r.x+r.width/2-x)>70||Math.abs(r.y+r.height/2-y)>70)continue;
      const tip={label:n.nodeValue.trim(),box:[r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3)),
        role:e.getAttribute('role')??e.querySelector('[role=tooltip]')?.getAttribute('role')??null};
      fallback??=tip;
      if(style.backgroundColor!=='rgba(0, 0, 0, 0)')return tip;
    }
    if(fallback)return fallback;
  }
  return null;
}

async function verifiedResponse(b, expected) {
  assert.equal(expected.origin+expected.path,`https://app.pen.dev/goodies/shader-library/assets/${sourcePath.split('/').at(-1)}`);
  const received = await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&
    e.params.response.url===expected.origin+expected.path),'original ASCII Echo response');
  const {requestId,response,type} = received.params;
  await until(()=>b.events.some(e=>e.method==='Network.loadingFinished'&&e.params.requestId===requestId),'original ASCII Echo complete');
  const {body,base64Encoded} = await b.cdp('Network.getResponseBody',{requestId});
  const bytes = Buffer.from(body,base64Encoded?'base64':'utf8');
  assert.equal(response.status,200);
  assert.equal(response.mimeType,expected.mime);
  assert.equal(bytes.length,expected.bytes);
  assert.equal(sha(bytes),expected.sha256);
  return {origin:expected.origin,path:expected.path,status:response.status,mime:response.mimeType,bytes:bytes.length,sha256:sha(bytes),type};
}

async function accessible(b, target, semantic='button,input,[role=option],[role=combobox]') {
  if(!target?.hit)return target;
  const p = center(target.box);
  const {result} = await b.cdp('Runtime.evaluate',{expression:
    `(() => { const e=document.elementFromPoint(${p});return e?.closest(${JSON.stringify(semantic)})??e; })()`});
  if(!result.objectId)return target;
  try {
    const {nodes} = await b.cdp('Accessibility.getPartialAXTree',{objectId:result.objectId,fetchRelatives:false});
    const n = nodes[0];
    return {...target,ax:n?{role:n.role?.value,name:n.name?.value??'',ignored:n.ignored}:null};
  } finally {
    await b.cdp('Runtime.releaseObject',{objectId:result.objectId});
  }
}

function localEvents(b, offset) {
  const events = b.events.slice(offset);
  const errors = events.filter(e=>e.method==='Log.entryAdded'&&e.params.entry.level==='error')
    .map(e=>e.params.entry.text).filter(text=>/^Not allowed to load local resource: file:\/\/\/[^/]+\/(?:shaders\/ascii-echo\.glsl|images\/r204-(?:missing|synthetic-2x2)\.png)$/.test(text))
    .map(text=>text.replace(/file:\/\/\/[^/]+\//,'file:///<scratch-doc>/'));
  return {chooser:events.filter(e=>e.method==='Page.fileChooserOpened').map(e=>e.params.mode),
    newWindow:events.some(e=>e.method==='Page.windowOpen'), navigation:events.some(e=>e.method==='Page.frameNavigated'),
    localResourceErrors:[...new Set(errors)]};
}

function canvasDiff(a,z,area,dpr) {
  const [left,top,right,bottom] = area, before = screenPng(a), after = screenPng(z);
  let changed=0,samples=0;
  for(let y=top;y<bottom;y+=2)for(let x=left;x<right;x+=2){
    const p=before.pixel(x*dpr,y*dpr), q=after.pixel(x*dpr,y*dpr);
    if(p.some((c,i)=>Math.abs(c-q[i])>12))changed++;
    samples++;
  }
  return {changed,samples};
}

export async function inspectTextures({b,out,lane,view,rect,read,settle,tryCopy,undo,redo,mod,echoAsset}) {
  const result = {asset:await verifiedResponse(b,echoAsset), source:{}, sampler:{}, colors:{}, screenshots:{}};
  await b.cdp('Log.enable');
  const snapshot = () => b.js('('+inspect+')()');
  const wait = (select,name)=>until(async()=>select(await snapshot()),name,6500);
  const hit = (select,name)=>wait(s=>{ const t=select(s);return t?.hit&&!t.disabled&&t; },name);
  const tap = async (target,semantic) => {
    assert(target?.hit&&!target.disabled,'trusted pointer target is hittable');
    const point = center(target.box);
    const control = await accessible(b,target,semantic);
    const offset = await b.js('r196Input.length');
    await b.click(point);
    await settle(275);
    const trusted = await b.js(`r196Input.slice(${offset}).some(e=>e.type==='pointerdown')`);
    assert(trusted);
    return {control,point:point.map(x=>+x.toFixed(3)),trusted};
  };
  const reopen = async ()=>{
    if((await snapshot()).card)return;
    const row = await until(async()=> (await read()).effect?.controls.find(n=>n.tag==='BUTTON'&&n.hit&&n.label==='ascii-echo.glsl'),
      'same synthetic Effects row');
    await b.click(center(row.box));
    await wait(s=>s.card,'same loaded Shader card reopens');
  };
  const copy = async name => {
    for(let i=0;i<2;i++){
      const got=await tryCopy(name);
      await reopen();
      if(got?.observed)return got.effect;
    }
    assert.fail(`no isolated clipboard model for ${name}`);
  };
  const closeSidebar = async ()=>{
    if(!(await snapshot()).sidebar.buttons.includes('Layers'))return;
    const toggle = async()=> (await read()).buttons.find(n=>n.hit&&n.label==='Sidebar');
    let button = await toggle();
    if(!button){
      // At the compact width the open Shader can cover the toggle for the left sidebar.
      await b.key('Escape');
      button=await until(toggle,'sidebar toggle after dismissing Shader');
    }
    await b.click(center(button.box));
    await settle();
    await reopen();
  };
  const shot = async name => {
    const data=await b.shot(), filename=`${lane}-${name}.png`;
    const bytes=Buffer.from(data,'base64');
    const pixelSize=[bytes.readUInt32BE(16),bytes.readUInt32BE(20)];
    assert.deepEqual(pixelSize,view.slice(0,2).map(n=>n*view[2]));
    await writeFile(join(out,filename),bytes);
    result.screenshots[name]={filename,pixels:pixelSize,sha256:sha(bytes)};
    return data;
  };
  const hover = async target=>{
    const p=center(target.box);
    await b.move(p);
    const tooltip=()=>b.js(`(${locateTooltip})(${JSON.stringify(p)})`);
    const first=await until(tooltip,'Show in folder tooltip',2400).catch(()=>null);
    if(!first)return null;
    await settle(240);
    return await tooltip()??first;
  };
  const locate = async (control,key,doShot=false)=>{
    await b.move([view[0]/2,view[1]/2]);
    await settle();
    const target = await hit(control,key+' hit');
    const tip = await hover(target);
    if(doShot)await shot('source-locate');
    const before = await snapshot();
    const offset = b.events.length;
    const click = await tap(target);
    await settle(350);
    const after = await snapshot();
    return {tooltip:tip&&{label:tip.label,box:tip.box,role:tip.role},click,
      sidebarBefore:before.sidebar,sidebarAfter:after.sidebar,cardStayedOpen:Boolean(after.card),
      otherDialogs:after.dialogCount-Number(Boolean(after.card)),events:localEvents(b,offset)};
  };
  const status = s=>({mode:Object.entries(s.sampler.modes).find(([,n])=>n?.pressed)?.[0]??null,
    path:s.sampler.path?.value??null,display:s.sampler.display,locate:Boolean(s.sampler.locate),card:Boolean(s.card)});
  const selectMode = async mode => tap(await hit(s=>s.sampler.modes[mode],mode+' sampler button'));
  const swatch = key=>s=>s.colors[key].swatch;
  const enter = async text => {
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text});
    await settle();
  };

  assert.equal((await snapshot()).online,false,'request gate is offline before probing');
  const baseline = await copy('loaded');
  assert.equal(baseline.url,`file:///<scratch-doc>/${sourcePath}`);
  assert(!('u_backdrop' in baseline.uniforms),'preset uses default background without override');
  await closeSidebar();
  const source = await hit(s=>s.source.locate,'loaded source locate visible after the transient toast');
  const loaded = await snapshot();
  result.source = {card:loaded.card, path:await accessible(b,loaded.source.path),
    used:loaded.source.used, filename:loaded.source.filename, upload:await accessible(b,loaded.source.upload),
    locate:await locate(s=>s.source.locate,'source locate',lane==='wide')};
  assert(source.hit);
  assert.deepEqual(await copy('source-locate'),baseline);
  await closeSidebar();

  const sampler = result.sampler;
  const init = (await snapshot()).sampler;
  sampler.default = {label:init.label,modes:{}};
  for(const [key,c] of Object.entries(init.modes))sampler.default.modes[key]=await accessible(b,c);
  sampler.openImage = await selectMode('Image');
  let s = await wait(s=>s.sampler.display==='No image'&&s,'empty Image state');
  sampler.empty = {path:await accessible(b,s.sampler.path),preview:s.sampler.preview,
    locate:s.sampler.locate,buttons:s.sampler.pathRowButtons,display:s.sampler.display};
  if(lane==='wide')await shot('image-empty');
  const emptyClickStart = b.events.length;
  sampler.empty.previewClick=await tap(s.sampler.preview);
  sampler.empty.previewClick.events=localEvents(b,emptyClickStart);
  sampler.empty.previewClick.after=status(await snapshot());
  assert.equal((await copy('image-empty')).uniforms.u_backdrop,'');
  await closeSidebar();

  sampler.pathEntry = {click:await tap(await hit(s=>s.sampler.path,'Image path input'))};
  assert.equal((await snapshot()).focus.placeholder,'Image path or URL');
  await enter(missingPath);
  sampler.pathEntry.draft = status(await snapshot());
  await b.key('Enter');
  s = await wait(s=>s.sampler.display==="Couldn't load image"&&s,'explicit unresolved path placeholder');
  sampler.pathEntry.committed = {...status(s),field:s.sampler.path,preview:s.sampler.preview};
  sampler.pathEntry.locate=await locate(s=>s.sampler.locate,'missing image locate');
  assert.equal((await copy('image-missing')).uniforms.u_backdrop,`file:///<scratch-doc>/${missingPath}`);
  if((await snapshot()).focus.tag==='INPUT')await b.key('Tab');
  await undo();
  sampler.pathEntry.undo=status(await wait(s=>s.sampler.display==='No image'&&s,'one Undo restores empty Image'));
  assert.equal((await copy('image-missing-undo')).uniforms.u_backdrop,'');
  await closeSidebar();

  const offset = b.events.length;
  const beforeFile=await snapshot();
  const emptyFrame=await b.shot();
  await settle(300);
  const emptyLater=await b.shot();
  sampler.choose = {click:await tap(await hit(s=>s.sampler.upload,'Image file chooser'))};
  const {mode,backendNodeId} = await until(()=>b.events.slice(offset).find(e=>e.method==='Page.fileChooserOpened')?.params,
    'actual single file chooser');
  const {node} = await b.cdp('DOM.describeNode',{backendNodeId});
  const attrs = Object.fromEntries((node.attributes??[]).flatMap((a,i,list)=>i%2?[]:[[a,list[i+1]]]));
  assert.equal(mode,'selectSingle');
  assert.equal(attrs.type,'file');
  assert.equal(attrs.accept,'image/*');
  sampler.choose.input={mode,accept:attrs.accept,type:attrs.type};
  assert.equal(await b.js('navigator.onLine'),false,'no local fixture is delivered before the gate closes');
  const tmp = await mkdtemp(join(tmpdir(),'r204-texture-'));
  try {
    const absolute = join(tmp,fixtureName);
    await writeFile(absolute,fixture,{flag:'wx'});
    const {object} = await b.cdp('DOM.resolveNode',{backendNodeId});
    await b.cdp('Runtime.callFunctionOn',{objectId:object.objectId,functionDeclaration:`function(){
      this.addEventListener('change',e=>{
        window.r204FileChange = {trusted:e.isTrusted, files:[...this.files].map(f=>({name:f.name,size:f.size,type:f.type}))};
      }, {once:true});
    }`});
    await b.cdp('DOM.setFileInputFiles',{backendNodeId,files:[absolute]});
    s=await wait(s=>s.sampler.media?.complete&&s.sampler.media.size[0]===2&&s,'local preview decoded');
    const decoded = await b.js(`(() => {
      const img=[...document.querySelectorAll('[role=dialog] img')].find(i=>i.currentSrc.startsWith('blob:')&&i.naturalWidth===2);
      const canvas=document.createElement('canvas');canvas.width=2;canvas.height=2;
      const c=canvas.getContext('2d');c.drawImage(img,0,0);return Array.from(c.getImageData(0,0,2,2).data);
    })()`);
    assert.deepEqual(decoded,fixtureRgba,'preview decodes exactly our four pixels');
    sampler.choose.selection=await b.js('r204FileChange');
    assert.deepEqual(sampler.choose.selection,{trusted:true,files:[{name:fixtureName,size:fixture.length,type:'image/png'}]});
    sampler.choose.fixture={name:fixtureName,bytes:fixture.length,sha256:sha(fixture),decodedRgba:decoded};
  } finally {
    await rm(tmp,{recursive:true,force:true});
  }
  const appliedFrame=await shot('image-file');
  sampler.populated = {...status(s), preview:await accessible(b,s.sampler.preview,'img'), media:s.sampler.media,
    field:await accessible(b,s.sampler.path),chooser:await accessible(b,s.sampler.upload)};
  const [[left,top],[right,bottom]]=rect;
  const area=[left+28,top+30,Math.min(right-25,s.card.box[0]-10),bottom-24];
  // Sample the interior of the drawn rectangle away from its handles, sidebar and Shader card.
  if(!beforeFile.sidebar.buttons.length&&!s.sidebar.buttons.length&&area[0]<area[2]&&area[1]<area[3])sampler.canvas={area,
    stepCss:2,channelDeltaThreshold:12,emptyMotion:canvasDiff(emptyFrame,emptyLater,area,view[2]),
    afterSelection:canvasDiff(emptyLater,appliedFrame,area,view[2])};
  const filePreviewStart=b.events.length;
  sampler.populated.previewClick=await tap(s.sampler.preview,'img');
  sampler.populated.previewClick.events=localEvents(b,filePreviewStart);
  sampler.populated.previewClick.after=status(await snapshot());
  sampler.populated.locate=await locate(s=>s.sampler.locate,'imported image locate');
  assert.equal((await copy('image-file')).uniforms.u_backdrop,`file:///<scratch-doc>/${imagePath}`);
  await undo();
  sampler.fileUndo=status(await wait(s=>s.sampler.display==='No image'&&s,'Undo removes Image assignment'));
  assert.equal((await copy('image-file-undo')).uniforms.u_backdrop,'');
  await redo();
  sampler.fileRedo=status(await wait(s=>s.sampler.media?.complete&&s,'Redo restores local preview'));
  assert.equal((await copy('image-file-redo')).uniforms.u_backdrop,`file:///<scratch-doc>/${imagePath}`);
  sampler.toBackground={click:await selectMode('Background'),after:status(await snapshot())};
  await copy('back-to-background');
  await closeSidebar();

  const colors = result.colors;
  s = await snapshot();
  colors.default = {extraDialogs:s.dialogCount-1};
  for(const key of ['Ink','Paper'])colors.default[key]={swatch:await accessible(b,s.colors[key].swatch),hex:await accessible(b,s.colors[key].hex)};
  colors.ink={click:await tap(await hit(swatch('Ink'),'Ink swatch'))};
  const colorShape = async ()=>{
    const current=await wait(s=>s.popover&&s,'color dialog visible');
    const {picker,hue,pipette,format,channels,dialog,...geometry}=current.popover;
    return {card:current.card.box,...geometry,dialog,
      picker,hue,pipette:await accessible(b,pipette),format:await accessible(b,format),
      channels:await Promise.all(channels.map(n=>accessible(b,n))), initialFocus:current.focus};
  };
  colors.ink.popup = await colorShape();
  if(lane==='compact')await shot('ink-overlap');
  colors.ink.formatClick = await tap(await hit(s=>s.popover?.format,'real color format combobox'));
  colors.ink.formats = (await wait(s=>s.popover?.options.length&&s.popover.options,'color format options')).map(n=>n.label);
  await b.key('Escape');
  s=await wait(s=>!s.popover?.options.length&&s,'Escape dismisses the format options');
  colors.ink.formatEscape={shaderOpen:Boolean(s.card),popup:Boolean(s.popover)};
  if(!s.popover){
    await reopen();
    await tap(await hit(swatch('Ink'),'reopen Ink after the format menu'));
  }
  colors.ink.redClick = await tap(await hit(s=>s.popover?.channels[0],'first RGBA channel'));
  await enter('30');
  s=await snapshot();
  colors.ink.draft={channel:s.popover.channels[0].value,swatchHex:s.colors.Ink.hex.value};
  await b.key('Enter');
  s=await wait(s=>s.colors.Ink.hex.value!=='57F7FF'&&s,'actual channel edit commits');
  colors.ink.commit={hex:s.colors.Ink.hex.value,channels:s.popover?.channels.map(c=>c.value),popup:Boolean(s.popover)};
  await b.key('Escape');
  s=await wait(s=>s.card&&!s.popover&&s,'Escape dismisses Ink but leaves Shader');
  colors.ink.escape={shaderOpen:Boolean(s.card),popup:Boolean(s.popover),focusBackOnSwatch:s.focus?.state==='closed',hex:s.colors.Ink.hex.value};
  const colorEdited=await copy('ink-edit');
  assert.notEqual(colorEdited.uniforms.u_ink,baseline.uniforms.u_ink);
  await undo();
  colors.ink.undo={hex:(await wait(s=>s.colors.Ink.hex?.value==='57F7FF'&&s,'Undo restores Ink')).colors.Ink.hex.value};
  const colorUndone=await copy('ink-undo');
  assert.equal(colorUndone.uniforms.u_ink,baseline.uniforms.u_ink);
  await closeSidebar();

  colors.paper={click:await tap(await hit(swatch('Paper'),'Paper swatch'))};
  colors.paper.popup=await colorShape();
  colors.paper.toggle=await tap(await hit(swatch('Paper'),'open Paper swatch'));
  s=await snapshot();
  colors.paper.afterToggle={shaderOpen:Boolean(s.card),popup:Boolean(s.popover),hex:s.colors.Paper.hex?.value??null};
  if(s.popover)await b.key('Escape');
  await reopen();
  assert.deepEqual(await copy('paper-toggle'),colorUndone);
  return result;
}

export function textureReceipt(report) {
  const {browser,view,rect,route,error,textureControls,clipboard,network} = report;
  const afterBoot = network.allowed.filter(n=>n.phase!=='boot');
  if(!error&&textureControls)assert.deepEqual(afterBoot,[{phase:'reviewed',method:'GET',
    origin:textureControls.asset.origin,path:textureControls.asset.path,type:'XHR'}]);
  const editResponses = network.editRequests.filter(n=>n.status!==undefined);
  if(!error&&textureControls)assert(editResponses.length===1&&editResponses[0].path===textureControls.asset.path&&editResponses[0].phase==='reviewed');
  return {browser,view,theme:'dark',origin:'https://app.pen.dev',document:'fresh signed-out untitled.pen',
    rect,route,error,scope:'Loaded ASCII Echo — Shader only (effect)', ...textureControls,
    model:clipboard,network:{publicBootGets:network.allowed.length-afterBoot.length,afterBoot,
      responsesDuringOfflineControls:editResponses.filter(n=>n.phase==='offline').length,
      blockedOfflineRequests:network.blocked.filter(n=>n.phase==='offline').length,
      serviceOrProviderResponses:network.serviceOrProviderResponses},complete:Boolean(report.complete&&textureControls&&!error)};
}

export function compactJson(value, depth=0) {
  const flat=JSON.stringify(value);
  if(flat.length<122||value===null||typeof value!=='object')return flat;
  const entries=Object.entries(value).filter(([,v])=>v!==undefined);
  const pad='  '.repeat(depth), next=pad+'  ', array=Array.isArray(value);
  const lines=entries.map(([k,v])=>next+(array?'':JSON.stringify(k)+': ')+compactJson(v,depth+1));
  return (array?'[':'{')+'\n'+lines.join(',\n')+'\n'+pad+(array?']':'}');
}
