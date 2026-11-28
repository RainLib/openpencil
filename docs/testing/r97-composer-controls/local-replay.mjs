#!/usr/bin/env node
// Probe the provided package, never the user's running editor. No files chosen or prompts sent.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';

const [bundle, dir] = process.argv.slice(2);
assert(bundle && dir, 'Usage: node local-replay.mjs WEB_PACKAGE OUT');
assert(process.env.OPENPENCIL_REPLAY_DAEMON, 'Set OPENPENCIL_REPLAY_DAEMON to the parent release daemon');
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const sha256 = digest(await readFile(join(bundle, 'op_host_web_bg.wasm')));
const fixture = fileURLToPath(new URL('../r82-scale-tool/fixture.op', import.meta.url));
const out = resolve(dir);
await mkdir(out, { recursive:true });
const mid = ([x,y,w,h]) => [x+w/2, y+h/2];

for (const [lane,w,h] of [['narrow',820,900],['wide',1298,1029]]) {
  await withDaemon(bundle, false, async base => {
    assert.notEqual(new URL(base).port, '4310');
    const wasm = await fetch(base + '/pkg/op_host_web_bg.wasm');
    assert(wasm.ok);
    assert.equal(digest(Buffer.from(await wasm.arrayBuffer())), sha256, 'served package SHA matches disk');
    await withChrome(async b => {
      await b.size(w,h,2);
      await b.cdp('Page.setInterceptFileChooserDialog', { enabled:true });
      assert(!(await b.cdp('Page.navigate', { url:base+'/?theme=dark&locale=en-US' })).errorText);
      const nodes = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
        const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
        return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
          expanded:e.getAttribute('aria-expanded'),pressed:e.getAttribute('aria-pressed'),box:[x,y,r-x,b-y]};
      })`);
      const find = async key => (await nodes()).find(e=>e.id===key || e.label===key);
      const by = key => until(()=>find(key), String(key), 20000);
      const tap = async key => b.click(mid((await by(key)).box));
      const doc = async () => (await get(base, '/api/mcp/document')).document;
      const selection = async () => (await get(base, '/api/mcp/selection')).selectedIds;
      const sel = ids => until(async()=>JSON.stringify(await selection())===JSON.stringify(ids), 'selection '+ids);
      await by('R82 Rectangle');
      const original = await doc();
      await b.js(`window.r97=[];for(const t of ['pointerdown','pointerup','keydown','beforeinput','focusin'])
        addEventListener(t,e=>r97.push({t,key:e.key??null,trusted:e.isTrusted,target:e.target.id}),true);`);
      const chooserModes = () => b.events.filter(e=>e.method==='Page.fileChooserOpened').map(e=>e.params.mode);
      const trace = {};
      const shot = async tag => {
        await delay(300);
        await b.stable();
        const all = await nodes(), dock = await by(7000);
        const state = { dock:dock.box, sidebar:(await by('Sidebar')).box, run:(await by(43000)).box,
          axis:(await by(3010)).box[0], selection:await selection(), focus:await b.js('document.activeElement.id'),
          chooser:chooserModes(),
          dockControls:all.filter(e=>e.id!==7000 && e.box[0]>=dock.box[0] && e.box[1]>=dock.box[1]
            && e.box[0]+e.box[2]<=dock.box[0]+dock.box[2] && e.box[1]+e.box[3]<=dock.box[1]+dock.box[3]).map(e=>[e.role,e.label]),
          popup:all.filter(e=>['menu','dialog','listbox','combobox'].includes(e.role)).map(e=>[e.role,e.label]),
        };
        trace[tag] = state;
        await writeFile(join(out, `${lane}-${tag}.png`), Buffer.from(await b.shot(),'base64'));
        return state;
      };
      const sidebar = async open => {
        const left = (await by(3010)).box[0];
        if ((left > 200)!==open) await tap('Sidebar');
        await until(async()=>((await by(3010)).box[0]>200)===open,'sidebar '+open);
        await delay(260);
      };
      const point = (dock, key) => {
        const [x,y,ww,hh] = dock;
        return [key==='chevron' ? x+ww-48 : x+(key==='add'?19:56), y+hh-22];
      };
      const add = async (tag,dock) => {
        const previous = chooserModes().length;
        await b.click(point(dock,'add'));
        await until(()=>chooserModes().length===previous+1, 'one native file dialog requested by plus');
        return shot(tag);
      };
      const pick = async (...rows) => {
        await sidebar(true);
        const layerTab = await find('Layers');
        if (!await find(rows[0][0]) && layerTab) await b.click(mid(layerTab.box));
        const mod = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
        for (let i=0;i<rows.length;i++) await b.click(mid((await by(rows[i][0])).box), { modifiers:i?mod:0 });
        await sel(rows.map(r=>r[1]));
        await sidebar(false);
      };
      const checkChevron = async (tag,dock) => {
        await b.click(point(dock,'chevron'));
        const result = await shot(tag);
        if (tag==='blank-chevron' && result.axis>200) {
          // The sidebar's visibly empty model pill is a separate route.
          const [x,y,,height] = result.dock;
          await b.click([x+90,y+height-19]);
          await shot('sidebar-model');
        }
        await sidebar(false);
        return result;
      };
      await sidebar(false);
      await sel([]);
      const blank = await shot('blank');
      await checkChevron('blank-chevron', blank.dock);
      await add('blank-add', (await by(7000)).box);
      const rect = ['R82 Rectangle','r82-box'], frame = ['R82 Frame','r82-board'];
      await pick(rect);
      const selected = await shot('selected');
      await checkChevron('selected-chevron', selected.dock);
      const afterAdd = await add('selected-add',(await by(7000)).box);
      await b.click(point(afterAdd.dock,'chip'));
      const oneChip = await shot('selected-chip');
      await sel([rect[1]]);
      assert.equal(oneChip.focus,'op-ime-input');
      const [x,y,width,height] = oneChip.dock;
      await b.click([x+width/2,y+height/2]);
      await until(()=>b.js('document.activeElement.id==="op-ime-input"'),'draft focus before Backspace');
      for (const type of ['rawKeyDown','keyUp']) await b.cdp('Input.dispatchKeyEvent', {
        type,key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8,
      });
      await shot('selected-chip-backspace');
      await sel([rect[1]]);
      await pick(rect,frame);
      const multi = await shot('multi');
      await b.click(point(multi.dock,'chip'));
      const multiChip = await shot('multi-chip');
      await sel([rect[1],frame[1]]);
      if (multiChip.focus !== 'op-ime-input') await b.click(mid(multiChip.dock));
      await until(()=>b.js('document.activeElement.id==="op-ime-input"'),'draft focus');
      await b.cdp('Input.insertText',{text:'R97 scratch draft, never sent'});
      const draft = await shot('draft');
      await checkChevron('draft-chevron',draft.dock);
      assert.deepEqual(await doc(),original,'scratch design unchanged');
      assert.equal(digest(await readFile(join(bundle,'op_host_web_bg.wasm'))),sha256,'parent package stayed stable');
      const input = await b.js('window.r97');
      assert(input.length && input.every(e=>e.trusted));
      await writeFile(join(out,lane+'.json'),JSON.stringify({ view:[w,h,2], sha256, trace, input },null,2)+'\n');
      console.log(lane, { sha256, chooser:chooserModes(), blank:blank.dock, selected:selected.dock,
        chevron:Object.fromEntries(Object.entries(trace).filter(([t])=>t.endsWith('-chevron')).map(([t,s])=>[t,{axis:s.axis,popup:s.popup}])),
        chip:[trace['selected-chip'].focus,trace['multi-chip'].focus] });
    });
  }, fixture);
}
