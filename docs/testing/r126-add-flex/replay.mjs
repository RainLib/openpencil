#!/usr/bin/env node
// Trusted CanvasKit inputs in a disposable copy of the two-page witness.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,out,mode = 'verify'] = process.argv.slice(2);
assert(bundle && out && ['baseline','verify'].includes(mode), 'Usage: node replay.mjs PACKAGE OUTPUT [baseline|verify]');
const fixture = fileURLToPath(new URL('../r125-shell-focus/flex-source.op',import.meta.url));
const bounds = ([x,y,w,h]) => [x+w/2,y+h/2];
const name = ['Rectangle','Replace Frame'];
const sourceId = ['sample-rectangle','sample-frame'];
const viewports = [[1298,1029],[820,760]];
await mkdir(out,{recursive:true});

function semantics() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].map(e => {
    const [x,y,r,b] = (e.dataset.opBounds ?? '').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId), name:e.getAttribute('aria-label'),
      role:e.getAttribute('role'), selected:e.getAttribute('aria-selected')==='true',
      disabled:e.getAttribute('aria-disabled')==='true', keys:e.getAttribute('aria-keyshortcuts'),
      box:[x,y,r-x,b-y]};
  });
}

async function observe(b, base, file, w, h) {
  const nodes = () => b.js(`(${semantics})()`);
  const lookup = async (nameOrId, role) => (await nodes()).find(
    e=>(e.id===nameOrId || e.name===nameOrId) && (!role || e.role===role));
  const find = (nameOrId,role) => until(()=>lookup(nameOrId,role), String(nameOrId), 8000);
  const focus = () => b.js('Number(document.activeElement?.dataset.opA11yId)');
  const shot = async tag => writeFile(join(out,`${w}-${tag}.png`), Buffer.from(await b.shot(),'base64'));
  const settle = async () => { await delay(180); await b.stable(); };
  const click = (node,options) => b.click(bounds(node.box),options);
  const actual = () => get(base,'/api/mcp/document');
  const project = async () => (await actual()).document;
  const selection = async () => (await get(base,'/api/mcp/selection')).selectedIds;
  const undo = () => b.key('z','KeyZ',2);
  const redo = () => b.key('Z','KeyZ',2|8);
  const shortcut = () => b.key('A','KeyA',8);
  const sameDoc = (expected,label) => until(async () => {
    const now = await project();
    try { assert.deepEqual(now,expected); return true; } catch { return false; }
  },label);

  await b.size(w,h,2);
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','ws://*/*','wss://*/*','*/api/ai/*']});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await find(4000);
  if (!(await lookup(1000))) {
    if (!(await lookup(1011))) await click(await find(3010));
    await click(await find(1011));
  }
  await find(name[0],'treeitem');
  await b.js(`window.flexInput = [];
    for (const type of ['pointerdown','keydown','contextmenu'])
      addEventListener(type,e => {if (e.isTrusted) flexInput.push([type,e.key??null,e.shiftKey]);},true)`);
  const cases = [];
  for (const page of [0,1]) {
    if (page===1) {
      // Both pages fit in the workbench's actual Pages footer (R125).
      const [x,y,,height] = (await find(1000)).box;
      await b.click([x+80,y+height-8-16]);
      await until(async () => (await actual()).activePageIndex===1, 'real page switch');
    }
    const row = await find(name[page],'treeitem');
    await click(row);
    await until(async () => (await selection()).includes(sourceId[page]), 'source selected in the project');
    await b.key('2','Digit2',8); // Fit the real selection for the before/after CanvasKit captures.
    await settle();
    const before = await project();
    if (mode==='verify' && page===0) {
      await click(await find(42100)); // Goodies
      await until(async()=> (await nodes()).some(n=>n.role==='dialog'), 'Goodies is in front');
      await shortcut();
      await settle();
      assert.deepEqual(await project(),before,'the dialog keeps priority over Shift+A');
      await b.key('Escape');
      await settle();
      assert.deepEqual(await selection(),[sourceId[page]]);
    }
    await shot(`${page}-before`);
    // Use a trusted contextmenu over the layer row, not the canvas menu.
    await b.click([199,bounds(row.box)[1]],{button:'right'});
    await find(71003);
    await settle();
    const frameAction = await find('Frame selection','menuitem');
    const tools = await find('Layer actions','menuitem');
    const add = await lookup('Add flex layout','menuitem');
    if (mode==='baseline') {
      assert.equal(add,undefined,'the comparison artifact must predate Add flex layout');
      await b.key('Escape');
      await until(async()=>!(await lookup(71003)), 'wait for the Layers menu to close');
      await sameDoc(before,'baseline does not mutate the fixture');
      cases.push({page,available:false});
      continue;
    }
    assert(add && !add.disabled,'Add flex is a real enabled row on both pages');
    assert.equal(add.keys,'Shift+A');
    assert.equal(frameAction.box[1]+frameAction.box[3],add.box[1],'Add immediately follows Frame selection');
    assert(tools.box[1]>add.box[1],'Layer actions is still available');
    await shot(`${page}-menu`);
    const activation = w===1298 ? ['pointer','menu-keyboard'][page] : ['shortcut','pointer'][page];
    if (activation==='pointer') {
      await click(add);
    } else if (activation==='menu-keyboard') {
      for (let i=0; i<20 && await focus()!==add.id; i++) {
        await b.key('ArrowDown');
        await b.stable();
      }
      assert.equal(await focus(),add.id,'the actual roving menu focus reaches Add flex');
      await b.key('Enter');
    } else {
      await b.key('Escape');
      await until(async () => await focus()===row.id, 'Escape returns to the source row');
      await shortcut();
    }
    const applied = await until(async () => {
      const doc = await project();
      return doc.pages[page].children[0].layout==='vertical' && doc;
    },'the real edit arrives in the authoritative document');
    const expected = structuredClone(before);
    const children = expected.pages[page].children;
    const frame = applied.pages[page].children[0];
    const clearOrigin = node => { delete node.x; delete node.y; return node; };
    if (page===0) {
      assert.notEqual(frame.id,sourceId[0]);
      children[0] = {type:'frame',id:frame.id,name:'Frame 1',x:55,y:-92,
        layout:'vertical',gap:10,padding:10,children:[clearOrigin(children[0])]};
    } else {
      delete children[0].width;
      delete children[0].height;
      Object.assign(children[0],{layout:'vertical',gap:33,padding:[31,177,48,18],
        children:children[0].children.map(clearOrigin)});
    }
    assert.deepEqual(applied,expected,'identity, sizing, origins, paint and the rest of the file');
    const selected = await find(frame.name,'treeitem');
    await until(async () => await focus()===selected.id, 'focus returns to the edited frame');
    assert.deepEqual(await selection(),[frame.id]);
    await shot(`${page}-applied`);
    await shortcut();
    await settle();
    assert.deepEqual(await project(),applied,'Add is not Remove flex on a second activation');
    await undo();
    await sameDoc(before,'one Undo restores the exact authored tree');
    await until(async () => (await selection()).join()===sourceId[page], 'Undo restores source selection');
    await redo();
    await sameDoc(applied,'one Redo restores the same IDs and layout');
    await until(async () => (await selection()).join()===frame.id, 'Redo restores frame selection');
    cases.push({page,activation,frame,undoRedo:true});
  }
  if (mode==='verify') {
    await click(await find(43540));
    await click(await find(43564));
    await until(() => b.events.find(event=>event.params?.response?.url===base+'/api/file/save' &&
      event.params.response.status===200),'real File Save receipt');
    assert.deepEqual(JSON.parse(await readFile(file,'utf8')).pages,(await project()).pages);
  }
  const input = await b.js('flexInput');
  assert(input.filter(e=>e[0]==='contextmenu').length>=2);
  if (mode==='verify') assert(input.some(e=>e[0]==='keydown' && e[1]==='A' && e[2]));
  const receipt = {viewport:[w,h,2],mode,cases,input};
  await writeFile(join(out,`${w}.json`),JSON.stringify(receipt,null,2)+'\n');
  console.log(JSON.stringify({viewport:[w,h],mode,cases:cases.map(c=>[c.page,c.activation??'missing'])}));
}

for (const [w,h] of viewports) {
  await withDaemon(bundle,false,(base,file)=>withChrome(b=>observe(b,base,file,w,h)),fixture);
}
