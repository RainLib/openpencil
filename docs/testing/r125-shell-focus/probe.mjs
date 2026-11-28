#!/usr/bin/env node
// Compare real focus and layer-menu placement in protected, disposable editors.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';

const [kind, out, bundle] = process.argv.slice(2);
assert(['pen', 'openpencil'].includes(kind) && out && (kind === 'pen' || bundle));
await mkdir(out, { recursive: true });
const pen = kind === 'pen';
const fixture = fileURLToPath(new URL('../fixtures/editor-ux-pair.op', import.meta.url));
const cases = [[1298, 1029], [820, 760]].filter(([w]) =>
  !process.env.OPENPENCIL_R125_WIDTH || Number(process.env.OPENPENCIL_R125_WIDTH) === w);
assert(cases.length, 'OPENPENCIL_R125_WIDTH is 1298 or 820');

function inspectEditor() {
  const short = value => (value ?? '').trim().replace(/\s+/g, ' ').slice(0, 90);
  const describe = e => {
    if (!e) return null;
    const r = e.getBoundingClientRect();
    const op = e.dataset.opBounds?.split(',').map(Number);
    const box = op ? [op[0], op[1], op[2] - op[0], op[3] - op[1]] : [r.x, r.y, r.width, r.height];
    const css = getComputedStyle(e);
    return { id: e.dataset.opA11yId ?? (e.id || null), tag: e.tagName, role: e.getAttribute('role'),
      name: e.getAttribute('aria-label') ?? short(e.innerText) ?? null, title: e.title || null,
      tabIndex: e.tabIndex, pressed: e.getAttribute('aria-pressed'),
      selected: e.getAttribute('aria-selected'), level: e.getAttribute('aria-level'),
      expanded: e.getAttribute('aria-expanded'), disabled: e.getAttribute('aria-disabled'),
      visible: (op || (css.visibility === 'visible' && css.display !== 'none')) &&
        box[2] > 0 && box[3] > 0 && box[0] + box[2] > 0 && box[1] + box[3] > 0 &&
        box[0] < innerWidth && box[1] < innerHeight,
      box: box.map(v => Math.round(v * 1000) / 1000) };
  };
  const list = sel => [...document.querySelectorAll(sel)].map(describe).filter(n => n.visible);
  const buttons = list('button,[role=button],[role=tab]');
  const menus = [...document.querySelectorAll('[role=menu],[role=dialog]')].map(e => ({
    ...describe(e), items: [...e.querySelectorAll('[role^=menuitem]')].map(item => ({
      ...describe(item), checked: item.getAttribute('aria-checked'),
    })).filter(n => n.visible),
  })).filter(n => n.visible);
  const rows = list('[role=treeitem]');
  const inputs = [...document.querySelectorAll('input')].map(e => ({...describe(e),
    context: short(e.parentElement?.innerText), value: e.value})).filter(n => n.visible);
  let dock = describe(document.querySelector('[data-op-a11y-id="7000"]'));
  const editable = [...document.querySelectorAll('[contenteditable=true]')].find(e=>{
    const v=describe(e); return v.visible&&v.box[0]>=-1&&v.box[1]>innerHeight*.5;
  });
  for(let e=editable;!dock&&e&&e!==document.body;e=e.parentElement) {
    const v=describe(e), style=getComputedStyle(e);
    if(v.box[2]>=110&&v.box[3]>=36&&parseFloat(style.borderRadius)>=10&&/^rgb\(/.test(style.backgroundColor))
      dock=v;
  }
  return { active: describe(document.activeElement), buttons, menus, rows, inputs, dock,
    draftFocused: editable===document.activeElement || document.activeElement?.id==='op-ime-input' };
}

function traceInput() {
  window.r125 = [];
  for (const type of ['keydown', 'pointerdown', 'contextmenu']) {
    addEventListener(type, e => {
      if (!e.isTrusted) return;
      const target = e.target;
      window.r125.push({type, key: e.key, shift: e.shiftKey, at: e.clientX === undefined ? null : [e.clientX, e.clientY],
        role: target.getAttribute?.('role'), name: target.getAttribute?.('aria-label'), a11y: target.dataset?.opA11yId});
    }, true);
  }
}

function capturePenCopy() {
  // Real guest Copy stays inside this fresh page, not the system clipboard.
  window.r125Clipboard = [];
  Object.defineProperty(navigator, 'clipboard', { configurable:true, value:{
    async write(items) {
      for (const item of items) for (const type of item.types) if (type==='text/html')
        window.r125Clipboard.push(await (await item.getType(type)).text());
    },
    async writeText() {},
  } });
}

const middle = ([x,y,w,h]) => [x + w / 2, y + h / 2];
const nameIs = (n,label) => n?.name === label || n?.title === label || n?.id === String(label);
const penBoot = (url, method, type) => publicPenBoot(url,method,type) ||
  (url.origin === 'https://app.pen.dev' && method === 'GET' &&
   /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

async function observe(width, height, base) {
  await withChrome(async b => {
    await b.size(width, height, 2);
    const gate = pen ? await guardNetwork(b, penBoot) : null;
    if (pen) await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${capturePenCopy})()`});
    if (!pen) {
      await b.cdp('Network.setBypassServiceWorker', { bypass: true });
      await b.cdp('Network.setBlockedURLs', { urls: ['https://*/*','ws://*/*','wss://*/*','*/api/ai/*'] });
    }
    const snap = () => b.js(`(${inspectEditor})()`);
    const seek = (name) => until(async () => (await snap()).buttons.find(n => nameIs(n, name)), String(name), 11000);
    const stateReady = pen ? 'location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)' : '!!document.querySelector(\'[data-op-a11y-id="4000"]\')';
    assert(!(await b.cdp('Page.navigate',{ url: base })).errorText);
    await until(() => b.js(stateReady).catch(() => false), 'editor ready', 20000);
    await b.js(`(${traceInput})()`);
    const goodies = () => seek(pen ? 'Goodies' : 42100);
    const sidebar = () => seek(pen ? 'Sidebar' : 3010);
    const settle = async () => { await delay(220); await b.stable(); };
    const pick = row => b.click(middle(row.box));
    const shot = async tag => writeFile(join(out,`${kind}-${width}-${tag}.png`),Buffer.from(await b.shot(),'base64'));
    const tabTrace = async (count, reverse = false) => {
      const steps = [];
      for (let i=0;i<count;i++) {
        await b.key('Tab','Tab',reverse?8:0);
        await b.stable();
        steps.push((await snap()).active);
      }
      return steps;
    };
    const compareDock = async () => {
      const bottom = await snap();
      const zoom = bottom.buttons.find(n => n.id==='43510'||n.name==='Zoom level');
      assert(bottom.dock?.box[2]>0&&zoom, 'collapsed rail exposes dock and zoom');
      const [zx,zy,,zh]=zoom.box;
      const p=[zx+5,zy+zh/2];
      const [x,y,w,h] = bottom.dock.box;
      const underDock=x<p[0]&&p[0]<x+w&&y<p[1]&&p[1]<y+h;
      assert.equal(underDock,width===820,'compare the selected Move overlay before expanding the sidebar');
      const result = {dock:bottom.dock.box,zoom:zoom.box,point:p,underDock,focusBefore:bottom.active};
      if(underDock) {
        if(pen) result.frontTarget=await b.js(`(() => {
          const e=document.elementFromPoint(${p[0]},${p[1]});
          const control=e?.closest('button,[role=button],[contenteditable=true]');
          return {tag:e?.tagName,nearest:control?.tagName??null,
            label:control?.getAttribute('aria-label')??null,editable:control?.isContentEditable??false};
        })()`);
        await b.click(p); await settle();
        const hit=await snap();
        assert(!hit.menus.some(m=>m.id==='43511'||/zoom/i.test(m.name)), 'covered zoom does not open');
        result.focusAfter=hit.active;
        result.draftFocused=hit.draftFocused;
        if(pen || process.env.OPENPENCIL_R125_PASSIVE_DOCK === '1') {
          assert.equal(result.draftFocused,false,'blank footer does not focus the draft');
        } else {
          assert.equal(result.draftFocused,true,'old OpenPencil activates the draft outside its field');
        }
        const text = [x+200,y+h*.5];
        await b.click(text); await settle();
        result.textPoint=text;
        result.textFocused=(await snap()).draftFocused;
        assert.equal(result.textFocused,true,'the actual editable area takes focus');
        await b.click(p); await settle();
        result.focusedBlankClick=(await snap()).draftFocused;
        if(pen || process.env.OPENPENCIL_R125_PASSIVE_DOCK === '1')
          assert.equal(result.focusedBlankClick,false,'blank footer releases existing draft focus');
        console.log(JSON.stringify({kind,width,coveredZoom:result}));
        await b.key('Escape'); await settle();
      }
      await shot('dock-collapsed');
      return result;
    };
    const focus = {};
    const before = await snap();
    focus.initial = before.active;
    focus.visibleControls = before.buttons.filter(n => n.box[1] < 100 || nameIs(n, 'Sidebar'));
    await pick(await goodies());
    await settle();
    const opened = await snap();
    focus.pointerOpened = { active: opened.active, menus: opened.menus };
    assert(opened.menus.some(n => n.role === 'dialog'), 'actual Goodies dialog appears');
    await shot('goodies');
    if(gate) await gate.freeze();
    await b.key('Escape');
    await settle();
    const closed = await snap();
    assert(!closed.menus.some(n => n.role === 'dialog'), 'Escape closes Goodies');
    focus.afterEscape = closed.active;
    focus.forward = await tabTrace(9);
    focus.reverse = await tabTrace(9, true);

    // Test the Enter opener from a real trusted Tab landing, never a JS focus call.
    const isTrigger = async () => nameIs((await snap()).active, pen ? 'Goodies' : 42100);
    for (let i=0;i<32 && !(await isTrigger());i++) {
      await b.key('Tab','Tab');
      await b.stable();
    }
    focus.keyboardReached = await isTrigger();
    if (focus.keyboardReached) {
      await b.key('Enter'); await settle();
      focus.keyboardOpened = (await snap()).menus.some(n => n.role === 'dialog');
      focus.keyboardInside = (await snap()).active;
      await b.key('Escape'); await settle();
      focus.keyboardEscape = (await snap()).active;
      focus.keyboardForward = await tabTrace(5);
    }

    const layer = () => (snap().then(s => s.rows.find(r => r.name === 'Rectangle')));
    let bottomOverlap;
    if (pen) {
      // Draw a normal top-level layer in the empty guest file.
      await b.click([width * 0.63, height * 0.36]);
      await b.key('r','KeyR');
      await b.drag([width * 0.57,height * 0.42], [width * 0.57 + 74,height * 0.42 + 47]);
      await settle();
      bottomOverlap = await compareDock();
    }
    if (!(await snap()).buttons.some(n => nameIs(n, 'Layers') || n.id === '1011')) {
      await pick(await sidebar()); await settle();
    }
    if (!(await layer())) {
      await pick(await seek(pen ? 'Layers' : 1011)); await settle();
    }
    const row = await until(layer, 'real Rectangle tree row', 7000);
    const anchors = [];
    for (const x of [83,199,315]) {
      assert(x > row.box[0] && x < row.box[0]+row.box[2], 'pointer inside layer row');
      const point = [x, middle(row.box)[1]];
      await b.click(point,{button:'right'}); await settle();
      const state = await snap();
      const menu = state.menus.find(m => pen ? m.role === 'menu' : m.id === '71003');
      assert(menu, 'right-click opens the real layer menu');
      anchors.push({point,menu,delta:menu.box.slice(0,2).map((c,i)=>c-point[i]),active:state.active});
      if (x === 199) {
        await shot('layer-menu');
        const item = menu.items.find(n => /^Settings$/.test(n.name));
        if (item) {
          await b.move(middle(item.box)); await settle();
          const split = await snap();
          anchors.at(-1).settings = split.menus.filter(n => n.role === 'menu');
          await shot('settings');
          await b.key('Escape'); await settle();
          anchors.at(-1).afterSettingsEscape = (await snap()).active;
        }
      }
      await b.key('Escape'); await settle();
      anchors.at(-1).escape = (await snap()).active;
    }
    let addFlex = null;
    if (pen) {
      await pick(row); await settle();
      const state = async () => {
        const s=await snap();
        return {rows:s.rows, layout:s.buttons.filter(b=>/layout|position|flex/i.test(b.name)),
          fields:Object.fromEntries(s.inputs.filter(e=>/^[XYWH]$/.test(e.context)).map(e=>[e.context,e.value]))};
      };
      const before = await state();
      await b.click(middle(row.box),{button:'right'}); await settle();
      const command = (await snap()).menus.flatMap(m=>m.items).find(m=>m.name.startsWith('Add flex layout'));
      assert(command,'Pen exposes Add flex layout in the single Rectangle menu');
      await pick(command); await settle();
      const after = await state();
      await shot('flex-applied');
      const cmd = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
      const frame = after.rows.find(n=>n.selected==='true');
      assert(frame && frame.name!=='Rectangle','the flex wrapper is the selected layer');
      await b.click(middle(frame.box),{button:'right'}); await settle();
      const copy = (await snap()).menus.flatMap(m=>m.items).find(m=>/^Copy\s+⌘C$/.test(m.name));
      assert(copy,'the new Frame has the Copy action');
      await pick(copy); await settle();
      const clipboard = await until(()=>b.js('window.r125Clipboard.at(-1)'), 'real Copy of the Flex Frame', 6000);
      const carrier = clipboard.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
      assert(carrier,'Pen rich clipboard node carrier');
      const [authored] = JSON.parse(Buffer.from(carrier[1],'base64').toString('utf8')).remoteData.nodes;
      await b.key('z','KeyZ',cmd); await settle();
      const undo = await state();
      addFlex = {command,before,after,authored,undo};
    }

    if (!pen) {
      // Recreate the closed-left / open-right shell which the old R1
      // assertion called a regression, then actually click the hit region.
      await pick(await until(layer, 'Rectangle row')); await settle();
      await pick(await sidebar()); await settle();
      await until(async()=>(await sidebar()).box[0]<50,'sidebar collapsed for the dock comparison');
      bottomOverlap = await compareDock();
    }
    if (gate) assert(gate.result().delivered.every(r=>r[0] === 'GET' && !r[2].startsWith('/api/')));
    const input = await b.js('window.r125');
    assert(input.some(e=>e.type==='keydown'&&e.key==='Tab'));
    assert(input.filter(e=>e.type==='contextmenu').length>=3 || input.filter(e=>e.type==='pointerdown').length>=4);
    const chunks = b.events.filter(e => e.method==='Network.responseReceived').map(e => new URL(e.params.response.url).pathname)
      .filter(path => /\/page-[a-f0-9]+\.js$/.test(path));
    const receipt = { kind, viewport:[width,height,2], chunks, focus, row, anchors, addFlex, bottomOverlap, input };
    await writeFile(join(out,`${kind}-${width}.json`),JSON.stringify(receipt,null,2)+'\n');
    console.log(JSON.stringify({kind,width,afterEscape:focus.afterEscape?.name,
      forward:focus.forward.map(n=>[n?.id,n?.name]),keyboardReached:focus.keyboardReached,
      keyboardOpened:focus.keyboardOpened,anchors:anchors.map(x=>x.delta)}));
  });
}

for (const [width,height] of cases) {
  if (pen) await observe(width,height,'https://app.pen.dev/');
  else await withDaemon(bundle,false,base=>observe(width,height,base+'/?locale=en-US&theme=dark'),fixture);
}
