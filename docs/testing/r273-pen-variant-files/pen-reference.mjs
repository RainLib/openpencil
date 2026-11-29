// Observe the variant set Inspector and canvas of an anonymous scratch file.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const out = resolve(process.argv[2] ?? 'target/pen-alignment-workspace/r273-pen-reference');
const source = 'https://app.pen.dev/';
const viewport = [1298, 1029, 2];
await mkdir(out, {recursive:true});
const locate = (selector, predicate) => `(() => {
  for(const e of document.querySelectorAll(${JSON.stringify(selector)})) {
    const b=e.getBoundingClientRect(), x=b.x+b.width/2, y=b.y+b.height/2;
    if (b.width>0&&b.height>0&&b.x>=0&&b.right<=innerWidth&&(${predicate})&&
        e.contains(document.elementFromPoint(x,y))) return [x,y];
  }
  return null;
})()`;
const button = label => locate('button', `e.ariaLabel===${JSON.stringify(label)}`);
const label = text => locate('button', `e.textContent.trim()===${JSON.stringify(text)}`);

await withChrome(async b => {
  const click = async (target, name) => b.click(await until(()=>b.js(target), name, 10000));
  const shot = async name => {
    await b.stable();
    await writeFile(join(out, name+'.png'),Buffer.from(await b.shot(),'base64'));
  };
  await b.size(...viewport);
  await b.cdp('Page.navigate',{url:source});
  await until(()=>b.js(`document.body?.innerText.includes('Sign In')&&!!document.querySelector('canvas')`), 'anonymous canvas', 25000);
  await click(button('Frame'), 'Frame tool');
  await b.drag([428,355],[565,427]);
  await click(label('Create Component'), 'mark source component');
  await click(label('Create Variants'), 'create two variant members');
  await b.stable();
  // At 100% zoom the just-created group's header is above the drawn frame.
  await b.click([445,320]);
  await until(()=>b.js(`document.body.innerText.includes('Variant properties')`), 'selected group');
  if (!await b.js(button('Layers'))) {
    await click(button('Sidebar'), 'open sidebar');
    await b.stable();
  }
  if (await b.js(`document.querySelector('button[aria-label="Layers"]')?.getAttribute('aria-pressed')`) !== 'true') {
    await click(button('Layers'), 'Layers tab');
  }
  const selected = await until(()=>b.js(`document.body.innerText.includes('Variant properties') &&
    [...document.querySelectorAll('input')].filter(e=>e.getBoundingClientRect().x>1060).map(e=>e.value)`), 'variant Inspector');
  assert.ok(selected.includes('variant'));
  await shot('pen-selected-group');
  await b.click([880,595]);
  await until(()=>b.js(`!document.body.innerText.includes('Variant properties')`),'clear group selection');
  await shot('pen-unselected-group');
  const state = {source, viewport, selectedInputs: selected, scope:'Visual reference only. This scratch Web editor did not write a local .pen file.'};
  await writeFile(join(out,'reference.json'),JSON.stringify(state,null,2)+'\n');
});
