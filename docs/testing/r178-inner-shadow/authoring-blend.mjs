// Use actual pointer, wheel and keyboard input for the floating shadow menu.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {effectCard} from './authoring-types.mjs';

const INNER = 'Inner Shadow';
const MODES = ['Normal', 'Darken', 'Multiply', 'Color burn', 'Linear Burn', 'Lighten', 'Screen',
  'Color dodge', 'Linear Dodge', 'Overlay', 'Soft light', 'Hard light', 'Difference',
  'Exclusion', 'Hue', 'Saturation', 'Color', 'Luminosity'];
const selectCases = [
  ['Multiply','multiply','pointer'],['Screen','screen','keyboard'],
  ['Linear Burn','linear_burn','pointer'],['Linear Dodge','linear_dodge','pointer'],
  ['Luminosity','luminosity','wheel-pointer'],
];
const size = ([l,t,r,b]) => [r-l,b-t];
const center = ([l,t,r,b]) => [(l+r)/2,(t+b)/2];
const reset = ui => ui.b.key('z','KeyZ',2);
const redo = ui => ui.b.key('Z','KeyZ',10);
const shot = async (ui,name) => {
  await ui.b.stable();
  const png = Buffer.from(await ui.b.shot(),'base64');
  if (name) await writeFile(join(ui.dir,name+'.png'),png);
  return png;
};

export async function blendCard(ui,value,fields) {
  const card = await effectCard(ui,INNER,fields);
  const blend = await ui.find(e=>e.parent===card.dialog.id && e.role==='combobox'
    && e.label===value && e.id!==card.trigger.id, `${value} droplet control`);
  assert.deepEqual(size(blend.box),[24,24], 'Pen-sized droplet trigger');
  assert.deepEqual([blend.box[0]-card.dialog.box[0],blend.box[1]-card.dialog.box[1]], [226,12]);
  return {...card,blend};
}

async function open(ui,current,fields) {
  const card = await blendCard(ui,current,fields);
  await ui.click(card.blend);
  await ui.find(e=>e.id===card.blend.id && e.expanded==='true','actual shadow blend menu expanded');
  const list = await ui.find(e=>e.parent===card.dialog.id && e.role==='listbox','shadow blend list');
  const [l,t,r,b] = list.box;
  assert(l>=8 && t>=8 && r<=ui.viewport[0]-8 && b<=ui.viewport[1]-8, 'menu lies in the viewport');
  const modal = await ui.find(e=>e.id===card.dialog.id,'open shadow dialog');
  return {card,list,modal};
}

const rows = (ui,list) => ui.dom().then(items=>items.filter(e=>e.parent===list.id && e.role==='option'));

async function reveal(ui,list,label,seen,slow=false) {
  const target = MODES.indexOf(label), [x,y] = center(list.box);
  assert(target>=0);
  for (let i=0;i<=20;i++) {
    const visible = await rows(ui,list);
    for (const row of visible) seen?.add(row.label);
    const item = visible.find(e=>e.label===label && Math.abs(size(e.box)[1]-26.6)<0.05);
    if (item) {
      assert(Math.abs(size(item.box)[0]-112.1)<0.05, 'actual option matches Pen row width');
      return item;
    }
    const sign = target<MODES.indexOf(visible[0]?.label) ? -1 : 1;
    await ui.b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:sign*(slow?27:102)});
    await ui.b.stable();
  }
  throw new Error(`Could not scroll to ${label} in the actual blend menu`);
}

async function choose(ui,current,label,fields,input) {
  const {list} = await open(ui,current,fields);
  if (input==='keyboard') {
    await ui.b.key('Home','Home');
    for (let i=0;i<MODES.indexOf(label);i++) await ui.b.key('ArrowDown','ArrowDown');
    await ui.b.key('Enter');
  } else {
    await ui.click(await reveal(ui,list,label));
  }
  await until(async () => !await ui.lookup(e=>e.id===list.id),'blend menu closes after selection');
  await blendCard(ui,label,fields);
}

export async function exerciseBlend(ui,{c,check,authored,values}) {
  const {b,run,viewport} = ui;
  run.stage = 'open shadow blend and inspect all modes';
  await c.reopen(values);
  const {list,modal} = await open(ui,'Normal',values);
  const checked = (await rows(ui,list)).filter(e=>e.selected==='true');
  assert.deepEqual(checked.map(e=>e.label),['Normal']);
  await shot(ui,'blend-top');
  const seen = new Set();
  await reveal(ui,list,'Luminosity',seen,true);
  assert.deepEqual([...seen],MODES,'actual wheel navigation reveals all 18 choices in order');
  const cardScrolled = await ui.find(e=>e.id===modal.id,'inspector card while blend menu is open');
  assert.deepEqual(cardScrolled.box,modal.box,'wheel scrolls menu, not Inspector');
  await shot(ui,'blend-bottom');
  await b.key('Escape');
  await c.close();
  await check('Escape from blend leaves exact original effect',[authored]);
  await c.reopen(values);
  await choose(ui,'Normal','Normal',values,'pointer');
  await check('choosing current Normal leaves the effect',[authored]);

  const samples = run.opacityPixels.samples.map(({xy})=>xy.map(v=>Math.round(v*viewport[2])));
  const pixels = async name => {
    const img = screenPng((await shot(ui,name)).toString('base64'));
    return samples.map(([x,y])=>Array.from(img.pixel(x,y)));
  };
  const normal = await pixels();
  run.blendMenu = {modes:[...seen],list:list.box,unusedEscape:true};
  run.blendChanges = [];
  const ramps = {};
  for (const [label,mode,input] of selectCases) {
    run.stage = 'choose '+label;
    const changed = {...authored,blendMode:mode};
    await choose(ui,'Normal',label,values,input);
    await check('blend-only write '+mode,[changed]);
    const ramp = await pixels('blend-'+mode);
    assert.notDeepEqual(ramp,normal, 'live canvas differs for '+mode);
    await reset(ui);
    await check('one Undo of '+mode,[authored]);
    await blendCard(ui,'Normal',values);
    assert.deepEqual(await pixels(),normal,'one Undo restores shadow pixels and retains card');
    await redo(ui);
    await check('one Redo of '+mode,[changed]);
    await blendCard(ui,label,values);
    assert.deepEqual(await pixels(),ramp,'one Redo restores shadow pixels and retains card');
    await reset(ui);
    await check('restore Normal after '+mode,[authored]);
    await blendCard(ui,'Normal',values);
    ramps[mode] = ramp;
    run.blendChanges.push({mode,input,pixels:ramp,openAfterUndoRedo:true});
  }
  assert.deepEqual(ramps.multiply,ramps.linear_burn);
  assert.notDeepEqual(ramps.screen,ramps.linear_dodge);

  run.stage = 'prepare authored blend for Save';
  await choose(ui,'Normal','Linear Dodge',values,'pointer');
  const result = await check('retain Linear Dodge for Save',[{...authored,blendMode:'linear_dodge'}]);
  await b.key('Escape');
  await c.close();
  return result;
}
