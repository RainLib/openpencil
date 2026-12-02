// Measure real controls in a new anonymous Pen scratch, offline before editing.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [,, out] = process.argv;
assert.ok(out, 'Usage: node docs/testing/r84-inspector/pen.mjs OUTPUT');
await mkdir(out, {recursive: true});
const viewports = [[1298, 1029], [820, 900]];

await withChrome(async ({cdp, js, size, click, drag, move, key, stable}) => {
  await size(...viewports[0]);
  await cdp('Page.navigate', {url: 'https://app.pen.dev/'});
  await until(() => js(`document.readyState === 'complete' && !!document.querySelector('canvas') &&
    [...document.querySelectorAll('button')].some(e => e.textContent.trim() === 'Sign In') &&
    new URL(location.href).searchParams.has('d')`).catch(() => false), 'fresh anonymous Pen', 30000);
  const scratch = await js('location.href');
  assert.match(scratch, /^https:\/\/app\.pen\.dev\/\?d=/);
  await cdp('Network.emulateNetworkConditions', {offline: true, latency: 0,
    downloadThroughput: -1, uploadThroughput: -1});
  await until(() => js('!navigator.onLine'), 'offline before document input');
  const guard = async () => assert.equal(await js(`!navigator.onLine &&
    location.href === ${JSON.stringify(scratch)}`), true, 'pinned disposable scratch');
  const settle = async () => { await delay(190); await stable(); };
  const at = ([x, y, w, h]) => [x+w/2, y+h/2];
  const rows = () => js(`[...document.querySelectorAll('[role=treeitem]')].map(e => {
    const {x,y,width,height} = e.getBoundingClientRect(); return {
      name:e.getAttribute('aria-label'), level:+e.getAttribute('aria-level'),
      selected:e.getAttribute('aria-selected') === 'true', box:[x,y,width,height]
    };
  })`);
  const button = name => js(`(() => {
    const e = [...document.querySelectorAll('button')].find(e =>
      (e.textContent.trim() === ${JSON.stringify(name)} || e.ariaLabel === ${JSON.stringify(name)}) &&
      e.getBoundingClientRect().width && e.getBoundingClientRect().left >= 0);
    if (e) { const {x,y,width,height} = e.getBoundingClientRect(); return [x,y,width,height]; }
  })()`);
  const press = async name => {
    await guard();
    await click(at(await until(() => button(name), name)));
    await settle();
  };
  if (!await button('Layers')) await press('Sidebar');
  await until(async () => (await button('Frame'))?.[0] >= 390, 'left rail open');
  await press('Layers');
  await until(() => js("!!document.querySelector('[role=tree]')"), 'Layers visible');
  assert.deepEqual(await rows(), [], 'never edit a populated document');
  await press('Frame');
  await guard();
  await drag([462, 211], [1008, 620]);
  const frame = await until(async () => (await rows()).find(e => e.level === 1 && /^Frame/.test(e.name)),
    'drawn frame');
  const drawChild = async () => {
    await press('Rectangle');
    await guard();
    await drag([535, 292], [679, 390]);
    await settle();
  };
  await drawChild();
  const expand = await js(`(() => {
    const e = document.querySelector('[role=treeitem][aria-expanded=false] button');
    if (e) { const {x,y,width,height} = e.getBoundingClientRect(); return [x,y,width,height]; }
  })()`);
  if (expand) {
    await guard();
    await click(at(expand));
    await settle();
  }
  if ((await rows()).length === 1) await drawChild();
  await press('Move');
  const rectangle = await until(async () => (await rows()).find(e => e.level === 2 && /^Rectangle/.test(e.name)),
    'drawn rectangle inside the frame');
  assert.equal((await rows()).length, 2, 'fixture contains only the two authored nodes');

  // Compute bounds from Pen's own rendered DOM, never from injected CSS.
  await js(`(() => {
    const box = e => {
      const {x,y,width,height}=e.getBoundingClientRect(); return [x,y,width,height];
    };
    const text = e => e.textContent.trim().replace(/\\s+/g,' ');
    const read = e => ({
      text:text(e).slice(0,48), box:box(e), tag:e.tagName, role:e.getAttribute('role'),
      label:e.ariaLabel || e.title || e.placeholder || null,
      value:e.matches('input,textarea') ? e.value : null,
      disabled:e.matches(':disabled'), expanded:e.ariaExpanded, pressed:e.ariaPressed,
      background:getComputedStyle(e).backgroundColor,
      pointer:getComputedStyle(e).pointerEvents
    });
    const names = new Set(['Context','Alignment','Position','Layout','Dimensions','Appearance',
      'Fill','Stroke','Effects','Code','Export']);
    window.r84Read = () => {
      const rail = [...document.querySelectorAll('div,aside,section')].find(e =>
        e.clientWidth >= 210 && box(e)[0] >= innerWidth-240 &&
        /scroll|auto/.test(getComputedStyle(e).overflowY) &&
        [...e.querySelectorAll('div,span,label')].some(n => !n.childElementCount && text(n)==='Stroke'));
      if (!rail) return null;
      const sections = {};
      for (const e of rail.querySelectorAll('div,span,label,button')) {
        const title = text(e);
        if (!names.has(title)) continue;
        for (let p=e; p && p!==rail; p=p.parentElement) {
          if (box(p)[2] >= 180 && getComputedStyle(p).borderTopWidth==='1px') {
            sections[title] ??= box(p);
            break;
          }
        }
      }
      return {rail:box(rail), scroll:rail.scrollTop, sections,
        controls:[...rail.querySelectorAll('button,input,textarea,[role=combobox]')]
          .map(read).filter(e => e.box[2] > 2 && e.box[3] > 2)};
    };
  })()`);

  const records = [];
  for (const [width, height] of viewports) {
    await size(width, height);
    await settle();
    const env = await js(`[innerWidth, innerHeight, devicePixelRatio,
      matchMedia('(prefers-color-scheme: dark)').matches, !navigator.onLine]`);
    assert.deepEqual(env, [width, height, 2, true, true]);
    const resetScroll = async () => {
      await guard();
      await cdp('Input.dispatchMouseEvent', {
        type:'mouseWheel', x:width-110, y:410, deltaX:0, deltaY:-1800
      });
      await move([width-3, 40]);
      await settle();
    };
    const capture = async (kind, target, pane) => {
      assert.deepEqual((await rows()).filter(e => e.selected).map(e => e.name), [target.name]);
      assert.equal(pane.scroll, 0);
      assert.ok(pane.sections.Position && pane.sections.Dimensions && pane.sections.Appearance);
      const {data} = await cdp('Page.captureScreenshot', {format:'png', clip:{
        x:width-232, y:0, width:232, height, scale:1
      }});
      await writeFile(join(out, `pen-${width}-${kind}.png`), Buffer.from(data, 'base64'));
      records.push({env, kind, selection:target.name, ...pane});
    };
    for (const [kind, target] of [['rectangle', rectangle], ['frame', frame]]) {
      const row = (await rows()).find(e => e.name === target.name);
      await guard();
      await click([row.box[0]+132, row.box[1]+row.box[3]/2]);
      await resetScroll();
      await capture(kind, target, await until(() => js('r84Read()'), 'real selected-layer Inspector'));
    }
    const free = await js('r84Read()');
    const vertical = free.controls.find(e => e.label === 'Vertical');
    assert.ok(vertical, 'Pen freeform frame offers Vertical');
    await guard();
    await click(at(vertical.box));
    await resetScroll();
    const flex = await until(async () => {
      const pane = await js('r84Read()');
      return pane?.controls.some(e => e.label === 'Vertical' && e.pressed === 'true') && pane;
    }, 'real Vertical settings');
    await capture('frame-vertical', frame, flex);
    await guard();
    await key('z', 'KeyZ', 4);
    await until(async () => (await js('r84Read()'))?.sections.Dimensions?.[3] === free.sections.Dimensions[3],
      'one Undo restores freeform frame at this viewport');
  }
  await writeFile(join(out, 'pen.json'), JSON.stringify(records, null, 2)+'\n');
});
