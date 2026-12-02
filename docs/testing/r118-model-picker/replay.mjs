#!/usr/bin/env node
// Run against a read-only prebuilt package with a private fixture, not a preview.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork, localBoot } from './network.mjs';

const [bundle, output, mode='baseline', lane='narrow', theme='dark', catalog='empty'] = process.argv.slice(2);
const view={narrow:[820,900,2],wide:[1298,1029,2]}[lane];
assert(bundle&&output&&view&&process.env.OPENPENCIL_REPLAY_DAEMON&&['baseline','candidate'].includes(mode)&&
  ['light','dark'].includes(theme)&&['empty','saved'].includes(catalog),
  'Set OPENPENCIL_REPLAY_DAEMON and run: node replay.mjs PACKAGE OUT baseline|candidate narrow|wide dark|light empty|saved');
const out=resolve(output), tag=[mode,lane,theme,catalog].join('-');
const [w,h]=view;
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const sha256=digest(await readFile(join(bundle,'op_host_web_bg.wasm')));
const baselineHash='8ec92e18270880040b4eaea0cf8319ec79018fa2ab28bbc3d36915aabc8f93ca';
if(mode==='baseline')assert.equal(sha256,baselineHash);
else assert.notEqual(sha256,baselineHash,'pass a built candidate');
const fixture=fileURLToPath(new URL('../r82-scale-tool/fixture.op',import.meta.url));
const center=([x,y,width,height])=>[x+width/2,y+height/2];
const [piano,cello]=['r118-piano','r118-cello'];
const [imageA,imageB]=['R118 image A','R118 image B'];
const [idA,idB]=['igp-1','igp-2'];
const credentialFixture={
  version:2,
  builtin_agents:[{
    id:'builtin-r118-fixture',preset:'custom',display_name:'R118 fixture',kind:'openai-compat',enabled:true,
    api_key:'r118-placeholder-not-a-credential',model:piano,models:[piano,cello],base_url:'http://127.0.0.1:9/v1',
  }],
  image_gen_profiles:[[idA,imageA],[idB,imageB]].map(([id,name])=>({
    id,name,provider:'custom',api_key:'r118-placeholder-not-a-credential',base_url:'http://127.0.0.1:9/v1',model:'not-dialed',
  })),
  active_image_gen_profile_id:idA,openverse_oauth:null,
};
const storage='openpencil-rust-web-credentials::anon';
await mkdir(out,{recursive:true});

await withDaemon(bundle,false,async (base,file)=>{
  assert(!['4310','4311','4312'].includes(new URL(base).port));
  const response=await fetch(base+'/pkg/op_host_web_bg.wasm');
  assert(response.ok);
  assert.equal(digest(Buffer.from(await response.arrayBuffer())),sha256);
  const doc=()=>get(base,'/api/mcp/document').then(r=>r.document);
  const author=digest(JSON.stringify(await doc())), disk=digest(await readFile(file));
  await withChrome(async b=>{
    await b.size(...view);
    await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
    const gate=await guardNetwork(b,localBoot(base));
    if(catalog==='saved')await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
      if(location.origin===${JSON.stringify(base)}) localStorage.setItem(${JSON.stringify(storage)}, ${JSON.stringify(JSON.stringify(credentialFixture))});`});
    const steps={};
    let error;
    const nodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),dom:e.id,role:e.getAttribute('role'),label:e.getAttribute('aria-label'),
        value:e.getAttribute('aria-valuetext')??e.value??null,description:e.getAttribute('aria-description'),
        disabled:e.getAttribute('aria-disabled'),popup:e.getAttribute('aria-haspopup'),checked:e.getAttribute('aria-checked'),
        expanded:e.getAttribute('aria-expanded'),selected:e.getAttribute('aria-selected'),controls:e.getAttribute('aria-controls'),
        option:e.getAttribute('aria-activedescendant'),box:[x,y,r-x,b-y],active:e===document.activeElement,parent:e.parentElement.id};
    })`);
    const by=async (key,role)=>until(()=>find(key,role),`${key} ${role??''}`,12000);
    const find=async (key,role)=>(await nodes()).find(e=>(e.label===key||e.id===key)&&(!role||role===e.role));
    const tap=async (key,role)=>b.click(center((await by(key,role)).box));
    const sel=ids=>until(async()=>JSON.stringify((await get(base,'/api/mcp/selection')).selectedIds)===JSON.stringify(ids),'selection '+ids);
    const activeEdit=()=>until(()=>b.js("document.activeElement.id==='op-ime-input'&&!document.activeElement.hasAttribute('data-op-a11y-id')"),'draft IME');
    const key=async (key,code=key,vk)=> {
      if(!vk)return b.key(key,code);
      for(const type of ['rawKeyDown','keyUp'])await b.cdp('Input.dispatchKeyEvent',{type,key,code,windowsVirtualKeyCode:vk});
    };
    const insert=text=>b.cdp('Input.insertText',{text});
    const record=async (name,png=false)=>{
      await b.stable();
      const all=await nodes();
      const box=all.find(e=>e.role==='dialog'&&e.label==='Choose model')?.box;
      const popup=all.find(e=>e.role==='menu'&&e.label==='Image model')?.box;
      steps[name]=all.filter(e=>e.active||[7000,43000].includes(e.id)||['option','menuitemradio'].includes(e.role)||e.role==='note'&&e.parent==='op-accesskit-7000'||
        ['Choose model','Models','Search models...','No models found','Image model','SVG provider','Add more providers',
          'Connect more models…','No image models configured','Image generation settings'].includes(e.label));
      if(png&&box){
        const left=Math.max(0,Math.min(box[0],popup?.[0]??box[0])-8);
        const top=Math.max(0,Math.min(box[1],popup?.[1]??box[1])-8);
        const right=Math.min(w,Math.max(box[0]+box[2],popup?popup[0]+popup[2]:0)+8);
        const bottom=Math.min(h,box[1]+box[3]+29);
        const shot=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x:left,y:top,width:right-left,height:bottom-top,scale:1}});
        await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(shot.data,'base64'));
      }
    };
    const trigger=()=>by('Choose model','button');
    const opened=async (name,png=false)=>{
      const card=await by('Choose model','dialog');
      const tr=await trigger();
      await until(async()=>(await by('Search models...','combobox')).active,'active search');
      assert.equal(tr.expanded,'true');
      assert.equal(tr.controls,card.dom);
      assert.equal(card.box[2],240);
      assert.equal(card.box[0]+card.box[2],tr.box[0]+tr.box[2]);
      assert.equal(card.box[1]+card.box[3],tr.box[1]-4);
      if(mode==='candidate'){
        if(catalog==='empty')assert.equal(card.box[3],170);
        assert.equal((await by('Image model','button')).popup,'menu');
        assert.equal((await by('SVG provider','button')).disabled,'true');
        await by('Add more providers','button');
      }else{
        if(catalog==='empty')assert.equal(card.box[3],120);
        assert(!await find('Image model')&&!await find('SVG provider'));
      }
      await record(name,png);
    };
    const open=async (name,png=true)=>{await tap('Choose model','button');await opened(name,png);};
    const escape=async()=>{await key('Escape');await activeEdit();assert.equal((await trigger()).expanded,'false');};
    const imageBox=async()=>{
      const menu=await by('Image model','menu');
      const [px,,pw]=(await by('Choose model','dialog')).box;
      const [mx,,mw]=menu.box;
      assert.equal(mx>px,px+pw+2+mw+2<=w,'side menu flips when right-hand space runs out');
    };
    const draftTab=async()=>{
      await activeEdit();await key('Tab');
      await until(async()=>(await by(43000)).active,'Run Settings after draft');
      await key('Tab');await until(async()=>(await trigger()).active,'Choose model after Run Settings');
    };
    const draftPixels=async(name)=>{
      const [x,y,width,height]=(await by(7000)).box;
      await b.stable();
      const bytes=Buffer.from((await b.cdp('Page.captureScreenshot',{format:'png',
        clip:{x:x+4,y:y+10,width:width-8,height:height-50,scale:1}})).data,'base64');
      if(name) await writeFile(join(out,`${tag}-${name}.png`),bytes);
      return digest(bytes);
    };
    const identity=()=>b.js(`document.activeElement.getAttribute('aria-label')`);
    const caret=()=>b.js(`(()=>{const e=document.getElementById('op-ime-input');return [e.style.left,e.style.top]})()`);
    const activeImage=()=>b.js(`JSON.parse(localStorage.getItem(${JSON.stringify(storage)})||'{}').active_image_gen_profile_id`);
    const settingsPixels=async()=>{
      const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x:24,y:60,width:w-48,height:340,scale:1}});
      return Buffer.from(data,'base64');
    };

    try {
      assert(!(await b.cdp('Page.navigate',{url:`${base}/?theme=${theme}&locale=en-US`})).errorText);
      await by('R82 Rectangle');
      await b.js(`window.r118=[];for(const type of ['pointerdown','pointerup','keydown','keyup','beforeinput','focusin'])
        addEventListener(type,e=>{if(e.isTrusted)r118.push({type,key:e.key??null,label:e.target.getAttribute('aria-label')})},true);`);
      if((await by(3010)).box[0]>200)await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]===12,'collapsed Layers');
      await sel([]);await open('blank');
      if(mode==='candidate'){
        const imagePoint=center((await by('Image model','button')).box);
        const clickAtImage=async()=>{await b.down(imagePoint);await b.up(imagePoint);};
        await b.move(imagePoint);await imageBox();await record('blank-image',true);
        assert.equal(await identity(),'Search models...','hover must not move focus out of saved-model search');
        await clickAtImage();
        await until(async()=>!await find('Image model','menu'),'pointer closes just the image menu');
        assert.equal((await trigger()).expanded,'true');
        assert.equal(await identity(),'Search models...','pointer close leaves search in focus');
        await clickAtImage();await imageBox();
        await b.click([w*.2,h*.6]);await activeEdit();
        assert.equal((await trigger()).expanded,'false');
      }else await escape();
      await insert('R118 no-layer draft\nsecond line');
      await until(async()=>(await by(7000)).box[3]>60,'painted draft without a layer');
      await open('draft-no-layer');await escape();
      const selectMod=await b.js('navigator.platform.includes("Mac")')?4:2;
      await b.key('a','KeyA',selectMod);await key('Backspace','Backspace',8);
      await until(async()=>(await by(7000)).box[3]===44,'cleared first scratch draft');

      await tap('Sidebar');await until(async()=>(await by(3010)).box[0]>200,'expanded Layers');
      await b.stable();
      await tap('R82 Rectangle');await sel(['r82-box']);
      await tap('Sidebar');await until(async()=>(await by(3010)).box[0]===12,'collapsed Layers again');
      await open('selected');await escape();
      await insert('R118 offline draft\nsecond line');
      await until(async()=>(await by(7000)).box[3]>60,'painted multiline draft');
      await key('ArrowLeft','ArrowLeft',37);
      await b.stable();const anchor=await caret();
      assert(anchor.every(v=>v.endsWith('px')),'real draft IME caret anchor');
      await draftTab();const pixels=await draftPixels('before-draft');
      await key('Enter','Enter',13);await opened('selected-draft',true);
      await insert(catalog==='saved'?'cello':'only in search 文');
      await until(async()=>(await by('Search models...','combobox')).value===(catalog==='saved'?'cello':'only in search 文'),'query value');
      if(catalog==='saved'){
        const option=await by(cello,'option');assert(!await find(piano,'option'));
        await key('ArrowDown','ArrowDown',40);
        await until(async()=>(await by('Search models...','combobox')).option===option.dom,'saved text model highlight');
        await key('Enter','Enter',13);await activeEdit();
        assert.equal((await trigger()).description,cello);
      }else{
        await by('No models found','status');
        await key('Enter','Enter',13);assert.equal((await trigger()).expanded,'true');await escape();
      }
      await b.stable();assert.deepEqual(await caret(),anchor,'text chooser restores the caret anchor');
      await draftTab();assert.equal(await draftPixels('after-search'),pixels,'saved-model search must not change the draft paint');
      await key(' ','Space',32);await opened('space-open');
      assert.equal((await by('Search models...','combobox')).value,'');
      if(mode==='candidate'){
        await tap('SVG provider','button');
        assert(!await find('Image model','menu') && (await trigger()).expanded==='true');
        await key('Tab');await until(async()=>await identity()==='Image model','keyboard reaches the image row');
        await key(' ','Space',32);await imageBox();await record('image-open',true);
        if(catalog==='empty')await by('No image models configured','status');
        await key('Escape');assert.equal((await trigger()).expanded,'true','Escape closes only child before main');
        await until(async()=>await identity()==='Image model','focus restored to Image model');
        await key(' ','Space',32);await by('Image model','menu');
        if(catalog==='saved'){
          await by(imageA,'menuitemradio');await by(imageB,'menuitemradio');await key('ArrowDown','ArrowDown',40);
          await key('Enter','Enter',13);await activeEdit();
          await until(async()=>await activeImage()===idB,'saved local image preference');
          await open('image-choice-reopen');
          assert.equal((await by('Image model','button')).description,imageB);
          assert.equal((await trigger()).description,cello,'image choice must not change the text chat model');
          await b.move(center((await by('Image model','button')).box));await imageBox();
          assert.equal((await by(imageB,'menuitemradio')).checked,'true');
          await tap(imageA,'menuitemradio');await activeEdit();
          await until(async()=>await activeImage()===idA,'saved local image preference restored');
          await open('image-pointer-reopen');
          assert.equal((await by('Image model','button')).description,imageA);
        }else{
          await key('Escape');
        }
      }
      await escape();await b.stable();assert.deepEqual(await caret(),anchor,'dismiss restores the caret anchor');
      await draftTab();
      assert.equal(await draftPixels(),pixels,'picker focus, Escape and choices leave draft pixels unchanged');
      await sel(['r82-box']);
      const blank=[w*.2,h*.7];await b.click(blank);await sel([]);
      await open('pinned-after-clear');
      const providerFooter=mode==='candidate'?'Add more providers':'Connect more models…';
      const beforeSettings=digest(await settingsPixels());
      if(mode==='candidate'&&catalog==='empty'){
        await b.move(center((await by('Image model','button')).box));await imageBox();
        await tap('Image generation settings','menuitem');
      }else{
        await tap(providerFooter,'button');
      }
      await until(async()=>!await find('Choose model','dialog'),'settings closes picker');
      await delay(350);await b.stable();
      const afterSettings=await settingsPixels();
      assert.notEqual(digest(afterSettings),beforeSettings,'settings paints a new surface');
      await writeFile(join(out,`${tag}-settings.png`),afterSettings);
      await record('settings');
      assert.equal(digest(JSON.stringify(await doc())),author,'picker and draft never edit the authored document');
      assert.equal(digest(await readFile(file)),disk);
    }catch(e){error=e;await record('error').catch(()=>{});}
    const network=gate.result(), input=await b.js('window.r118??[]').catch(()=>[]);
    assert(!network.delivered.some(a=>a[1]!==base||a[2].startsWith('/api/ai/')));
    assert(!network.blocked.some(a=>a[0]==='POST'&&/^\/api\/(?:ai|image)\//.test(a[2])),
      'no send, model discovery or generation attempted');
    await writeFile(join(out,tag+'.json'),JSON.stringify({sha256,view,mode,theme,catalog,steps,network,input,error:error?.message},null,2)+'\n');
    console.log(tag,{steps:Object.keys(steps),input:input.length,blocked:[...new Set(network.blocked.map(a=>a[2]))],error:error?.message});
    if(error)throw error;
  });
},fixture);
