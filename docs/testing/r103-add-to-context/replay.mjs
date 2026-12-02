#!/usr/bin/env node
// Replay real browser input against a supplied package and an isolated managed daemon.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';

const [bundle,dir,mode='verify'] = process.argv.slice(2);
assert(bundle && dir && ['baseline','verify'].includes(mode) && process.env.OPENPENCIL_REPLAY_DAEMON,
  'Set OPENPENCIL_REPLAY_DAEMON and run: node replay.mjs WEB_PACKAGE OUTPUT [baseline|verify]');
const out=resolve(dir), dpr=2;
await mkdir(out,{recursive:true});
const fixture=fileURLToPath(new URL('../r82-scale-tool/fixture.op',import.meta.url));
const wasm=join(bundle,'op_host_web_bg.wasm');
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const sha256=digest(await readFile(wasm));
const center=([x,y,w,h])=>[x+w/2,y+h/2];
const title='Add to context';
const items=['Add image or file','Add from workspace','Choose a style','Pick a skill'];
const forbidden=['/api/ai/stream','/api/ai/standard','/api/ai/models/discover'];
const eqBox=(got,want,label)=>assert(got.length===4 && got.every((v,i)=>Math.abs(v-want[i])<=0.5),
  `${label}: ${got}, expected ${want}`);
const plus=([x,y,w,h])=>[x+7,y+h-(h>44?32.5:34),24,24];

function painted(base64,[x,y,w,h],scheme,hovered) {
  const image=screenPng(base64);
  const surface=scheme==='dark'?[39,39,42]:[255,255,255];
  const outline=scheme==='dark'?[32,32,32]:[228,228,231];
  const active=scheme==='dark'?[63,63,70]:[244,244,245];
  const matches=(a,b)=>a.length===3 && [...a].every((v,i)=>Math.abs(v-b[i])<=2);
  const sample=(dx,dy)=>[...image.pixel(Math.round(dx*dpr),Math.round(dy*dpr))];
  // Two raster slices avoid labels and corner arcs. These prove that the
  // actual painted width/height match the AX geometry, not just the DOM.
  const span=(from,to,pixel)=>{
    const points=[];
    for(let n=Math.round(from*dpr);n<Math.round(to*dpr);n++) if(matches(pixel(n),surface)) points.push(n/dpr);
    assert(points.length,'menu surface visible in the screenshot');
    return [points[0],points.at(-1)+1/dpr];
  };
  const horizontal=span(x,x+w,px=>image.pixel(px,Math.round((y+29)*dpr)));
  const vertical=span(y,y+h,py=>image.pixel(Math.round((x+w-15)*dpr),py));
  const expected=[x+1,x+w-1,y+1,y+h-1];
  eqBox([...horizontal,...vertical],expected,'raster surface extents');
  const strokes=[sample(x+0.5,y+29),sample(x+w-0.5,y+29),sample(x+w-15,y+0.5)];
  for(const rgb of strokes) assert(matches(rgb,outline),`${scheme} outline ${rgb}`);
  const row=sample(x+w-15,y+32+14);
  assert(matches(row,hovered?active:surface),`${scheme} first row fill ${row}`);
  return {horizontal,vertical,strokes,row};
}

for(const [lane,w,h,blankDock,selectedDock] of [
  ['narrow',820,900,[90.5,844,639,44],[20,844,551,44]],
  ['wide',1298,1029,[329.5,973,639,44],[215,973,639,44]],
]) for(const scheme of ['dark','light']) {
  const tag=lane+'-'+scheme;
  await withDaemon(bundle,false,async(base,_file,scratch)=>{
    assert.notEqual(new URL(base).port,'4310');
    const sample=join(scratch,'r103-scratch.svg');
    await writeFile(sample,'<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><rect width="12" height="12" fill="#3966aa"/></svg>\n');
    const served=await fetch(base+'/pkg/op_host_web_bg.wasm');
    assert(served.ok);
    assert.equal(digest(Buffer.from(await served.arrayBuffer())),sha256);
    await withChrome(async b=>{
      const steps={};
      await b.size(w,h,dpr);
      await b.cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:scheme}]});
      await b.cdp('Network.setBlockedURLs',{urls:['https://*/*',...forbidden.map(s=>`*${s}*`)]});
      await b.cdp('DOM.enable');
      await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      assert(!(await b.cdp('Page.navigate',{url:`${base}/?theme=${scheme}&locale=en-US`})).errorText);
      const readNodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
        const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
        const a=s=>e.getAttribute(s);
        return {id:Number(e.dataset.opA11yId),dom:e.id,role:a('role'),label:a('aria-label'),
          description:a('aria-description'),popup:a('aria-haspopup'),expanded:a('aria-expanded'),controls:a('aria-controls'),
          disabled:a('aria-disabled'),selected:a('aria-selected'),tab:a('tabindex'),
          box:[x,y,r-x,b-y],active:e===document.activeElement,parent:e.parentElement.id};
      })`);
      const find=async(name,role)=>(await readNodes()).find(n=>(n.id===name||n.label===name)&&(!role||n.role===role));
      const by=(name,role)=>until(()=>find(name,role),String(name)+' '+(role??''),12000);
      const tap=async(name,role)=>b.click(center((await by(name,role)).box));
      const dock=async()=>(await by(7000)).box;
      const draftFocus=()=>until(()=>b.js(`document.activeElement.id==='op-ime-input' &&
        !document.activeElement.hasAttribute('data-op-a11y-id')`),'draft IME focus');
      const draftAnchor=()=>b.js(`(()=>{const s=document.getElementById('op-ime-input').style;
        return [s.left,s.top,s.transform]})()`);
      const chooser=()=>b.events.filter(e=>e.method==='Page.fileChooserOpened').map(e=>e.params);
      const nextChooser=n=>until(()=>chooser().length===n&&chooser().at(-1),'genuine browser file chooser');
      const sel=ids=>until(async()=>JSON.stringify((await get(base,'/api/mcp/selection')).selectedIds)===JSON.stringify(ids),'selection '+ids);
      const doc=()=>get(base,'/api/mcp/document').then(r=>r.document);
      const screenshot=async name=>{
        await b.stable();
        const s=await b.shot();
        await writeFile(join(out,`${tag}-${name}.png`),Buffer.from(s,'base64'));
        return s;
      };
      const ax=async node=>{
        const {result}=await b.cdp('Runtime.evaluate',{expression:`document.getElementById(${JSON.stringify(node.dom)})`});
        try {
          const {nodes}=await b.cdp('Accessibility.getPartialAXTree',{objectId:result.objectId,fetchRelatives:false});
          const n=nodes[0];
          return {role:n.role?.value,name:n.name?.value,description:n.description?.value,ignored:n.ignored,
            props:Object.fromEntries((n.properties??[]).map(p=>[p.name,p.value?.value]))};
        } finally {await b.cdp('Runtime.releaseObject',{objectId:result.objectId});}
      };
      const assertMenu=async(name,box,initial)=>{
        const root=await by(title,'menu'), trigger=await by(title,'button');
        const rows=(await readNodes()).filter(n=>n.parent===root.dom);
        const anchor=plus(box);
        const expected=[anchor[0],anchor[1]-153,210,149];
        eqBox(trigger.box,anchor,'plus');
        eqBox(root.box,expected,'popup');
        assert.equal(trigger.expanded,'true');
        assert.equal(trigger.popup,'menu');
        assert.equal(trigger.controls,root.dom);
        assert.deepEqual(rows.map(r=>[r.role,r.label,r.disabled]),items.map((label,i)=>['menuitem',label,i%2?'true':null]));
        assert(rows.every(r=>r.tab==='-1'),'menu uses arrow navigation rather than four Tab stops');
        for(const [i,r] of rows.entries()) eqBox(r.box,[expected[0]+5,expected[1]+32+28*i,200,28],r.label);
        await until(async()=>initial==='first'?(await by(items[0],'menuitem')).active:(await by(title,'menu')).active,'menu initial focus');
        const raster=painted(await screenshot(name),expected,scheme,initial==='first');
        steps[name]={dock:box,trigger,root,rows,raster};
        assert.deepEqual(await dock(),box);
        return {trigger,root,rows};
      };
      const dismiss=async box=>{
        await b.key('Escape','Escape');
        await draftFocus();
        assert(!await find(title,'menu'));
        assert.equal((await by(title,'button')).expanded,'false');
        assert.deepEqual(await dock(),box,'closing must not change the dock');
      };
      const pointerOpen=async(name,box)=>{
        const count=chooser().length;
        await b.click(center(plus(box)));
        if(mode==='baseline'){
          const picked=await nextChooser(count+1);
          assert.equal(picked.mode,'selectSingle');
          assert(!await find(title,'button'));
          assert(!await find(title,'menu'));
          steps[name]={dock:box,triggerBounds:plus(box),chooser:picked.mode};
          await screenshot(name);
          return picked;
        }
        const result=await assertMenu(name,box,'root');
        assert.equal(chooser().length,count,'plus should not launch the chooser');
        return result;
      };
      const draftPixels=async ([x,y,w,h])=>{
        await b.stable();
        const rect={x:x+6,y:y+11,width:w-12,height:h-46,scale:1};
        return digest(Buffer.from((await b.cdp('Page.captureScreenshot',{format:'png',clip:rect})).data,'base64'));
      };
      // focus the real draft by pointer before entering any key or text.
      await by('R82 Rectangle');
      await b.js(`window.r103=[];for(const type of ['pointerdown','pointerup','keydown','keyup','beforeinput'])
        addEventListener(type,e=>r103.push({type,trusted:e.isTrusted,key:e.key??null,
          repeat:e.repeat??false,target:e.target.id}),true)`);
      if((await by(3010)).box[0]>200) await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]===12,'collapsed sidebar');
      const original=await doc();
      await sel([]);
      assert.deepEqual(await dock(),blankDock);
      const blank=await pointerOpen('blank-plus',blankDock);
      if(mode==='verify'){
        const a=await Promise.all([blank.trigger,blank.root,...blank.rows].map(ax));
        assert.deepEqual(a.map(n=>[n.role,n.name]),[['button',title],['menu',title],...items.map(label=>['menuitem',label])]);
        assert(a.every(n=>!n.ignored));
        assert.equal(a[0].props.hasPopup,'menu');
        assert.equal(a[0].props.expanded,true);
        for(const i of [3,5]){
          assert.equal(a[i].props.disabled,true);
          assert.equal(a[i].description,'Not available in OpenPencil');
        }
        steps['blank-plus'].ax=a;
        await dismiss(blankDock);
      } else {
        await b.cdp('DOM.setFileInputFiles',{files:[],backendNodeId:blank.backendNodeId});
      }

      await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]>200,'sidebar expansion');
      await delay(300); await tap('R82 Rectangle'); await sel(['r82-box']);
      await tap('Sidebar');
      await until(async()=>(await by(3010)).box[0]===12,'sidebar re-collapse');
      assert.deepEqual(await dock(),selectedDock);
      const selected=await pointerOpen('selected-plus',selectedDock);
      if(mode==='verify'){
        for(const i of [1,3]){
          await b.click(center(selected.rows[i].box));
          assert(await find(title,'menu'));
          assert(!await find(42101));
          assert.equal(chooser().length,0,'unavailable item does not open another flow');
        }
        await b.click([w*.58,h*.63]); // the first outside click only dismisses
        await draftFocus();
        assert(!await find(title,'menu'));
        await sel(['r82-box']);
      } else {
        await b.cdp('DOM.setFileInputFiles',{files:[],backendNodeId:selected.backendNodeId});
      }

      await b.click([selectedDock[0]+230,selectedDock[1]+22]);
      await draftFocus();
      await b.cdp('Input.insertText',{text:'R103 local scratch draft\nSecond offline draft line'});
      const draft=await until(async()=>{const box=await dock();return box[3]>44&&box;},'multiline dock');
      eqBox(draft,[selectedDock[0],h-12-95.5,selectedDock[2],95.5],'multiline R94 dock');
      await b.key('ArrowLeft','ArrowLeft'); await b.key('ArrowLeft','ArrowLeft');
      await b.stable();
      const caret=await draftAnchor();
      const beforeText=await draftPixels(draft);
      const multiline=await pointerOpen('multiline-plus',draft);
      let file;
      if(mode==='verify'){
        await dismiss(draft);
        assert.deepEqual(await draftAnchor(),caret,'an interior draft caret survives pointer Escape');
        await b.key('Tab','Tab',8);
        await until(async()=>(await by(title,'button')).active,'Shift+Tab reaches the floating plus');
        const plainText=await draftPixels(draft);
        await b.key(' ','Space');
        await assertMenu('keyboard-space',draft,'first');
        await b.key('Tab','Tab');
        assert((await by(items[0],'menuitem')).active,'Tab belongs to the open menu');
        await b.key('ArrowDown','ArrowDown');
        await until(async()=>(await by(items[2],'menuitem')).active,'the next usable item is Styles');
        // Printable input belongs to the menu, even in a multiline draft.
        await b.key('x','KeyX');
        await dismiss(draft);
        assert.deepEqual(await draftAnchor(),caret,'keyboard Escape restores the draft caret');
        await b.key('Tab','Tab',8);
        await until(async()=>(await by(title,'button')).active,'plus after Escape');
        assert.equal(await draftPixels(draft),plainText,'search-like input cannot leak to the draft');

        await b.key(' ','Space');
        await until(async()=>(await by(items[0],'menuitem')).active,'first usable row after reopening');
        await b.key('ArrowDown','ArrowDown');
        await until(async()=>(await by(items[2],'menuitem')).active,'Styles row before Enter');
        await b.key('Enter','Enter');
        const styles=await by('Styles','tab').catch(async error=>{
          await screenshot('styles-unexpected');
          await writeFile(join(out,`${tag}-styles-unexpected.json`),JSON.stringify(await readNodes(),null,2));
          throw error;
        });
        assert.equal(styles.selected,'true');
        assert.equal((await by(42101)).role,'dialog');
        assert(!await find(title,'menu'));
        await screenshot('styles');
        await b.key('Escape','Escape');
        await until(async()=>!await find(42101),'Goodies dismissed');
        assert.deepEqual(await dock(),draft);
        assert.equal(await draftPixels(draft),plainText,'opening Styles did not alter draft paint');

        // R99 continues opening its own popup and retaining the same draft.
        await tap('Choose model','button');
        await by('Choose model','dialog');
        assert(!await find(title,'menu'));
        await b.key('Escape','Escape'); await draftFocus();
        assert.deepEqual(await dock(),draft);
        await b.key('Tab','Tab');
        await until(async()=>(await by(43000)).active,'forward Tab still reaches Run Settings');
        await b.key('Tab','Tab');
        await until(async()=>(await by('Choose model','button')).active,'next Tab still reaches Choose model');
        assert.equal(await draftPixels(draft),plainText,'the unaffected model flow kept the draft');

        // Pointer activation cancels a genuine intercepted dialog once.
        await pointerOpen('before-file-cancel',draft);
        await tap(items[0],'menuitem');
        const cancelled=await nextChooser(1);
        await b.cdp('DOM.setFileInputFiles',{files:[],backendNodeId:cancelled.backendNodeId});
        await draftFocus();
        assert.deepEqual(await dock(),draft);
        assert.deepEqual(await draftAnchor(),caret);
        // Then exercise the keyboard route and stage only the generated SVG.
        await b.key('Tab','Tab',8);
        await until(async()=>(await by(title,'button')).active,'plus before attachment');
        await b.key(' ','Space');
        await assertMenu('keyboard-file',draft,'first');
        await b.key('Enter','Enter');
        file=await nextChooser(2);
        assert.equal(file.mode,'selectSingle');
        assert(!await find(title,'menu'));
      } else {
        file=multiline;
        assert.equal(chooser().length,3);
      }
      assert(await b.js(`[...document.querySelectorAll('input[type=file]')].some(e=>e.accept.includes('.svg'))`),
        'existing attachment filter accepts scratch SVG');
      await b.cdp('DOM.setFileInputFiles',{files:[sample],backendNodeId:file.backendNodeId});
      const attached=await until(async()=>{
        const box=await dock();
        return box[3]!==draft[3]&&box;
      },'attachment changes the composer presentation');
      if(mode==='verify') assert(!await find(title,'button'),'reused attachment UI replaces the compact Plus while staged');
      await screenshot('attached');
      await sel(['r82-box']);
      assert.deepEqual(await doc(),original,'the fixture document was not edited or submitted');
      await delay(140);
      const calls=b.events.filter(e=>e.method==='Network.requestWillBeSent').map(e=>e.params.request.url)
        .filter(url=>forbidden.some(path=>url.includes(path)));
      assert.deepEqual(calls,[],'never attempted a send, provider, or discovery request');
      const events=await b.js('window.r103');
      assert(events.length>10 && events.every(e=>e.trusted),'actual browser keyboard, pointer and input events');
      await writeFile(join(out,tag+'.json'),JSON.stringify({mode,view:[w,h,dpr],scheme,sha256,steps,caret,beforeText,
        fileModes:chooser().map(e=>e.mode),attached,calls,events},null,2)+'\n');
      console.log(tag,{sha256,events:events.length,pickers:chooser().length,attached,calls});
    });
  },fixture);
  assert.equal(digest(await readFile(wasm)),sha256,'package left unchanged through replay');
}
