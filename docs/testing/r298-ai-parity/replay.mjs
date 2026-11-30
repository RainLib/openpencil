#!/usr/bin/env node
// Disposable packaged editor. No AI request is forwarded to a provider.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [pkg, outArg, lane = 'wide'] = process.argv.slice(2);
const view = {wide: [1298, 1029, 2], narrow: [820, 900, 2]}[lane];
assert(pkg && outArg && view, 'usage: replay.mjs PACKAGE OUTPUT wide|narrow');
const out = resolve(outArg);
const fixture = fileURLToPath(new URL('../r110-draft-context/fixture.op', import.meta.url));
await mkdir(out, {recursive:true});
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const expected = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
const I = 'r110-a', R = 'r110-b', prompt = 'Refine the selected rectangle.';
const model = {provider:'claude-code',builtinProviderId:'r298-fixture',value:'builtin:r298-fixture:fixture',
  displayName:'R298 fixture model',providerDisplayName:'Loopback fixture'};
const member = {sessionId:'r298-fixture-run',index:0};
const team = update => ({team:{v:1,member,kind:'screen_split',...update}});
const events = [
  team({phase:'queued',assignment:{name:'Fixture Agent',color:'#3A92F4',label:'Second Rectangle',tasks:['Second Rectangle'],model:'fixture'}}),
  team({phase:'started'}),
  team({phase:'staged',task:'Uncommitted draft',nodeCount:2}),
  team({phase:'committed',task:'Second Rectangle',nodeCount:1,nodeIds:['removed-node',R]}),
  team({phase:'finished',outcome:'completed',detail:null}),
  {type:'done'},
];
const mid = ([l,t,r,b]) => [(l+r)/2,(t+b)/2];

function locate(shot, rgb) {
  const image = screenPng(shot), dpr = view[2];
  let l = Infinity, t = Infinity, r = -1, b = -1;
  for (let y=64*dpr; y<(view[1]-100)*dpr; y+=4) {
    for (let x=12*dpr; x<(view[0]-12)*dpr; x+=4) {
      if (!image.pixel(x,y).every((c,i)=>c === rgb[i])) continue;
      l=Math.min(l,x); t=Math.min(t,y); r=Math.max(r,x); b=Math.max(b,y);
    }
  }
  return r-l > 12*dpr && b-t > 12*dpr ? [l,t,r,b].map(n=>n/dpr) : null;
}

await withDaemon(pkg, false, async base => {
  const pkgResponse = await fetch(base+'/pkg/op_host_web_bg.wasm');
  assert(pkgResponse.ok);
  assert.equal(digest(Buffer.from(await pkgResponse.arrayBuffer())), expected);
  const original = await get(base, '/api/mcp/document').then(r=>r.document);
  await withChrome(async browser => {
    await browser.size(...view);
    await browser.cdp('Network.setBlockedURLs',{urls:['https://*/*']});
    await browser.cdp('Fetch.enable',{patterns:[{urlPattern:'*/api/ai/*',requestStage:'Request'}]});
    const requests = [], pending = [];
    browser.listen('Fetch.requestPaused', event => pending.push((async () => {
      const {requestId,request} = event;
      const {origin,pathname} = new URL(request.url);
      let body, type;
      if (origin===base && pathname==='/api/ai/models' && request.method==='GET') {
        body=JSON.stringify([model]); type='application/json';
      } else if (origin===base && pathname==='/api/ai/standard' && request.method==='POST') {
        const sent=request.postData ?? (await browser.cdp('Network.getRequestPostData',{requestId:event.networkId})).postData;
        requests.push(JSON.parse(sent));
        body=events.map(data=>`data: ${JSON.stringify(data)}\n\n`).join(''); type='text/event-stream';
      } else if (origin===base && pathname==='/api/ai/skills' && request.method==='GET') {
        body='[]'; type='application/json';
      } else {
        await browser.cdp('Fetch.failRequest',{requestId,errorReason:'BlockedByClient'});
        throw Error(`${request.method} ${pathname} was not expected`);
      }
      await browser.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,
        responseHeaders:[{name:'Content-Type',value:type}],body:Buffer.from(body).toString('base64')});
    })()));
    const nodes = () => browser.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
      id:Number(e.dataset.opA11yId), dom:e.id, label:e.getAttribute('aria-label')??'',
      role:e.getAttribute('role'), box:(e.dataset.opBounds??'').split(',').map(Number)
    }))`);
    const by = (description, match) => until(async()=>(await nodes()).find(match),description,12000);
    const label = (name,role) => by(name,n=>n.label===name&&(!role||n.role===role));
    const selection = async () => (await get(base,'/api/mcp/selection')).selectedIds;
    const select = id => until(async()=>JSON.stringify(await selection())===JSON.stringify([id]),'selection '+id,5000);
    const click = node => browser.click(mid(node.box));
    try {
      assert(!(await browser.cdp('Page.navigate',{url:`${base}/?locale=en-US&theme=dark`})).errorText);
      await label('Second Rectangle','treeitem');
      await click(await label('Rectangle','treeitem'));
      await select(I);
      await click(await label('Chat','button'));
      await click(await label('Choose model','button'));
      await click(await label(model.displayName,'option'));
      const draft=await by('composer',n=>n.id===7000);
      await browser.click([draft.box[2]-36,draft.box[3]-66]);
      await until(()=>browser.js('document.activeElement?.id === "op-ime-input"'),'draft input');
      await browser.cdp('Input.insertText',{text:prompt});
      await browser.key('Enter');
      const request=await until(()=>requests[0],'intercepted Standard send');
      await Promise.all(pending);
      assert.equal(request.user,prompt);
      assert.deepEqual(request.selectedIds,[I]);
      assert.equal(request.model,model.value);
      assert.equal(request.builtinProviderId,model.builtinProviderId);
      assert.equal(requests.length,1);
      const roster=await by('the committed team member', n=>n.role==='button'&&n.label.startsWith('Fixture Agent · Completed'));
      await click(roster);
      const receipt=await by('committed result link',n=>n.role==='link'&&n.label.includes('Second Rectangle'));
      assert(!(await nodes()).some(n=>n.role==='link'&&n.label.includes('Uncommitted draft')));
      const bounds=await until(async()=>locate(await browser.shot(),[36,168,105]),'rendered result layer');
      const crop={x:Math.floor(bounds[0])-7,y:Math.floor(bounds[1])-7,
        width:Math.ceil(bounds[2]-bounds[0])+14,height:Math.ceil(bounds[3]-bounds[1])+14,scale:1};
      const canvas=async()=> (await browser.cdp('Page.captureScreenshot',{format:'png',clip:crop})).data;
      await browser.move([view[0]/2,46]); await browser.stable();
      const before=await canvas();
      await browser.move(mid(receipt.box)); await browser.stable();
      const highlighted=await canvas();
      assert.notEqual(highlighted,before,'hover paints a visible highlight in the result layer footprint');
      assert.deepEqual(await selection(),[I]);
      await writeFile(join(out,`result-hover-${lane}.png`),Buffer.from(await browser.shot(),'base64'));
      await browser.move([view[0]/2,46]); await browser.stable();
      assert.equal(await canvas(),before,'moving off the link removes its canvas highlight');
      await click(receipt);
      await select(R);
      assert.deepEqual(await get(base,'/api/mcp/document').then(r=>r.document),original);
      await writeFile(join(out,`receipt-${lane}.json`),JSON.stringify({wasmSha256:expected,
        originalSelection:request.selectedIds,model:request.model,highlighted:true,selectedByResult:await selection(),providerCalls:0},null,2)+'\n');
    } catch (error) {
      const [dom,image] = await Promise.allSettled([nodes(),browser.shot()]);
      await writeFile(join(out,`failure-${lane}.json`),JSON.stringify({error:error.message,dom,
        selection:await selection(),exceptions:browser.events.filter(e=>e.method==='Runtime.exceptionThrown')},null,2)+'\n');
      if (image.status==='fulfilled') {
        await writeFile(join(out,`failure-${lane}.png`),Buffer.from(image.value,'base64'));
      }
      throw error;
    }
  });
},fixture);
