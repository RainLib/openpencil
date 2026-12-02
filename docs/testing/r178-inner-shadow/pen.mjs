// Preserve the actual signed-out Pen effect workflow and authored values.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, publicPenBoot} from '../r118-model-picker/network.mjs';
import {center, sha} from '../r124-gradient-inspector/browser.mjs';
import {exerciseEffectHeader} from './pen-effect-actions.mjs';

assert(process.argv[2], 'Usage: node pen.mjs OUTPUT [1|2] [--inspect-header] [--exercise-header]');
const out = resolve(process.argv[2]);
await mkdir(out, {recursive: true});
const origin = 'https://app.pen.dev';
const dpr = Number(process.argv[3] ?? 2);
assert([1, 2].includes(dpr), 'device pixel ratio must be 1 or 2');
const inspectHeader = process.argv.includes('--inspect-header');
const view = [1298, 900, dpr];
const start = [390, 260], end = [622, 460];
const allow = (url, method, type) => publicPenBoot(url, method, type) || (
  method === 'GET' && url.origin === origin &&
  /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname)
);

function clipboardProbe() {
  const copies = window.testPenCopies = [];
  Object.defineProperty(navigator, 'clipboard', {configurable: true, value: {
    async write(items) {
      for (const item of items) if (item.types.includes('text/html')) {
        copies.push(await (await item.getType('text/html')).text());
      }
    },
    async writeText() {},
  }});
}

function inspect() {
  const box = element => {
    const r = element.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(n => +n.toFixed(3));
  };
  const visible = e => {
    const [x,y,w,h] = box(e);
    return w > 1 && h > 1 && x + w > 0 && x < innerWidth && y + h > 0 && y < innerHeight
      && getComputedStyle(e).visibility === 'visible' && getComputedStyle(e).pointerEvents !== 'none';
  };
  const all = (selector, root=document) => [...root.querySelectorAll(selector)].filter(visible);
  const map = e => {
    const [x,y,w,h] = box(e);
    return {label: e.ariaLabel || e.title || e.innerText?.trim() || '', box: [x,y,w,h],
      tag: e.tagName, role: e.getAttribute('role'), icon: e.querySelector('svg')?.getAttribute('class'),
      hit: e.contains(document.elementFromPoint(x+w/2,y+h/2)),
      value: e instanceof HTMLInputElement ? e.value : undefined};
  };
  const effects = all('span,label,div').find(e => e.childElementCount === 0 &&
    e.innerText?.trim() === 'Effects' && box(e)[0] > innerWidth - 250 && !e.closest('[role=dialog]'));
  let owner = effects;
  while (owner?.parentElement && box(owner)[3] <= 36) owner = owner.parentElement;
  const popup = all('div,[role=dialog]').filter(e => {
    const [,,w,h] = box(e);
    return w > 210 && w < 310 && h > 125 && h < 210 && e.innerText.includes('Inner Shadow')
      && e.innerText.includes('Color') && e.innerText.includes('Offset') && e.innerText.includes('Blur')
      && all('input',e).length >= 5;
  }).sort((a,b) => box(a)[3] - box(b)[3])[0];
  const kinds = /^(?:Drop Shadow|Inner Shadow|Layer Blur|Background Blur|Shader)$/;
  const effectCard = all('div,[role=dialog]').filter(e => {
    const [x,,w,h] = box(e);
    return x+w < innerWidth-220 && w >= 240 && w < 310 && h > 40 && h < 420
      && all('[role=combobox]',e).some(c => kinds.test(map(c).label));
  }).sort((a,b) => box(b)[3] - box(a)[3])[0];
  return {buttons: all('button,input,[role^=menuitem],[role=option],[role=combobox]').map(map),
    effectControls: owner ? all('button',owner).map(map) : [], popup: popup && {
      box: box(popup), labels: popup.innerText.trim(),
      inputs: all('input',popup).map(map).sort((a,b) => a.box[1]-b.box[1] || a.box[0]-b.box[0]),
      controls: all('button,[role=button],[role=combobox]',popup).map(map),
    },
    effectCard: effectCard && {box:box(effectCard), labels:effectCard.innerText.trim(),
      inputs:all('input',effectCard).map(map).sort((a,b) => a.box[1]-b.box[1] || a.box[0]-b.box[0]),
      controls:all('button,[role=button],[role=combobox]',effectCard).map(map)},
    effectSection: owner?.innerText.trim(), body: document.body?.innerText.trim().slice(0,4500) ?? ''};
}

await withChrome(async b => {
  await b.size(...view);
  await b.cdp('Emulation.setFocusEmulationEnabled', {enabled:true});
  const gate = await guardNetwork(b, allow);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source:`(${clipboardProbe})()`});
  await b.cdp('Page.navigate', {url:origin+'/'});
  const state = () => b.js(`(${inspect})()`);
  const find = (label, re) => until(async () => (await state()).buttons.find(e => re.test(e.label)),label,12000);
  const shot = async name => {
    await b.stable();
    const png = await b.shot();
    await writeFile(join(out,name+'.png'), Buffer.from(png,'base64'));
    return png;
  };
  try {
    await until(() => b.js('!!document.body&&/Sign In/.test(document.body.innerText)&&/untitled[.]pen/i.test(document.body.innerText)&&!!document.querySelector("canvas")'), 'fresh anonymous pen.dev',26000);
  } catch (error) {
    const page = await b.js('({url:location.href, title:document.title, body:document.body?.innerText.slice(0,500), canvas:document.querySelectorAll("canvas").length})');
    await writeFile(join(out,'boot-failure.json'),JSON.stringify({page, network:gate.result()},null,2)+'\n');
    throw error;
  }
  await find('toolbar ready', /^Command palette$/);
  await gate.freeze();
  const tool = await find('actual Rectangle tool', /^Rectangle$/);
  await b.click(center(tool.box));
  await b.drag(start,end);
  let s = await state();
  if (!s.effectControls.length) {
    const reveal = s.buttons.find(e => e.icon?.includes('panel-right-open'));
    if (reveal) await b.click(center(reveal.box));
  }
  const add = await until(async () => (await state()).effectControls.find(e => e.icon?.includes('plus')), 'Effects add control', 12000);
  await shot('before');
  await b.click(center(add.box));
  await delay(180);
  const afterAdd = await state();
  let choice = afterAdd.buttons.find(e => /^Inner Shadow$/i.test(e.label));
  let route = 'add-menu';
  if (!choice) {
    const outer = afterAdd.buttons.find(e => /^Drop Shadow$/i.test(e.label));
    assert(outer, 'an ordinary shadow row or a menu');
    await b.click(center(outer.box));
    choice = await find('actual Inner Shadow option', /^Inner Shadow$/i);
    route = 'shadow-type';
  }
  await shot('choice');
  await b.click(center(choice.box));
  await until(async () => /Inner shadow/i.test((await state()).body), 'authored Inner Shadow row');
  const opened = await until(async () => (await state()).popup, 'automatically opened Inner Shadow inspector');
  assert.deepEqual(opened.inputs.map(input => input.value), ['000000','25','0','4','4']);
  const after = await shot('after');
  const headerProbe = [];
  if (inspectHeader) {
    let card = opened;
    for (const [index, label] of ['Inner Shadow','normal'].entries()) {
      const button = card.controls.find(c => c.role==='combobox' && c.label===label);
      assert(button, 'header combobox ' + label);
      await b.click(center(button.box));
      await b.stable();
      const choiceState = await state();
      const image = await shot('header-'+index);
      headerProbe.push({button, screenshot:sha(Buffer.from(image,'base64')),
        overlayControls:choiceState.buttons.filter(c => /option|menuitem/.test(c.role ?? '')),
        popupLabels:choiceState.popup?.labels});
      await b.key('Escape');
      await b.stable();
      const afterDismiss = await state();
      headerProbe.at(-1).escapeClosedOuterCard = !afterDismiss.popup;
      if (!afterDismiss.popup && index===0) {
        const row = await until(async () => (await state()).buttons.find(c =>
          c.label==='Inner Shadow' && c.box[0] > view[0]-225 && c.tag==='BUTTON'), 'actual Inspector row reopens card');
        await b.click(center(row.box));
        card = await until(async () => (await state()).popup, 'reopened Inner Shadow card');
      } else if (afterDismiss.popup) card = afterDismiss.popup;
    }
  }
  const mod = await b.js('navigator.platform.includes("Mac")?4:2');
  if (process.argv.includes('--exercise-header')) {
    await exerciseEffectHeader({b,state,shot,mod,start,end,dpr,width:view[0],out});
  }
  await b.click([end[0]-50,start[1]+60]);
  await b.key('c','KeyC',mod);
  const html = await until(() => b.js('testPenCopies.at(-1)'), 'rich app clipboard of this test shape',3500).catch(() => null);
  const encoded = html?.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/)?.[1];
  const node = encoded ? JSON.parse(Buffer.from(encoded,'base64').toString('utf8')).remoteData.nodes[0] : null;
  const sampled = screenPng(after);
  const [x,y] = start;
  assert.deepEqual([sampled.width,sampled.height], view.slice(0,2).map(n => n*dpr));
  const sample = (px,py) => [...sampled.pixel(px*dpr,py*dpr)];
  const profile = [0,1,2,3,4,5,6,8,10,14].map(depth => ({y:depth,color:sample(x+80,y+depth)}));
  assert.equal(await b.js('navigator.onLine'),false);
  const net = gate.result();
  assert(net.delivered.every(([method]) => method === 'GET'));
  await writeFile(join(out,'reference.json'), JSON.stringify({view,route,tool:tool.label, choice:choice.label,
    rect:[start,end], node: node && {type:node.type,fill:node.fill,stroke:node.stroke,effect:node.effect},
    panels: {before:afterAdd.effectSection,after:(await state()).effectSection,popup:opened,headerProbe},
    samples: {topInner:sample(x+80,y+3), center:sample(x+80,y+60), leftOuter:sample(x-6,y+20), profile},
    screenshot:sha(Buffer.from(after,'base64')), publicAssetGets:net.delivered.length,
    browser:(await b.cdp('Browser.getVersion')).product, offlineBeforeDrawing:true},null,2)+'\n');
});
