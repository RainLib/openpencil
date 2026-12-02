#!/usr/bin/env node
// Measure actual Pen menu/shortcut actions in an isolated guest editor.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';

function privateClipboard() {
  window.flexWrites = [];
  Object.defineProperty(navigator, 'clipboard', {configurable: true, value: {
    async write(items) {
      for (const item of items) if (item.types.includes('text/html'))
        window.flexWrites.push(await (await item.getType('text/html')).text());
    },
    async writeText() {},
  }});
}

function snapshot() {
  const list = selector => [...document.querySelectorAll(selector)].map(el => {
    const {x,y,width,height} = el.getBoundingClientRect();
    return {name: el.ariaLabel ?? el.textContent.trim(), level: el.ariaLevel,
      selected: el.ariaSelected === 'true', disabled: el.hasAttribute('data-disabled'),
      point: [x + width * .5, y + height * .5]};
  });
  return {rows: list('[role=treeitem]'), menu: list('[role=menuitem]')};
}

const cases = [
  {name:'Horizontal', children:[[11,59,34,28],[166,22,45,74],[73,44,41,56]]},
  {name:'Vertical reordered', children:[[25,101,60,29],[11,12,37,22],[44,61,45,18]]},
  {name:'One child', children:[[11,12,39,87]], keyboard:true},
  {name:'Aligned center', children:[[11,12,34,28],[66,23,45,6],[139,2,41,48]]},
  {name:'Aligned end', children:[[11,22,34,28],[66,44,45,6],[139,2,41,48]]},
  {name:'Overlap', children:[[13,12,67,80],[39,52,77,61],[78,63,45,46]]},
  {name:'Diagonal', children:[[11,12,34,28],[70,72,45,26],[131,132,41,26]]},
  {name:'Wide vertical', children:[[10,12,207,30],[16,63,200,30],[12,110,208,20]]},
  {name:'Tall horizontal', children:[[12,11,28,157],[52,24,25,132],[96,9,32,162]]},
  {name:'Asymmetric diagonal', children:[[12,10,27,22],[80,54,118,28]]},
  {name:'Asymmetric diagonal reverse', children:[[10,10,90,10],[110,100,100,10]]},
  {name:'Touching equal margins', children:[[10,10,220,60],[10,70,220,100]]},
  {name:'Cross-fill row', children:[[5,33,38,67],[61,33,40,67],[114,33,25,67]]},
  {name:'Cross-fill column', children:[[13,11,41,22],[13,60,41,30]]},
  {name:'Cross-fill offset by one', children:[[13,11,41,22],[14,60,41,30]]},
  {name:'Symmetric padding', children:[[19,13,44,71],[178,82,43,85]]},
  {name:'Empty', children:[]},
];

const [out] = process.argv.slice(2);
const filter = process.env.OPENPENCIL_R126_PEN_CASE;
const result = await withChrome(async b => {
  await b.size(1298,1029,2);
  const gate = await guardNetwork(b, (url, method, type) => publicPenBoot(url, method, type)
    || (url.origin === 'https://app.pen.dev' && method === 'GET'
      && /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname)));
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${privateClipboard})()`});
  await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(() => b.js('/Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)').catch(() => false), 'fresh Pen guest', 20000);
  const settle = async () => { await delay(190); await b.stable(); };
  const snap = () => b.js(`(${snapshot})()`);
  const cmd = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  await settle();
  const button = label => b.js(`(() => {
    const e = [...document.querySelectorAll('button[aria-label]')].find(e=>e.ariaLabel===${JSON.stringify(label)});
    if (!e) return null;
    const {x,y,width,height}=e.getBoundingClientRect();
    return x >= 0 && y >= 0 && width > 0 && height > 0 ? [x+width/2,y+height/2] : null;
  })()`);
  const showLayers = async () => {
    if (!(await button('Layers'))) await b.click(await button('Sidebar'));
    for (let i=0; i<3 && !(await snap()).rows.length; i++) {
      const pt = await until(()=>button('Layers'), 'Layers button');
      await b.click(pt);
      await settle();
    }
  };
  await b.click(await until(()=>button('Goodies'), 'loaded Goodies'));
  await until(()=>b.js('!!document.querySelector("[role=dialog]")'), 'loaded guest overlay');
  await gate.freeze();
  await b.key('Escape');
  await settle();
  const draw = async (tool, [x,y,w,h]) => {
    await b.click(await until(()=>button(tool), tool));
    await b.drag([x,y],[x+w,y+h]);
    await settle();
  };
  const openMenu = async row => {
    await b.click(row.point, {button:'right'});
    await settle();
    return (await snap()).menu;
  };
  const copy = async row => {
    const menu = await openMenu(row);
    const item = menu.find(e => /^Copy\s*⌘C$/.test(e.name));
    assert(item, JSON.stringify(menu));
    const n = await b.js('flexWrites.length');
    await b.click(item.point);
    const html = await until(() => b.js(`flexWrites[${n}]`), 'real Copy receipt');
    await settle();
    const token = html.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/)?.[1];
    assert(token);
    return JSON.parse(Buffer.from(token,'base64').toString('utf8')).remoteData.nodes;
  };
  const receipts = [];
  const chosen = cases.filter(c => !filter || c.name.includes(filter));
  assert(chosen.length, 'OPENPENCIL_R126_PEN_CASE must match a case');
  for (const {name, children, keyboard} of chosen) {
    await draw('Frame',[481,350,240,180]);
    await showLayers();
    const frame = await until(async () => (await snap()).rows.find(r=>r.selected), 'drawn frame ' + name);
    for (const [x,y,w,h] of children) await draw('Rectangle',[481+x,350+y,w,h]);
    const row = await until(async () => (await snap()).rows.find(r=>r.name===frame.name), 'frame ' + name);
    await b.click(row.point);
    await settle();
    const before = await copy(row);
    assert.equal(before[0].children?.length ?? 0, children.length, 'all test rectangles landed inside the scratch frame');
    const open = await openMenu(row);
    const command = open.find(e => /^Add flex layout/.test(e.name));
    if (!command || command.disabled) {
      receipts.push({name, before, available:false});
      await b.key('Escape');
    } else {
      if (keyboard) {
        await b.key('Escape');
        await settle();
        await b.key('A','KeyA',8);
      } else await b.click(command.point);
      await settle();
      const selection = (await snap()).rows.find(r=>r.selected);
      assert(selection, name + ' command must leave a selected row');
      const after = await copy(selection);
      await b.key('z','KeyZ',cmd);
      await settle();
      const restored = await until(async () => (await snap()).rows.find(r=>r.name===frame.name), 'Undo ' + name);
      await b.click(restored.point);
      await settle();
      assert.deepEqual(await copy(restored), before);
      receipts.push({name, before, after, keyboard:!!keyboard, undo:true});
    }
    console.log(JSON.stringify(receipts.at(-1)));
    const selected = (await snap()).rows.find(r=>r.name===frame.name);
    const remove = (await openMenu(selected)).find(e=>/^Delete/.test(e.name));
    assert(remove && !remove.disabled, 'real scratch-only Delete');
    await b.click(remove.point);
    await until(async() => !(await snap()).rows.length, 'scratch teardown for ' + name);
  }
  return {receipts, network:gate.result().delivered.length};
});
if (out) await writeFile(out,JSON.stringify(result,null,2)+'\n');
