// Observe public Pen canvas behavior in two anonymous disposable documents.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const out = resolve(process.argv[2] ?? 'target/pen-alignment-workspace/r274-reference');
const source = 'https://app.pen.dev/';
const viewport = [1298, 1029, 2];
await mkdir(out, {recursive:true});

const locate = (selector, predicate) => `(() => {
  for(const e of document.querySelectorAll(${JSON.stringify(selector)})) {
    const b=e.getBoundingClientRect(), x=b.x+b.width/2, y=b.y+b.height/2;
    if (b.width>0 && b.height>0 && b.x>=0 && b.right<=innerWidth && (${predicate}) &&
        e.contains(document.elementFromPoint(x,y))) return [x,y];
  }
  return null;
})()`;
const button = name => locate('button', `e.ariaLabel===${JSON.stringify(name)}`);
const label = name => locate('button', `e.textContent.trim()===${JSON.stringify(name)}`);
const inspector = `(() => ({
  variant:document.querySelector('[role=combobox][aria-label="variant"]')?.textContent.trim() ?? null,
  inputs:[...document.querySelectorAll('input')].filter(e=>e.getBoundingClientRect().x>1060)
    .map(e=>e.value)
}))()`;

const results = {};
for (const kind of ['group', 'member']) {
  results[kind] = await withChrome(async b => {
    const click = async (target, message) => b.click(await until(()=>b.js(target), message, 10000));
    const shot = async name => {
      await b.stable();
      await writeFile(join(out, name+'.png'), Buffer.from(await b.shot(),'base64'));
    };
    await b.size(...viewport);
    await b.cdp('Page.navigate',{url:source});
    await until(()=>b.js("document.body?.innerText.includes('Sign In') && !!document.querySelector('canvas')"),
      'anonymous Pen canvas', 25000);
    await click(button('Frame'), 'Frame tool');
    await b.drag([428,355],[565,427]);
    await click(label('Create Component'), 'mark scratch frame as a source');
    await click(label('Create Variants'), 'create two members');
    await until(async()=> (await b.js(inspector)).variant === 'Frame 1-2', 'new member selected', 8000);
    await shot('pen-created-member');
    let point, expected;
    if (kind === 'group') {
      await b.click([900,560]);
      await shot('pen-dashed-group');
      await b.click([445,320]);
      await until(()=>b.js("document.body.innerText.includes('Variant properties')"), 'selected group');
      await shot('pen-selected-group');
      point = [608,463];
      expected = 'Frame 1-3';
    } else {
      await click(locate('input', "e.value==='137' && e.getBoundingClientRect().x>1060"),
        'width of the selected second member');
      await b.key('a','KeyA',4);
      await b.cdp('Input.insertText',{text:'119'});
      await b.key('Enter');
      await until(async()=> (await b.js(inspector)).inputs.includes('119'), 'resize second source');
      await shot('pen-member-resized');
      point = [674,443];
      expected = 'Frame 1-2-2';
    }
    const before = await b.js(inspector);
    await b.move(point);
    if (kind === 'group') await shot('pen-group-plus-hover');
    await b.down(point);
    const onDown = await until(async()=> {
      const value = await b.js(inspector);
      return value.variant === expected && value;
    }, `new variant ${expected} before mouse release`, 8000);
    await shot(`pen-${kind}-on-down`);
    await b.up(point);
    await b.stable();
    assert.deepEqual(await b.js(inspector), onDown);
    assert.deepEqual(onDown.inputs.slice(0,6), kind === 'group'
      ? ['Frame 1','334','20','0°','137','72']
      : ['Frame 1','316','20','0°','119','72']);
    return {point, before, onDown, unchangedOnRelease:true};
  });
}
await writeFile(join(out,'reference.json'), JSON.stringify({source,viewport,results},null,2)+'\n');
console.log('Pen group and member Add commit distinct named sources on mouse down');
