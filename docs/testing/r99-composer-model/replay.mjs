#!/usr/bin/env node
// Verify a parent-built candidate without the preview daemon, credentials, or sends.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';

const [bundle, output] = process.argv.slice(2);
assert(bundle && output && process.env.OPENPENCIL_REPLAY_DAEMON,
  'Set OPENPENCIL_REPLAY_DAEMON and run: node replay.mjs WEB_PACKAGE OUTPUT');
const out = resolve(output);
await mkdir(out, { recursive:true });
const fixture = fileURLToPath(new URL('../r82-scale-tool/fixture.op', import.meta.url));
const wasm = join(bundle, 'op_host_web_bg.wasm');
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const sha256 = digest(await readFile(wasm));
const center = ([x,y,w,h]) => [x+w/2,y+h/2];
const localProvider = {
  version:2,
  builtin_agents:[{
    id:'builtin-r99-fixture', preset:'custom', display_name:'R99 local fixture', kind:'openai-compat',
    api_key:'r99-test-placeholder-not-a-credential', model:'r99-piano', models:['r99-piano','r99-cello'],
    base_url:'http://127.0.0.1:9/v1', enabled:true,
  }],
  image_gen_profiles:[], active_image_gen_profile_id:null, openverse_oauth:null,
};
const forbidden = ['/api/ai/stream','/api/ai/standard','/api/ai/models/discover','http://127.0.0.1:9/v1/'];

for (const [lane,w,h,blankBox,selectedBox] of [
  ['narrow',820,900,[90.5,844,639,44],[20,844,551,44]],
  ['wide',1298,1029,[329.5,973,639,44],[215,973,639,44]],
]) for (const configured of [false,true]) {
  const tag = `${lane}-${configured?'saved':'empty'}`;
  await withDaemon(bundle, false, async base => {
    assert.notEqual(new URL(base).port,'4310');
    const served = await fetch(`${base}/pkg/op_host_web_bg.wasm`);
    assert(served.ok);
    assert.equal(digest(Buffer.from(await served.arrayBuffer())),sha256);
    await withChrome(async b => {
      await b.size(w,h,2);
      await b.cdp('Network.setBlockedURLs',{urls:forbidden.map(s=>`*${s}*`)});
      if (configured) await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
        if (location.origin === ${JSON.stringify(base)}) localStorage.setItem(
          'openpencil-rust-web-credentials::anon', ${JSON.stringify(JSON.stringify(localProvider))});`});
      assert(!(await b.cdp('Page.navigate',{url:`${base}/?theme=dark&locale=en-US`})).errorText);
      const readNodes = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
        const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
        return {id:Number(e.dataset.opA11yId),dom:e.id,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
          description:e.getAttribute('aria-description'),popup:e.getAttribute('aria-haspopup'),
          expanded:e.getAttribute('aria-expanded'),controls:e.getAttribute('aria-controls'),
          selected:e.getAttribute('aria-selected'),option:e.getAttribute('aria-activedescendant'),
          value:e.value??null,box:[x,y,r-x,b-y],active:e===document.activeElement,
          parent:e.parentElement.id};
      })`);
      const find = async (name,role) => (await readNodes()).find(e=>(e.label===name || e.id===name) && (!role || e.role===role));
      const by = (name,role) => until(()=>find(name,role),`${name} ${role??''}`,15000);
      const tap = async (name,role) => b.click(center((await by(name,role)).box));
      const edit = () => until(()=>b.js(`document.activeElement.id==='op-ime-input' && !document.activeElement.hasAttribute('data-op-a11y-id')`),'draft IME focus');
      const sel = async ids => until(async()=>JSON.stringify((await get(base,'/api/mcp/selection')).selectedIds)===JSON.stringify(ids),'canvas selection '+ids);
      const doc = () => get(base,'/api/mcp/document').then(r=>r.document);
      await by('R82 Rectangle');
      await b.js(`window.r99=[];for(const type of ['pointerdown','pointerup','keydown','keyup','beforeinput','focusin'])
        addEventListener(type,e=>r99.push({type,trusted:e.isTrusted,key:e.key??null,repeat:e.repeat??false,
          id:e.target.id,label:e.target.getAttribute('aria-label')}),true);`);
      if ((await by(3010)).box[0]>200) await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]===12,'collapsed canvas axis');
      const original = await doc();
      const steps = {};
      async function record(name) {
        await b.stable();
        const all = await readNodes();
        steps[name] = all.filter(e=>e.active || [3010,7000,43000].includes(e.id) ||
          ['Choose model','Models','Search models...','No models found'].includes(e.label) || e.role==='option');
        await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(await b.shot(),'base64'));
      }
      const trigger = () => by('Choose model','button');
      const ax = async ({dom}) => {
        const {result} = await b.cdp('Runtime.evaluate',{expression:`document.getElementById(${JSON.stringify(dom)})`});
        try {
          const {nodes} = await b.cdp('Accessibility.getPartialAXTree',{objectId:result.objectId,fetchRelatives:false});
          return nodes.map(v=>({role:v.role?.value, name:v.name?.value, ignored:v.ignored,
            properties:Object.fromEntries((v.properties??[]).map(p=>[p.name,p.value?.value]))}));
        } finally { await b.cdp('Runtime.releaseObject',{objectId:result.objectId}); }
      };
      const open = async (name,dock) => {
        const button = await until(async()=>{const v=await trigger(); return v.expanded==='true' && v;},'expanded model button');
        const dialog = await by('Choose model','dialog');
        const search = await until(async()=>{ const v=await by('Search models...','combobox'); return v.active && v; },'owned search');
        assert.equal(search.dom,'op-ime-input');
        assert.equal(search.parent,dialog.dom);
        assert.equal(button.controls,dialog.dom);
        assert.deepEqual(button.box,[dock[0]+dock[2]-57,dock[1]+dock[3]-(dock[3]>44?28.5:30),18,16]);
        assert.deepEqual(dialog.box.slice(2,3),[240]);
        assert.equal(dialog.box[0]+dialog.box[2],button.box[0]+button.box[2]);
        assert.equal(dialog.box[1]+dialog.box[3],button.box[1]-4);
        assert.deepEqual((await by(7000)).box,dock);
        assert.equal((await by(3010)).box[0],12);
        const native = (await ax(button))[0];
        assert.equal(native.name,'Choose model');
        assert.equal(native.properties.hasPopup,'dialog');
        assert.equal(native.properties.expanded,true);
        await record(name);
        return native;
      };
      const dismiss = async dock => {
        await b.key('Escape','Escape');
        await edit();
        assert.equal((await trigger()).expanded,'false');
        assert(!await find('Choose model','dialog'));
        assert.deepEqual((await by(7000)).box,dock);
      };
      const fromDraft = async () => {
        await edit();
        await b.key('Tab','Tab');
        await until(async()=>(await by(43000)).active,'Run Settings after draft');
        await b.key('Tab','Tab');
        await until(async()=>(await trigger()).active,'Choose model after Run Settings');
      };
      const region = async ([x,y,width,height]) => {
        await b.stable();
        return digest(Buffer.from((await b.cdp('Page.captureScreenshot',{format:'png',
          clip:{x:x+4,y:y+10,width:width-8,height:height-50,scale:1}})).data,'base64'));
      };

      await sel([]);
      assert.deepEqual((await by(7000)).box,blankBox);
      assert.equal((await trigger()).popup,'dialog');
      assert.equal((await trigger()).expanded,'false');
      await tap('Choose model','button');
      const blankAX = await open('blank-open',blankBox);
      if (!configured) await by('No models found','status');
      else await by('r99-piano','option');
      await dismiss(blankBox);

      await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]>200,'sidebar expansion');
      await delay(300);
      await b.stable();
      await tap('R82 Rectangle');
      await sel(['r82-box']);
      await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]===12,'sidebar collapse');
      assert.deepEqual((await by(7000)).box,selectedBox);
      await tap('Choose model','button');
      await open('selected-open',selectedBox);
      await dismiss(selectedBox);
      await b.cdp('Input.insertText',{text:'R99 draft kept offline\nsecond authored line'});
      const draftDock = (await until(async()=>{const v=await by(7000);return v.box[3]>44&&v;} ,'multiline dock')).box;
      await fromDraft();
      const draftPixels = await region(draftDock);
      await b.key('Enter','Enter');
      await open('draft-open',draftDock);
      await b.cdp('Input.insertText',{text:'no-match-文'});
      await until(async()=>(await by('Search models...','combobox')).value==='no-match-文','search only');
      await by('No models found','status');
      await b.key('Enter','Enter');
      assert.equal((await trigger()).expanded,'true','unhighlighted Enter remains in search');
      await record('query-no-match');
      await dismiss(draftDock);
      await fromDraft();
      assert.equal(await region(draftDock),draftPixels,'Escape restored unchanged draft paint and bounds');

      await b.key(' ','Space');
      await open('space-open',draftDock);
      assert.equal((await by('Search models...','combobox')).value,'');
      if (configured) {
        await b.cdp('Input.insertText',{text:'cello'});
        await by('r99-cello','option');
        await until(async()=>!await find('r99-piano','option'),'query filters other saved model');
        await b.key('ArrowDown','ArrowDown');
        await until(async()=>(await by('Search models...','combobox')).option===(await by('r99-cello','option')).dom,'active descendant');
        const enter = {key:'Enter',code:'Enter',windowsVirtualKeyCode:13};
        await b.cdp('Input.dispatchKeyEvent',{...enter,type:'rawKeyDown'});
        await edit();
        // A long press cannot fall into chat send after closing the dialog.
        await b.cdp('Input.dispatchKeyEvent',{...enter,type:'rawKeyDown',autoRepeat:true});
        await b.cdp('Input.dispatchKeyEvent',{...enter,type:'keyUp'});
        assert.equal((await trigger()).description,'r99-cello');
        await fromDraft();
        assert.equal(await region(draftDock),draftPixels,'keyboard choice preserved draft');
        await b.key(' ','Space');
        await open('model-reopen',draftDock);
        assert.equal((await by('r99-cello','option')).selected,'true');
        await tap('r99-piano','option');
        await edit();
        assert.equal((await trigger()).description,'r99-piano');
      } else {
        await dismiss(draftDock);
      }
      await sel(['r82-box']);
      assert.deepEqual(await doc(),original);
      assert.deepEqual((await by(7000)).box,draftDock);
      await delay(120);
      const calls = b.events.filter(e=>e.method==='Network.requestWillBeSent')
        .map(e=>e.params.request.url).filter(url=>forbidden.some(path=>url.includes(path)));
      assert.deepEqual(calls,[],'no chat send, provider request, or model discovery');
      const events = await b.js('r99');
      assert(events.length && events.every(e=>e.trusted));
      await record('returned-to-draft');
      await writeFile(join(out,`${tag}.json`),JSON.stringify({
        view:[w,h,2],configured,sha256,blankAX,draftPixels,steps,events,calls,
      },null,2)+'\n');
      console.log(tag,{sha256,events:events.length,draftDock,calls});
    });
    assert.equal(digest(await readFile(wasm)),sha256,'parent-built package stayed stable');
  }, fixture);
}
