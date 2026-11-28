#!/usr/bin/env node
// The candidate runs in an isolated daemon and Chrome profile. All AI routes
// are intercepted at the browser request stage. No provider or real clipboard.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual} from 'node:util';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle, outArg, lane = 'narrow', theme = 'dark', send = 'empty'] = process.argv.slice(2);
const view = {narrow:[820,900,2], wide:[1298,1029,2]}[lane];
assert(bundle && outArg && view && ['dark','light'].includes(theme) && ['empty','pinned'].includes(send),
  'Usage: node candidate-replay.mjs PACKAGE OUT narrow|wide dark|light [empty|pinned]');
const out = resolve(outArg), tag = `${lane}-${theme}${send==='pinned'?'-pinned':''}`;
const fixture = fileURLToPath(new URL('./fixture.op', import.meta.url));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const wasm = join(bundle, 'op_host_web_bg.wasm');
const digest = hash(await readFile(wasm));
const traced = 'draft AB';
const a = 'r110-a', bId = 'r110-b';
const midpoint = ([x,y,w,h]) => [x+w/2,y+h/2];
const close = (actual, expected, detail, tolerance = 0.3) =>
  assert(Math.abs(actual-expected) <= tolerance, `${detail}: expected ${expected}, got ${actual}`);
const modelCatalog = [{provider:'claude-code',builtinProviderId:'r110-test',
  value:'builtin:r110-test:mock',displayName:'r110-mock',providerDisplayName:'R110 interception only'}];

// Read where the disposable fixture actually painted, not a guessed camera.
function layerPoint(png, rgb) {
  const im = screenPng(png), dpr = view[2];
  const bounds = [Infinity,Infinity,-1,-1];
  for (let y=65*dpr; y<(view[1]-90)*dpr; y+=4) {
    for (let x=10*dpr; x<(view[0]-10)*dpr; x+=4) {
      if (!im.pixel(x,y).every((channel,i)=>channel===rgb[i])) continue;
      bounds[0]=Math.min(bounds[0],x); bounds[1]=Math.min(bounds[1],y);
      bounds[2]=Math.max(bounds[2],x); bounds[3]=Math.max(bounds[3],y);
    }
  }
  if (!(bounds[2]-bounds[0]>10*dpr && bounds[3]-bounds[1]>10*dpr)) return null;
  return [(bounds[0]+bounds[2])/(2*dpr),(bounds[1]+bounds[3])/(2*dpr)];
}

function glyphWitness(png, rect) {
  const im = screenPng(png), dpr = view[2], rgb = theme==='dark'?200:2;
  const [x,y,,h] = rect;
  let pixels=0;
  for (let py=Math.ceil(y*dpr); py<(y+h)*dpr; py++) {
    for (let px=Math.ceil((x+2)*dpr); px<(x+15)*dpr; px++) {
      if (im.pixel(px,py).every(c=>Math.abs(c-rgb)<12)) pixels++;
    }
  }
  assert(pixels>10, 'a layer glyph actually paints in the inline footprint');
  return pixels;
}

await mkdir(out,{recursive:true});
await withDaemon(bundle,false,async (base,file)=>{
  assert.notEqual(new URL(base).port,'4310');
  const asset = await fetch(base+'/pkg/op_host_web_bg.wasm');
  assert(asset.ok);
  assert.equal(hash(Buffer.from(await asset.arrayBuffer())),digest);
  const onDiskBefore=hash(await readFile(file));

  await withChrome(async chrome=>{
    await chrome.size(...view);
    await chrome.cdp('Network.setBlockedURLs',{urls:['https://*/*','http://127.0.0.1:9/*']});
    await chrome.cdp('Fetch.enable',{patterns:[{urlPattern:'*/api/ai/*',requestStage:'Request'}]});
    await chrome.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
      if(location.origin===${JSON.stringify(base)}) {
        window.r110={writes:[],events:[]};
        Object.defineProperty(Clipboard.prototype,'writeText',{configurable:true,value(text){
          r110.writes.push({text,active:navigator.userActivation.isActive});return Promise.resolve();
        }});
      }`});
    assert(!(await chrome.cdp('Page.navigate',{url:`${base}/?locale=en-US&theme=${theme}`})).errorText);
    const author = async () => (await get(base,'/api/mcp/document')).document;
    const original = await author();
    const authorHash = hash(JSON.stringify(original));
    const layers = () => chrome.js(`[...document.querySelectorAll('#op-accesskit-7000 [role="note"]')].map(e=>{
      const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
      return {label:e.getAttribute('aria-label'),box:[x,y,r-x,b-y],tag:e.tagName,tab:e.tabIndex};
    })`);
    const nodes = () => chrome.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),box:[x,y,r-x,b-y]};
    })`);
    const by = key => until(async()=>(await nodes()).find(n=>n.id===key||n.label===key),String(key),12000);
    const dock = async () => (await by(7000)).box;
    const select = async want => until(async()=>{
      const got = (await get(base,'/api/mcp/selection')).selectedIds;
      return got.length===want.length && want.every(id=>got.includes(id)) && got;
    },'canvas selection '+want);
    const meta = await chrome.js('navigator.platform.includes("Mac")')?4:2;
    const ime = () => chrome.js(`(()=>{
      const e=document.getElementById('op-ime-input');
      return {focused:e===document.activeElement,left:parseFloat(e.style.left)||0,
        top:parseFloat(e.style.top)||0};
    })()`);
    const focus = () => until(async()=>{const active=await ime();return active.focused&&active;},'draft IME');
    const handled = new Set(), intercepted = [], trace = {};
    let mockEnabled = false;
    async function drainAi() {
      for (const item of chrome.events.filter(e=>e.method==='Fetch.requestPaused')) {
        const {requestId,request} = item.params;
        if (handled.has(requestId)) continue;
        handled.add(requestId);
        const {pathname,origin}=new URL(request.url);
        assert.equal(origin,base);
        if (request.method==='GET' && pathname==='/api/ai/models') {
          await chrome.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,
            responseHeaders:[{name:'content-type',value:'application/json'}],
            body:Buffer.from(JSON.stringify(modelCatalog)).toString('base64')});
          continue;
        }
        // Fulfill locally, never continue a paused AI route to the daemon.
        const isMock=mockEnabled && request.method==='POST' && pathname==='/api/ai/standard';
        if (!isMock) {
          await chrome.cdp('Fetch.failRequest',{requestId,errorReason:'BlockedByClient'});
          assert.fail('Unexpected AI route '+request.method+' '+pathname);
        }
        await chrome.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,
          responseHeaders:[{name:'content-type',value:'text/event-stream'}],
          body:Buffer.from('data: {"type":"done"}\n\n').toString('base64')});
        const json = JSON.parse(request.postData ??
          (await chrome.cdp('Network.getRequestPostData',{requestId:item.params.networkId})).postData);
        intercepted.push({method:request.method,path:pathname,user:json.user,selectedIds:json.selectedIds,
          documentMatches:isDeepStrictEqual(json.document,original)});
      }
      return intercepted.length;
    }
    const settle = async () => { await delay(100); await chrome.stable(); await drainAi(); };
    const expectLabels = want => until(async()=>{
      const got = await layers();
      return JSON.stringify(got.map(n=>n.label))===JSON.stringify(want) && got;
    },'inline labels '+JSON.stringify(want),2800);
    async function take(name, want, {selection, focused=false, picture=false}={}) {
      await settle();
      const row = trace[name] = {tokens:await expectLabels(want),dock:await dock(),ime:focused?await focus():await ime()};
      if (selection) row.selection=await select(selection);
      for (const token of row.tokens) {
        assert.equal(token.tab,-1);
        assert.notEqual(token.tag,'BUTTON');
        close(token.box[3],16,name+' footprint');
      }
      if (picture) {
        const png=await chrome.shot();
        await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(png,'base64'));
        if (name==='single') row.glyphInk=glyphWitness(png,row.tokens[0].box);
      }
      return row;
    }
    async function key(name, virtual) {
      for (const type of ['rawKeyDown','keyUp']) {
        await chrome.cdp('Input.dispatchKeyEvent',{type,key:name,code:name,windowsVirtualKeyCode:virtual});
      }
      await settle();
    }
    const insert = async text => {await chrome.cdp('Input.insertText',{text});await settle();};
    const afterToken = async () => {
      const [x,y,w,h]=(await layers()).at(-1).box;
      await chrome.click([x+w+5,y+h/2]);
      return focus();
    };
    const eachText = async expected => {
      const oldCount=await chrome.js('r110.writes.length');
      await chrome.key('a','KeyA',meta);
      await chrome.key('c','KeyC',meta);
      const receipt=await until(()=>chrome.js(`r110.writes[${oldCount}]`),'private clipboard receipt');
      assert.equal(receipt.text,expected);
      assert.equal(receipt.active,true);
      return receipt.text;
    };

    try {
      await until(async()=>(await nodes()).find(n=>n.role==='treeitem' && n.label==='Second Rectangle'),'scratch layers loaded',12000);
      await drainAi();
      if ((await by(3010)).box[0]>200) {
        await chrome.click(midpoint((await by('Sidebar')).box));
        await until(async()=>(await by(3010)).box[0]===12,'closed sidebar');
      }
      // Select a structured mock model through the actual composer. A paused
      // request is never continued to the daemon, even if dispatch regresses.
      await chrome.click(midpoint((await by('Choose model')).box));
      const option=await until(async()=>{
        await drainAi();
        return (await nodes()).find(n=>n.label==='r110-mock'&&n.role==='option');
      },'mock catalog option');
      await chrome.click(midpoint(option.box));
      await settle();
      const [first,baseSecond]=await until(async()=>{
        const painted=await chrome.shot();
        const first=layerPoint(painted,[226,113,154]), second=layerPoint(painted,[36,168,105]);
        return first && second && [first,second];
      },'two painted scratch rectangles',8000);
      const blank=[view[0]*0.25,view[1]*0.68];
      await chrome.js(`for(const type of ['pointerdown','pointerup','keydown','keyup','beforeinput','input','compositionstart','compositionend'])
        addEventListener(type,e=>r110.events.push({type,key:e.key??null,inputType:e.inputType??null,trusted:e.isTrusted,
          x:e.clientX??null,y:e.clientY??null,shift:e.shiftKey??null,composing:e.isComposing??null,
          target:e.target.id||null}),true)`);
      await chrome.click(first);
      const single=await take('single',['Rectangle'],{selection:[a],picture:true});
      const second=await until(async()=>layerPoint(await chrome.shot(),[36,168,105]),
        'second scratch rectangle remains visible after Inspector opens');
      trace.canvasWitness={first,beforeInspector:baseSecond,afterInspector:second};
      close(single.tokens[0].box[0],single.dock[0]+41,'single position');
      close(single.tokens[0].box[1],single.dock[1]+12.55,'single position y');
      close(single.tokens[0].box[2],77.06,'single Inter label width',3);
      close(single.dock[3],44,'R94 compact height');

      const after=await afterToken();
      await key('Delete',46);
      const forward=await take('after-forward-delete',['Rectangle'],{selection:[a],focused:true});
      close(forward.ime.left,after.left,'forward delete leaves the trailing caret');
      await key('Backspace',8);
      const removed=await take('removed-empty',[],{selection:[a],focused:true,picture:true});
      assert(after.left-removed.ime.left>55,'IME follows the removed token to the row start');
      await key('Backspace',8);
      await insert(traced);
      await chrome.click(first);
      await take('same-selection-click',[],{selection:[a]});
      await chrome.click(blank);
      await take('clear-selection',[],{selection:[]});
      await chrome.click(first);
      const reselected=await take('reselect-with-text',['Rectangle'],{selection:[a]});
      close(reselected.tokens[0].box[0]-reselected.dock[0]-41,49.91,'live token after authored text',3);
      await chrome.click(blank);
      await take('clear-with-live',[],{selection:[]});
      await chrome.click(first);
      await chrome.cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'Shift',code:'ShiftLeft',
        windowsVirtualKeyCode:16,modifiers:8});
      await chrome.click(second,{modifiers:8});
      await chrome.cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Shift',code:'ShiftLeft',
        windowsVirtualKeyCode:16,modifiers:0});
      const multi=await take('multi',['2 nodes'],{selection:[a,bId],picture:true});
      close(multi.tokens[0].box[2],68.05,'multi Inter label width',3);
      const inputStart=multi.dock[0]+41;
      const [tx,ty,,th]=multi.tokens[0].box;
      await chrome.click([inputStart+(tx-inputStart)*.57,ty+th/2]);
      await key('Backspace',8);
      const ordinary=await take('ordinary-backspace',['2 nodes'],{selection:[a,bId],focused:true});
      assert(ordinary.tokens[0].box[0]<tx,'ordinary backspace reduced text width before the atom');
      ordinary.clipboard=await eachText('draf AB');
      await afterToken();
      await key('Backspace',8);
      await take('remove-only-multi',[],{selection:[a,bId],focused:true,picture:true});
      await chrome.key('z','KeyZ',meta);
      const undo=await take('draft-undo',['2 nodes'],{selection:[a,bId],focused:true,picture:true});
      close(undo.ime.left,undo.tokens[0].box[0]+undo.tokens[0].box[2],'undo restores the trailing caret',1.5);
      undo.clipboard=await eachText('draf AB');
      await key('Backspace',8);
      await take('select-all-backspace',[],{selection:[a,bId],focused:true,picture:true});
      await key('Backspace',8);

      await chrome.click(blank);
      await take('clear-after-range',[],{selection:[]});
      await chrome.click(first);
      await take('new-single',['Rectangle'],{selection:[a]});
      await afterToken();
      await insert(' tail');
      await chrome.click(blank);
      await take('clear-after-typing',['Rectangle'],{selection:[]});
      await chrome.click(second);
      const ordered=await take('pinned-and-live',['Rectangle','Second Rectangle'],{selection:[bId],picture:true});
      const [origin,,width]=ordered.tokens[0].box;
      close(ordered.tokens[1].box[0]-origin-width,21.58,'authored tail between the two atoms',3);
      const requestWitness={method:'POST',path:'/api/ai/standard',user:'tail',
        selectedIds:[a,bId],documentMatches:true};
      if (send==='pinned') {
        await afterToken();
      } else {
        await chrome.click(midpoint(ordered.tokens[0].box));
        await take('old-chip-range',['Rectangle','Second Rectangle'],{selection:[bId],focused:true});
        await key('Backspace',8);
        const only=await take('only-new-live',['Second Rectangle'],{selection:[bId],focused:true,picture:true});
        only.clipboard=await eachText(' tail');
        await key('Backspace',8);
        await take('explicit-empty-before-turn',[],{selection:[bId],focused:true});
        await insert('only author ');
        await chrome.cdp('Input.imeSetComposition',{text:'文',selectionStart:1,selectionEnd:1});
        await insert('文');
        requestWitness.user='only author 文';
        requestWitness.selectedIds=[];
      }
      assert.equal(hash(JSON.stringify(await author())),authorHash,'daemon author bytes before mock');
      assert.equal(hash(await readFile(file)),onDiskBefore,'scratch source bytes before mock');

      mockEnabled = true;
      if(send==='empty') {
        // Use the actual Send button after the CDP IME composition. Native
        // Enter can still belong to the IME on the same composition turn.
        const [x,y,w,h]=await dock();
        close(h,44,'single-line send dock');
        trace.sendPoint=[x+w-21,y+h-22];
        await chrome.click(trace.sendPoint);
      } else {
        await chrome.key('Enter','Enter');
      }
      await until(drainAi,'intercepted local Standard request',4500);
      mockEnabled = false;
      assert.deepEqual(intercepted,[requestWitness]);
      await select([bId]);
      assert.equal(hash(JSON.stringify(await author())),authorHash,'daemon author bytes after mock');
      assert.equal(hash(await readFile(file)),onDiskBefore,'scratch source bytes after mock');
      assert.equal(hash(await readFile(wasm)),digest,'candidate bytes are unchanged');
      const events=await chrome.js('r110.events');
      assert(events.length>45 && events.every(e=>e.trusted || e.type==='compositionend'));
      if (send==='empty') {
        assert(events.some(e=>e.type==='compositionstart'&&e.trusted) && events.some(e=>e.type==='compositionend'));
      }
      console.log(tag,{digest,steps:Object.keys(trace).length,trustedEvents:events.filter(e=>e.trusted).length,
        otherCompositionEnds:events.filter(e=>!e.trusted&&e.type==='compositionend').length,intercepted});
    } catch (error) {
      trace.failure={message:String(error),tokens:await layers().catch(()=>null),
        selection:await get(base,'/api/mcp/selection').catch(()=>null)};
      await writeFile(join(out,`${tag}-failure.png`),Buffer.from(await chrome.shot(),'base64'));
      throw error;
    } finally {
      await writeFile(join(out,`${tag}.json`),JSON.stringify({digest,view,theme,send,authorHash,onDiskBefore,
        trace,intercepted,events:await chrome.js('window.r110?.events ?? []')},null,2)+'\n');
    }
  });
},fixture);
