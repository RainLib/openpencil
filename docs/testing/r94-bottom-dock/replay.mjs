#!/usr/bin/env node
// Real CanvasKit paint, browser pointer routing and retained draft. The
// disposable local project has no configured agent and never sends a prompt.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,dir,mode='verify']=process.argv.slice(2);
assert(bundle && dir && ['baseline','verify'].includes(mode), 'Usage: node replay.mjs PACKAGE OUT [baseline|verify]');
const out=resolve(dir), dpr=2;
const fixture=fileURLToPath(new URL('../r82-scale-tool/fixture.op',import.meta.url));
const digest=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
const center=([x,y,w,h])=>[x+w/2,y+h/2];
const approx=(box,expected,label) => box.forEach((n,i)=>assert(Math.abs(n-expected[i])<=0.5,`${label}: ${box} expected ${expected}`));
await mkdir(out,{recursive:true});

for(const [lane,w,h] of [['wide',1298,1029],['narrow',820,900]]) {
  await withDaemon(bundle,false,base=>withChrome(async b=>{
    const view=[w,h,dpr], samples={};
    const nodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
        open:e.getAttribute('aria-expanded'),pressed:e.getAttribute('aria-pressed'),box:[x,y,r-x,b-y]};
    })`);
    const by=id=>until(async()=> (await nodes()).find(n=>n.id===id||n.label===id),String(id));
    const tap=async id=>b.click(center((await by(id)).box));
    // Older pinned binaries marked the disclosure as pressed instead of expanded.
    const inspectorExpanded=async()=>{const button=await by(2010);return button.open??button.pressed;};
    const zoom=async()=> (await by(43510)).label;
    const project=async()=> (await get(base,'/api/mcp/document')).document;
    const focus=()=>b.js('document.activeElement.id');
    const snapshot=async tag=>{
      await delay(285);await b.stable();
      const dock=(await by(7000)).box, status=(await by(6000)).box;
      const setting=(await by(43000)).box;
      const screenshot=await b.shot();
      await writeFile(join(out,`${lane}-${tag}.png`),Buffer.from(screenshot,'base64'));
      const img=screenPng(screenshot);
      const at=(x,y)=>[...img.pixel(Math.round(x*dpr),Math.round(y*dpr))];
      const body=at(dock[0]+dock[2]*.50,dock[1]+5);
      const statusSample=at(status[0]+status[2]-92,status[1]+16);
      const zoomLabel=(await nodes()).find(n=>n.id===43510)?.label??null;
      const saved={dock,status,setting,focus:await focus(),zoom:zoomLabel,body,statusSample};
      samples[tag]=saved;
      return saved;
    };
    const write=async error=>writeFile(join(out,lane+'.json'),JSON.stringify({view,digest,mode,samples,
      interactions:await b.js('window.r94Events ?? []'),error},null,2)+'\n');
    const floor=(right,high=44)=>{
      const width=Math.min(right-40,639);return [(right-width)/2,h-12-high,width,high];
    };
    const moveRight=w-229;
    try {
      await b.size(...view);
      await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
      const row=await by('R82 Rectangle');
      assert.equal(row.role,'treeitem');
      const original=await project();
      await b.js(`window.r94Events=[];for(const type of ['pointerdown','pointerup','keydown','beforeinput'])
        addEventListener(type,e=>window.r94Events.push({type,key:e.key??null,trusted:e.isTrusted}),true);`);
      await b.click(center(row.box));
      await by(2010);
      await tap('Sidebar');
      await until(async()=> (await by(3010)).box[0]<20,'sidebar close');
      const move=await snapshot('move');
      await tap(2010);
      await until(async()=> await inspectorExpanded()==='false','reduce Move Inspector');
      const collapsed=await snapshot('move-inspector-closed');
      await tap(2010);
      await until(async()=> await inspectorExpanded()==='true','reopen Move Inspector');
      if(mode==='verify' && lane==='narrow') {
        // The old underlying percentage button sat at the same point. It
        // must no longer open Zoom or focus the draft from its blank footer.
        const [x,y,,height]=(await by(43510)).box;
        await b.click([x+5,y+height/2]);
        await b.stable();
        assert.equal((await by(43510)).open,'false');
        assert.equal(await zoom(),move.zoom);
        assert.notEqual(await focus(),'op-ime-input');
        await b.click([move.dock[0]+200,move.dock[1]+move.dock[3]/2]);
        await until(async()=>await focus()==='op-ime-input','the draft field itself takes focus');
        await b.key('Escape');
        await until(async()=>await focus()!=='op-ime-input','composer focus released');
      }
      await b.key('k','KeyK');
      await by(2072);
      const scale=await snapshot('scale');
      if(mode==='verify' && lane==='narrow') {
        await b.click([w-24,h-24]);
        await until(async()=>await zoom()!==scale.zoom,'uncovered Zoom In');
      }
      await tap('Sidebar');
      await until(async()=> (await by(3010)).box[0]>200,'sidebar open');
      const sidebar=await snapshot('scale-sidebar-open');
      await tap('Sidebar');
      await until(async()=> (await by(3010)).box[0]<20,'sidebar reclosed');
      const restored=await snapshot('scale-sidebar-closed');
      await b.click(center(restored.dock));
      await until(async()=>await focus()==='op-ime-input','actual canvas draft focus');
      const focused=await snapshot('focused');
      await b.cdp('Input.insertText',{text:'R94 local draft'});
      const drafted=await snapshot('draft');
      for(const n of [2,3,4]) {
        if(mode==='verify' && n<4) {
          await b.key('Enter','Enter',8);
          await b.cdp('Input.insertText',{text:`Line ${n}`});
        } else {
          // Exercise real browser text payload as well as Shift+Enter.
          await b.cdp('Input.insertText',{text:`\nLine ${n}`});
        }
        await snapshot(`draft-${n}-lines`);
      }
      await b.click([w*.63,h*.75]);
      await until(async()=>await focus()!=='op-ime-input','blank canvas releases draft focus');
      const blurred=await snapshot('draft-blurred');
      await tap(43000);
      await by(43001);
      await snapshot('run-settings');
      await b.key('Escape');
      assert.deepEqual(await project(),original,'document is unmodified by ruler, focus, typed draft and popover');
      if(mode==='verify') {
        approx(move.dock,floor(moveRight),'editor with Inspector');
        approx(collapsed.dock,floor(w),'closed Inspector');
        for(const s of [scale,restored,focused,drafted]) approx(s.dock,floor(w),'Scale, focus and single-line draft');
        approx(sidebar.dock,[8,h-99,378,91],'open Sidebar');
        for(const [n,height] of [[2,95.5],[3,115],[4,134.5]]){
          approx(samples[`draft-${n}-lines`].dock,floor(w,height),`draft with ${n} lines`);
        }
        assert.equal(blurred.dock[3],134.5,'four-line draft retained after blur');
        assert.deepEqual(move.body,[39,39,42]);
        assert.deepEqual(focused.body,[39,39,42]);
        approx(focused.setting,[focused.dock[0]+focused.dock[2]-90,focused.dock[1]+10,27,24],'Run settings pointer anchor');
      }
      assert((await b.js('window.r94Events')).every(e=>e.trusted),'only trusted browser events');
      await write(null);
    } catch(error) {
      await write(String(error));throw error;
    }
  }),fixture);
}
