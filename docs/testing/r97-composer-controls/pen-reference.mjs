#!/usr/bin/env node
// Trusted, offline anonymous editor probe. No Send, login, or file selection.
import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';

const [dir, lane = 'narrow'] = process.argv.slice(2);
const view = { narrow: [820, 900, 2], wide: [1298, 1029, 2] }[lane];
assert(dir && view, 'Usage: node pen-reference.mjs OUT narrow|wide');
const out = resolve(dir);
await mkdir(out, { recursive: true });
const mid = ([x, y, w, h]) => [x + w / 2, y + h / 2];

// Read the actual live dock relative to the role/name controls it already
// exposes. The unidentified button is the small control directly left of Send.
function dockParts() {
  const box = e => { const { x, y, width, height } = e.getBoundingClientRect(); return [x,y,width,height]; };
  const visible = e => {
    const [x,y,w,h] = box(e);
    return w > 0 && h > 0 && x + w > 0 && y + h > 0 && x < innerWidth && y < innerHeight
      && getComputedStyle(e).visibility !== 'hidden';
  };
  const buttons = [...document.querySelectorAll('button')].filter(visible);
  const by = label => buttons.find(e => e.getAttribute('aria-label') === label);
  const add = by('Add to context');
  const send = by('Send message');
  const edit = [...document.querySelectorAll('[contenteditable="true"]')].find(e => visible(e) && box(e)[1] > innerHeight / 2);
  let dock = add;
  while (dock && (!dock.contains(send) || !dock.contains(edit))) dock = dock.parentElement;
  const chevron = buttons.filter(e => dock?.contains(e) && e !== send && e !== add &&
    !e.getAttribute('aria-label') && !e.innerText.trim() && box(e)[0] < box(send)[0])
    .sort((a,b) => box(b)[0] - box(a)[0])[0];
  const describe = e => e && ({ tag:e.tagName, box:box(e).map(v=>Number(v.toFixed(2))),
    label:e.getAttribute('aria-label'), title:e.getAttribute('title'), text:(e.innerText??'').trim().slice(0,220),
    role:e.getAttribute('role'), tab:e.tabIndex, tabAttr:e.getAttribute('tabindex'),
    expanded:e.getAttribute('aria-expanded'), popup:e.getAttribute('aria-haspopup'),
    placeholder:e.getAttribute('placeholder'), value:e.tagName==='INPUT'?e.value:null,
    highlight:e.hasAttribute('data-highlighted'),
    state:e.getAttribute('data-state'), disabled:e.disabled === true || e.getAttribute('aria-disabled') === 'true',
    cursor:getComputedStyle(e).cursor, icon:e.querySelector('svg')?.getAttribute('class') ?? null,
    active:e === document.activeElement });
  const chips = [...(edit?.querySelectorAll('[contenteditable="false"]') ?? [])].filter(visible);
  return { box, visible, buttons, add, send, dock, chevron, edit, chips, describe };
}

function inspect(parts) {
  const { dock, add, send, edit, chevron, describe, visible, buttons } = parts;
  const menus = [...document.querySelectorAll('[role=menu],[role=listbox],[role=dialog]')].filter(visible);
  const inspector = [...document.querySelectorAll('input')].filter(e=>visible(e)&&parts.box(e)[0]>innerWidth-229)
    .filter(e=>['X','Y','W','H'].includes(e.parentElement.innerText.trim()))
    .map(e=>[e.parentElement.innerText.trim(),e.value]);
  const count = document.body.innerText.match(/\b(\d+) selected\b/)?.[1] ?? null;
  const s = getSelection();
  return { dock:describe(dock), add:describe(add), send:describe(send), chevron:describe(chevron), edit:describe(edit),
    focus:describe(document.activeElement), chips:parts.chips.map(describe), selection:{count,inspector},
    caret:edit?.contains(s?.anchorNode) ? { collapsed:s.isCollapsed, offset:s.anchorOffset, node:s.anchorNode.nodeName,
      parent:s.anchorNode.parentElement?.tagName, text:s.anchorNode.textContent?.slice(0,90) } : null,
    menus:menus.map(describe),
    popupButtons:buttons.filter(e=>menus.some(m=>['dialog','menu'].includes(m.getAttribute('role'))&&m.contains(e))).map(describe),
    items:[...document.querySelectorAll('[role^="menuitem"],[role=option]')].filter(visible).map(describe),
  };
}

await withChrome(async b => {
  await b.size(...view);
  assert(!(await b.cdp('Page.navigate', { url:'https://app.pen.dev/' })).errorText);
  await until(() => b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) &&
    /untitled\\.pen/i.test(document.body.innerText) && document.querySelector('[aria-label="Move"]') &&
    document.querySelector('[aria-label="Add to context"]') && !document.querySelector('[role="treeitem"]') ? true : false`)
    .catch(()=>false), 'fresh anonymous editor', 25000);
  await b.cdp('Network.emulateNetworkConditions', { offline:true, latency:0, downloadThroughput:0, uploadThroughput:0 });
  await b.cdp('Page.setInterceptFileChooserDialog', { enabled:true });
  assert.equal(await b.js('navigator.onLine'), false);
  await b.js(`window.r97=[];for(const type of ['pointerdown','pointerup','keydown','keyup','click','focusin','beforeinput'])
    addEventListener(type,e=>{
      if(type==='click'&&!e.isTrusted)return;
      const entry={type,key:e.key??null,detail:e.type==='click'?e.detail:null,trusted:e.isTrusted,tag:e.target.tagName,
        label:e.target.getAttribute('aria-label')};
      r97.push(entry);queueMicrotask(()=>entry.prevented=e.defaultPrevented);
    },true)`);
  const evaluate = `(${dockParts})()`;
  const state = () => b.js(`(${inspect})(${evaluate})`);
  async function ax(key) {
    const { result } = await b.cdp('Runtime.evaluate', { expression:`(${evaluate}).${key}`, returnByValue:false });
    if (!result.objectId) return null;
    try {
      const { nodes } = await b.cdp('Accessibility.getPartialAXTree', { objectId:result.objectId, fetchRelatives:false });
      return nodes.map(n=>({role:n.role?.value, name:n.name?.value, ignored:n.ignored,
        properties:Object.fromEntries((n.properties??[]).map(p=>[p.name,p.value?.value]))}));
    } finally { await b.cdp('Runtime.releaseObject', { objectId:result.objectId }); }
  }
  const trace = {};
  const take = async tag => {
    await delay(220);
    await b.stable();
    const value = await state();
    value.ax = await ax('chevron');
    value.chipAx = await Promise.all(value.chips.map((_,i)=>ax(`chips[${i}]`)));
    trace[tag] = value;
    await writeFile(join(out, `${lane}-${tag}.png`), Buffer.from(await b.shot(),'base64'));
    return value;
  };
  const tap = async key => {
    const current = (await state())[key];
    assert(current?.box, key);
    await b.click(mid(current.box));
  };
  const [w,h] = view;
  const start = [Math.round(w*.43), Math.round(h*.36)];
  const blank = [w*.22, h*.67];
  const end = [start[0]+100, start[1]+60];
  const first = [start[0]+50,start[1]+30];
  const fileRequests = () => b.events.filter(e=>e.method==='Page.fileChooserOpened');
  const modelDialog = (s,tag) => {
    assert.equal(s.chevron.expanded,'true',tag);
    assert.equal(s.chevron.popup,'dialog');
    assert.equal(s.ax[0]?.properties.expanded,true);
    assert(s.ax[0]?.properties.controls);
    const dialog = s.menus.find(e=>e.role==='dialog' && e.text.includes('No models found'));
    assert(dialog?.text.includes('Image model') && dialog.text.includes('SVG provider') && dialog.text.includes('Add more providers'));
    assert.equal(s.focus.role,'combobox');
    assert.match(s.focus.placeholder,/Search models/);
  };
  const closed = (s) => {
    assert.equal(s.chevron.expanded,'false');
    assert.equal(s.chevron.tab,0);
    assert.equal(s.ax[0]?.name,'');
    assert.equal(s.ax[0]?.role,'button');
    assert.equal(s.ax[0]?.properties.hasPopup,'dialog');
    assert.equal(s.ax[0]?.properties.focusable,true);
  };
  const closeModel = async () => {
    for (let i=0;i<3&&(await state()).chevron?.expanded==='true';i++) {
      await b.key('Escape','Escape'); await delay(170);
    }
    assert.equal((await state()).chevron.expanded,'false');
  };
  const addNames = ['Add image or file','Add from workspace','Choose a style','Pick a skill'];
  const addMenu = s => {
    assert.equal(s.add.expanded,'true');
    assert.equal(s.focus.role,'menu');
    assert.deepEqual(s.items.map(e=>e.label??e.text),addNames);
  };
  const tabStops = [];
  const keyboard = [];
  let chooserActivation;
  const pressButtonKey = async key => {
    const isSpace = key===' ';
    const event = {key,code:isSpace?'Space':'Enter',windowsVirtualKeyCode:isSpace?32:13};
    // text is required for a physical Chrome Enter default action; the
    // shared raw-key helper suffices for shortcuts and navigation only.
    const text = isSpace?' ':'\r';
    await b.cdp('Input.dispatchKeyEvent',{...event,type:'keyDown',text,unmodifiedText:text});
    await b.cdp('Input.dispatchKeyEvent',{...event,type:'keyUp'});
  };
  const openByKeyboard = async (tag,key) => {
    await tap('edit');
    for(let i=0;i<5;i++) {
      await b.key('Tab','Tab');
      await b.stable();
      const s = await state();
      tabStops.push({tag,label:s.focus.label,tagName:s.focus.tag,chevron:s.chevron.active});
      if(s.chevron.active) break;
    }
    assert((await state()).chevron.active,'trusted sequential focus reaches the unnamed button');
    const start = await b.js('r97.length');
    await pressButtonKey(key);
    const s = await take(tag);
    const opened = s.chevron.expanded === 'true';
    const keyInput = await b.js(`r97.slice(${start})`);
    keyboard.push({tag,key,opened,focus:s.focus.role,
      keyDownPrevented:keyInput.find(e=>e.type==='keydown')?.prevented,
      clicks:keyInput.filter(e=>e.type==='click').map(e=>e.detail)});
    if(opened) modelDialog(s,tag);
    return opened;
  };

  let error;
  try {
    closed(await take('blank'));
    await tap('chevron'); modelDialog(await take('blank-chevron'),'blank pointer');
    const image = trace['blank-chevron'].popupButtons.find(e=>e.text.startsWith('Image model'));
    assert(image && !image.disabled);
    await b.click(mid(image.box));
    assert.deepEqual((await take('image-model')).items.map(e=>e.text),
      ['Nano Banana Lite','Nano Banana 2.1','OpenAI Image 2.6 Flare','OpenAI Image 2.6 Sunburst']);
    await closeModel(); closed(await take('blank-chevron-escape'));
    await openByKeyboard('blank-keyboard-chevron','Enter');
    await closeModel();
    await openByKeyboard('blank-keyboard-space',' ');
    await closeModel();
    await tap('add'); addMenu(await take('blank-add'));
    await b.key('ArrowDown','ArrowDown'); await b.stable();
    const item = (await state()).items.find(e=>e.highlight || e.active);
    if (item && (item.label??item.text)==='Add image or file') {
      chooserActivation = 'ArrowDown then Enter';
      await pressButtonKey('Enter');
    } else {
      chooserActivation = 'Pointer';
      await b.click(mid(trace['blank-add'].items[0].box));
    }
    await until(()=>fileRequests().length===1,'Add image or file invokes the browser picker');
    await take('blank-add-file-picker');
    await b.click(blank);
    await b.key('r','KeyR'); await b.drag(start,end);
    const selected = await take('selected'); closed(selected);
    assert.equal(selected.chips[0]?.text,'Rectangle');
    await tap('chevron'); modelDialog(await take('selected-chevron'),'selected pointer');
    const svg = trace['selected-chevron'].popupButtons.find(e=>e.text.startsWith('SVG provider'));
    assert(svg && !svg.disabled);
    await b.click(mid(svg.box));
    assert.deepEqual((await take('svg-provider')).items.map(e=>e.text),['pen.dev core','pen.dev pro','QuiverAI','Recraft']);
    await closeModel();
    await openByKeyboard('selected-keyboard-space',' ');
    await closeModel();
    await b.click(first);
    await tap('add'); addMenu(await take('selected-add'));
    await b.click(mid(trace['selected-add'].items[1].box));
    const workspace = await take('workspace-add');
    assert(workspace.menus.some(e=>e.role==='dialog' && e.text.includes('No session credentials available')));
    assert(workspace.popupButtons.some(e=>e.text==='Attach' && e.disabled));
    await b.key('Escape','Escape');
    await b.click(first);
    const one = (await state()).chips[0];
    assert(one?.box && one.text==='Rectangle');
    await b.click(mid(one.box));
    const oneClick = await take('selected-chip-click');
    assert.deepEqual(oneClick.selection,selected.selection);
    assert.equal(oneClick.chipAx[0][0].role,'generic');
    assert.equal(oneClick.chips[0].tab,-1);
    await b.click([one.box[0]+one.box[2]+5, mid(one.box)[1]]);
    const beforeBackspace = await take('chip-caret');
    assert(beforeBackspace.edit.active && beforeBackspace.caret?.collapsed && beforeBackspace.caret.offset===1);
    for (const type of ['rawKeyDown','keyUp']) await b.cdp('Input.dispatchKeyEvent', {
      type,key:'Backspace',code:'Backspace',windowsVirtualKeyCode:8,
    });
    const removed = await take('chip-backspace');
    assert.equal(removed.chips.length,0);
    assert.deepEqual(removed.selection,selected.selection);
    // Reselect the scratch rectangle regardless of the chip-side response.
    await b.click(blank); await b.click(first);
    await tap('edit');
    await b.cdp('Input.insertText', { text:'R97 scratch draft, never sent' });
    const draft = await take('draft'); closed(draft);
    await tap('chevron'); modelDialog(await take('draft-chevron'),'draft pointer');
    await closeModel();
    if(!await openByKeyboard('draft-keyboard-chevron',' ')) {
      await tap('chevron'); modelDialog(await take('draft-search-pointer'),'draft search fallback');
    }
    await b.cdp('Input.insertText',{text:'r97-catalog-search'});
    const search = await take('draft-search');
    assert.equal(search.focus.value,'r97-catalog-search');
    assert.equal(search.edit.text,draft.edit.text);
    await closeModel();
    const afterDraft = await take('draft-chevron-escape'); closed(afterDraft);
    assert.equal(afterDraft.edit.text,draft.edit.text);
    assert(afterDraft.edit.active);
    await tap('add'); addMenu(await take('draft-add'));
    await b.key('Escape','Escape');
    await b.click(blank);
    const a = [start[0]+124,start[1]+105], z = [a[0]+58,a[1]+40];
    await b.key('r','KeyR'); await b.drag(a,z);
    await b.click(first); await b.click(mid([a[0],a[1],58,40]),{modifiers:8});
    const multi = await take('multi');
    assert.equal(multi.selection.count,'2');
    const multiChip = multi.chips.find(e=>e.text==='2 nodes');
    assert(multiChip);
    await b.click(mid(multiChip.box));
    const multiClick = await take('multi-chip-click');
    assert.deepEqual(multiClick.selection,multi.selection);
    assert(multiClick.chips.some(e=>e.text==='2 nodes' && e.tab===-1));
  } catch (e) { error = e; }
  assert.equal(await b.js('navigator.onLine'), false);
  const input = await b.js('window.r97');
  assert(input.length && input.every(e=>e.trusted));
  const asset = await b.js(`performance.getEntriesByType('resource').map(e=>new URL(e.name).pathname)
    .find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1) ?? null`);
  await writeFile(join(out, `${lane}.json`), JSON.stringify({ view, asset, trace, tabStops, keyboard, input,
    chooserActivation, fileChooser:fileRequests().map(e=>e.params.mode), error:error?.message },null,2)+'\n');
  console.log(lane, {asset, states:Object.keys(trace), keyboard, chooserActivation,
    fileChooser:fileRequests().map(e=>e.params.mode), error:error?.message});
  if (error) throw error;
});
