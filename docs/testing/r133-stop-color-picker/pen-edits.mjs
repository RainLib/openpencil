// Guest-only Pen reference for the editable format fields. No eyedropper or clipboard.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pen } from '../r124-gradient-inspector/pen.mjs';
import { center } from '../r124-gradient-inspector/browser.mjs';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';

const [out, lane = 'both'] = process.argv.slice(2);
assert(out && ['both','wide','narrow'].includes(lane), 'Supply OUT [both|wide|narrow]');

function visibleControls() {
  const box = e => {
    const r = e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height];
  };
  const onScreen = e => box(e)[2]>1 && box(e)[3]>1 && getComputedStyle(e).visibility==='visible';
  const get = (root,q) => [...(root?.querySelectorAll(q) ?? [])].filter(onScreen);
  const picker = get(document,'[role=dialog][data-state=open]').find(e =>
    !get(e,'input').some(i=>/\d%$/.test(i.value)) && get(e,'[role=combobox]').length);
  const fields = get(picker,'input');
  const control = e => ({
    box:box(e), label:e.getAttribute('aria-label')||e.innerText.trim(),
    value:e.value, type:e.getAttribute('type'), title:e.title,
  });
  const active = document.activeElement;
  return {format:get(picker,'[role=combobox]').map(control)[0], fields:fields.map(control),
    options:get(document,'[role=listbox] [role=option]').map(control),
    focus:fields.indexOf(active), active:{tag:active.tagName,role:active.getAttribute('role'),box:box(active)}};
}

async function observe({b, at, read, click, ensureEditor, esc, enter, mod, stageStops, receipt}) {
  const ui = () => b.js(`(${visibleControls})()`);
  const steps = receipt.formatEdits = {};
  const wait = (fn, label) => until(async()=>fn(await ui()),label,8000);
  const snapshot = async (name,paint = false) => {
    const state = await at(name,{paint});
    const now = await ui();
    return steps[name]={stops:stageStops(state), format:now.format?.label, fields:now.fields.map(f=>f.value),
      focus:now.focus, active:now.active, paint:state.paint};
  };
  async function open(row = 0) {
    if (!(await ui()).format) await click((await ensureEditor()).rows[row].swatch);
    await wait(s=>s.format,'color picker opened');
  }
  async function format(label) {
    await open();
    const combo=(await ui()).format;
    if (combo.label===label) return;
    await click(combo.box);
    const option=await wait(s=>s.options.find(o=>o.label===label),label+' option');
    await click(option.box);
    await wait(s=>s.format?.label===label && !s.options.length,label+' selected');
  }
  async function edit(field, value, tag, finish = enter) {
    const {box} = (await ui()).fields[field];
    await b.click(center(box));
    await wait(s=>s.focus===field,tag+' field focused');
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text:value});
    await snapshot(tag+'-draft');
    await finish();
    await snapshot(tag+'-after');
  }

  await open();
  await snapshot('rgba-original');
  await edit(0,'64','rgba-red',()=>b.key('Tab'));
  await edit(3,'0.5','rgba-alpha');
  await format('HEX');
  await snapshot('hex-view');
  await edit(0,'FF8426','hex-rgb');
  await edit(0,'11223340','hex-rgba');
  await edit(0,'not-hex','hex-invalid');
  await format('CSS');
  await snapshot('css-view');
  await edit(0,'rgba(32, 96, 224, 0.25)','css-rgba');
  await edit(0,'rgb(200, 60, 50)','css-rgb');
  await edit(0,'rebeccapurple','css-name');
  await edit(0,'notacolor','css-invalid');
  await format('HSL');
  await snapshot('hsl-view');
  await edit(0,'180','hsl-hue',()=>b.key('Tab'));
  await edit(3,'0.625','hsl-alpha');
  await esc();
  await snapshot('hsl-close',true);
  await open();
  await snapshot('hsl-same-stop');
  await esc();
  await open(1);
  await snapshot('other-stop');
  await click((await ui()).format.box);
  await wait(s=>s.options.length===4,'format menu visible again');
  await esc();
  await snapshot('menu-escape');
  assert((await read()).gradient && !(await ui()).format,'one Escape closes the menu and nested picker only');
}

const all = {};
for (const [name,width] of [['wide',1100],['narrow',760]]) {
  if(lane!=='both' && lane!==name) continue;
  await pen(join(out,name),[width,760,2],observe);
  const r = JSON.parse(await readFile(join(out,name,'receipt.json')));
  all[name] = {view:r.view,browser:r.browser,fixture:r.fixture,editorChunk:r.network.publicEditorChunk,
    applicationOrProviderRequestsDelivered:r.network.applicationOrProviderRequestsDelivered,steps:r.formatEdits};
  console.log(`R133b ${name}: editable formats, alpha and focus measured`);
}
await writeFile(join(out,'edits.json'),JSON.stringify(all,null,2)+'\n');
