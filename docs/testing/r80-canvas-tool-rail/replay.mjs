#!/usr/bin/env node
// CanvasKit pixels, the real semantic mirror, and trusted Chrome input.
// Only a disposable daemon, Chrome profile and synthetic deck are used.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {ink} from '../r69-slides-framing/optics.mjs';

const [bundle, output, mode = 'verify'] = process.argv.slice(2);
assert(bundle && output && ['baseline','verify','verify-scale'].includes(mode),
  'Usage: node replay.mjs /staged/web-package /new-output [baseline|verify|verify-scale]');
const verify = mode !== 'baseline';
const scaleEnabled = mode === 'verify-scale';
const out = resolve(output);
await mkdir(out);
const digest = createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
const views = [['wide',1298,1029],['narrow',820,900]];
const point = ([x,y,w,h]) => [x+w/2,y+h/2];
const phase = {};
const slots = [
  ['Sidebar',4],['Move',48],...(scaleEnabled ? [['Move Tools',76,12]] : []),
  ['Rectangle',92],['Primitives',120,12],['Pen',136],['Text',168],
  ['Frame',200],['Comment mode',232],['Hand',264],['Variables',296],['Find layers',328],['Command palette',372],
];
const telemetry = (l) => l.filter(n=>n.parent==='3000'||n.id==='3000'||n.name==='Sidebar');
const walk = function* (nodes) {
  for (const node of nodes??[]) { yield node; yield* walk(node.children); }
};
const nearColor = (actual, expected, label) => assert(actual.every((c,i)=>Math.abs(c-expected[i])<=2),
  label+': '+actual.join(',')+' vs '+expected.join(','));
const pick = (image,x,y) => [...image.pixel(Math.floor(x*2),Math.floor(y*2))];
let browser;
await withDaemon(bundle, false, base => withChrome(async b => {
  browser = await b.cdp('Browser.getVersion');
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.r80Events=[];
    for (const type of ['pointermove','pointerdown','pointerup','keydown','focusin']) addEventListener(type,e=>
      r80Events.push({type,key:e.key,x:e.clientX,y:e.clientY,trusted:e.isTrusted,
        target:e.target.getAttribute?.('aria-label'), focus:document.activeElement.getAttribute('aria-label')}),true);
  `});
  for (const [name,w,h] of views) {
    await b.size(w,h,2);
    const nav = await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
    assert(!nav.errorText,nav.errorText);
    const list = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=e.dataset.opBounds?.split(',').map(Number)??[];
      return {id:e.dataset.opA11yId, name:e.getAttribute('aria-label'), role:e.getAttribute('role'),
        expanded:e.getAttribute('aria-expanded'), pressed:e.getAttribute('aria-pressed'), tab:e.tabIndex,
        selected:e.getAttribute('aria-selected'),
        shortcut:e.getAttribute('aria-keyshortcuts'), parent:e.parentElement.dataset.opA11yId,
        box:x===undefined?null:[x,y,r-x,b-y]};
    })`);
    const match = async (labelOrId, role) => (await list())
      .find(n=>(n.id===labelOrId||n.name===labelOrId)&&(!role||n.role===role));
    const hit = async (labelOrId,role='button') => b.click(point((await until(()=>match(labelOrId,role),labelOrId)).box));
    const focus = () => b.js('document.activeElement.dataset.opA11yId');
    const waitFocus = id => until(async()=>await focus()===id, 'real DOM focus '+id);
    const pressed = (label, value) => until(async()=>{
      const e = await match(label,'button');
      return e?.pressed===String(value) && e;
    }, label+' pressed='+value);
    const png = async state => {
      await b.stable();
      const bytes = Buffer.from(await b.shot(),'base64');
      await writeFile(join(out,`${name}-${state}.png`),bytes);
      return {bytes, image:screenPng(bytes)};
    };
    const doc = async () => (await get(base,'/api/mcp/document')).document;
    await until(()=>match('Sidebar'),'file-bound CanvasKit editor',20000);
    const moved = async x => (await match('3000')).box[0] === x;
    if (!await moved(394)) await hit('Sidebar');
    await until(()=>moved(394),'expanded rail settled');
    // Initial wasm mount may already paint a default Frame before the daemon
    // supplies the design. Do not mistake that frame for the scratch deck.
    await until(()=>match('R48 A','treeitem'),'synthetic deck loaded on canvas',20000);
    // Establish visible artwork at each width, even when the previous
    // lane's camera was restored by the daemon across navigation.
    if (!await match('Present','button')) await hit('Slides');
    await until(()=>match('Present','button'),'actual Slides footer for the witness');
    await hit('R48 C','treeitem');
    await until(async()=>(await match('R48 C','treeitem'))?.selected==='true','C selected for the camera witness')
      .catch(async error=>{
        await writeFile(join(out,`${name}-witness-failure.json`),JSON.stringify({nodes:await list(),inputs:await b.js('r80Events')},null,2));
        await png('witness-failure');
        throw error;
      });
    await delay(430);
    await b.key('Escape');
    await until(async()=>(await match('R48 C','treeitem'))?.selected==='false','clear the witness selection');
    const original = await doc();
    assert(original.pages[0].children.some(n=>n.id==='r48-a'));
    await b.move([w*.48,5]);
    const idle = await png('expanded');
    assert.equal(idle.image.width,w*2);
    assert.equal(idle.image.height,h*2);
    const toolbar = (await match('3000')).box;
    const framePoint = [toolbar[0]+18,toolbar[1]+214];
    await b.move(framePoint);
    await delay(300);
    const hover = await png('frame-hover');
    const start = telemetry(await list());
    const [x,y] = toolbar;
    const samples = {surface:pick(idle.image,x+7,y+83), active:pick(idle.image,x+18,y+50),
      outline:pick(idle.image,x+18,y+48.5), band:pick(idle.image,x+18,y+0.5),
      hover:pick(hover.image,x+18,y+202), unhovered:pick(idle.image,x+18,y+202)};
    if (verify) {
      assert.deepEqual(toolbar,[394,(h-404)/2,36,404]);
      for (const [label,dy,dh=28] of slots) {
        const e = start.find(n=>n.name===label);
        assert.equal(e?.role,'button',label+' reachable');
        assert.equal(e.tab,0,label+' keyboard reachable');
        assert.deepEqual(e.box,[x+4,y+dy,28,dh],label+' shared slot');
      }
      assert.deepEqual(start.filter(e=>e.parent==='3000').map(e=>e.name),slots.slice(1).map(([label])=>label));
      assert(!start.some(n=>n.name==='Scale'));
      if (!scaleEnabled) assert(!start.some(n=>n.name==='Move Tools'));
      nearColor(samples.surface,[39,39,42],'rail surface');
      nearColor(samples.active,[46,46,50],'selected Move wash');
      nearColor(samples.outline,[63,63,70],'inner active stroke');
      nearColor(samples.band,[55,57,63],'inner band stroke');
      nearColor(samples.hover,[55,55,58],'hovered Frame wash');
      nearColor(samples.unhovered,[39,39,42],'hover does not bleed outside Frame');
      assert.equal((await pressed('Move',true)).shortcut,'V');
    }
    await hit('Sidebar');
    await until(()=>moved(8),'closed rail settled');
    await b.move([w*.48,5]);
    const closed = await png('closed');
    const end = telemetry(await list());
    const view = [w,h,2];
    const mask = {left:460,top:100,right:w-20,bottom:h-150};
    const beforeCamera = ink(idle.bytes,view,mask), afterCamera = ink(closed.bytes,view,mask);
    assert(Object.keys(beforeCamera).length, 'a synthetic board is visible in the shared camera sample');
    assert.deepEqual(afterCamera,beforeCamera,'visible document pixels stay pinned when Sidebar closes');
    const result = phase[name] = {view,start,end,samples,camera:{mask,expanded:beforeCamera,closed:afterCamera}};
    if (verify) {
      for (const item of start) {
        const closedItem = end.find(n=>n.id===item.id);
        assert.deepEqual(closedItem.box,[item.box[0]-386,...item.box.slice(1)],item.name+' follows the sidebar');
      }
      await hit('Frame');
      await pressed('Frame',true);
      if (scaleEnabled) {
        const disclosure = await match('Move Tools','button');
        await b.click([26,y+82]);
        const scaleRow = async () => (await list())
          .find(n=>n.role?.startsWith('menuitem') && /^Scale\b/.test(n.name));
        await until(scaleRow,'the old Move gap now opens the real Scale row');
        assert(!await match('Primitives','menu'));
        await b.key('Escape');
        await waitFocus(disclosure.id);
        assert(!await scaleRow());
        await hit('Move Tools');
        await b.click(point((await until(scaleRow,'clicks the Scale row')).box));
        const armed = await pressed('Scale',true);
        assert.equal(armed.shortcut,'K');
        await waitFocus(disclosure.id);
        assert(!await scaleRow());
        await b.key('v','KeyV');
        await pressed('Move',true);
        assert.deepEqual(await doc(),original,'arming either tool is not a document edit');
        result.moveTools = {bounds:disclosure.box,scaleShortcut:armed.shortcut};
      } else {
        await b.click([26,y+82]); // Historical negative for the old package only.
        assert.equal((await match('Frame','button')).pressed,'true');
        assert(!await match('Primitives','menu'));
        await b.key('k','KeyK');
        assert.equal((await match('Frame','button')).pressed,'true','no invented Scale shortcut');
      }

      // One physical click opens Primitives and keyboard Escape returns to
      // its actual chevron. Traverse the real controls back to Move.
      await hit('Primitives');
      await waitFocus('71001');
      await delay(170);
      const menu = await match('Primitives','menu');
      assert.deepEqual(menu.box,[50,y+120,185.875,206]);
      await png('primitives');
      await b.key('Escape');
      await waitFocus('71000');
      assert(!await match('Primitives','menu'));
      result.escape = {focus:await focus(),menu:menu.box};
      await b.key('Tab','Tab',8);
      await waitFocus('71002');
      if (scaleEnabled) {
        await b.key('Tab','Tab',8);
        await waitFocus((await match('Move Tools','button')).id);
      }
      await b.key('Tab','Tab',8);
      await waitFocus('71004');
      await b.key('Enter','Enter');
      await pressed('Move',true);
      result.keyboardMove = {focus:await focus(), pressed:(await match('Move','button')).pressed};
      await png('keyboard-move');

      await hit('Comment mode');
      await pressed('Comment mode',true);
      await b.key('v','KeyV');
      await pressed('Comment mode',false);
      await hit('Variables');
      await pressed('Variables',true);
      await hit('Variables');
      await pressed('Variables',false);
      await hit('Find layers');
      await waitFocus('43201');
      await b.key('Escape');
      await until(async()=>!await match('43200'),'Escape closes Find layers');

      // Drive the existing menu by keyboard and prove the resulting edit
      // via the daemon document rather than a transient visual selection.
      await hit('Primitives');
      await waitFocus('71001');
      await b.key('ArrowDown','ArrowDown');
      await b.key('ArrowDown','ArrowDown');
      await waitFocus((await match('Ellipse','menuitem')).id);
      await b.key('Enter','Enter');
      await pressed('Ellipse',true);
      assert(!await match('Primitives','menu'));
      const from = [w*.56,h*.58], to = [from[0]+58,from[1]+44];
      await b.drag(from,to);
      const added = await until(async()=>[...walk((await doc()).pages[0].children)].find(n=>n.type==='ellipse'),
        'real editable Ellipse is present in the daemon document');
      assert(added.width>added.height && added.height>0);
      assert.deepEqual(new Set([...walk((await doc()).pages[0].children)].map(n=>n.id)).size,
        new Set([...walk(original.pages[0].children)].map(n=>n.id)).size+1);
      await png('drawn');
      await b.key('z','KeyZ',2);
      await until(async()=>![...walk((await doc()).pages[0].children)].some(n=>n.id===added.id),'one Undo removes the edit');
      assert.deepEqual(await doc(),original,'one Undo restores the original scene and history boundary');
      await png('undo');
      result.edit = {from,to,added:{id:added.id,type:added.type,width:added.width,height:added.height},oneUndo:true};
    }
    result.trusted = await b.js('r80Events.filter(e=>e.trusted)');
    assert(result.trusted.some(e=>e.type==='pointerdown'));
    if (verify) {
      for (const key of ['Enter','Tab','Escape','ArrowDown','z']) {
        assert(result.trusted.some(e=>e.type==='keydown'&&e.key===key), 'trusted '+key);
      }
    }
    const wasm = b.events.filter(e=>e.method==='Network.responseReceived')
      .map(e=>e.params.response.url).filter(u=>/\.wasm(?:$|\?)/.test(u));
    assert(wasm.some(u=>u.includes('canvaskit')) && wasm.some(u=>u.includes('op_host_web_bg')));
    await writeFile(join(out,'complete.json'),JSON.stringify({mode,digest,browser,wasm,phase},null,2)+'\n');
  }
}));
