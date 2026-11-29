// Drive the real Pen head controls in the disposable, offline reference tab.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {center, sha} from '../r124-gradient-inspector/browser.mjs';

const INNER = 'Inner Shadow';
const TYPES = [INNER, 'Drop Shadow', 'Layer Blur', 'Background Blur', 'Shader'];
const SWATCH = ['E23F74','65','6','13','8'];
const cardOf = s => s.popup ?? s.effectCard;
const combo = (card, match) => card?.controls.find(c => c.role==='combobox' && match(c.label));
const typeOf = card => combo(card, s => TYPES.includes(s))?.label;

export async function exerciseEffectHeader({b,state,shot,mod,start,end,dpr,width,out}) {
  const receipt = {surface:[width,900,dpr],rect:[start,end],introduced:SWATCH,steps:[]};
  const persist = () => writeFile(join(out,'effect-actions.json'), JSON.stringify(receipt,null,2)+'\n');
  const expect = (read, why) => until(async () => read(await state()), why, 6000);
  const press = control => b.click(center(control.box));
  const waitCard = type => expect(s => typeOf(cardOf(s))===type && cardOf(s), `${type} card`);
  const open = async type => {
    await b.stable();
    const current = cardOf(await state());
    if (typeOf(current)===type) return current;
    await press(await expect(s => s.buttons.find(e => e.label===type && e.tag==='BUTTON'
      && e.role!=='combobox' && e.box[0]>width-225), `${type} effect row`));
    return waitCard(type);
  };
  const choose = async (trigger,value) => {
    assert(trigger, `${value} has a real combobox trigger`);
    await press(trigger);
    await press(await expect(s => s.buttons.find(e => e.role==='option' && e.label===value), `${value} option`));
    await b.stable();
  };
  const blend = async value => {
    await choose(combo(await open(INNER), s => !TYPES.includes(s)), value);
    await expect(s => combo(cardOf(s), v => v.toLowerCase()===value.toLowerCase()), `${value} selected`);
  };
  const getRows = s => s.effectSection?.split('\n').filter(s=>TYPES.includes(s)) ?? [];
  const undo = () => b.key('z','KeyZ',mod);
  const redo = () => b.key('Z','KeyZ',mod|8);
  const record = async (name, extra={}) => {
    const png = await shot(name);
    const img = screenPng(png), s = await state(), card = cardOf(s);
    const [x,y] = start;
    const px = (x,y) => [...img.pixel(x*dpr,y*dpr)];
    const ramp = [1,3,6,9,12,15,20,25,40,100,198,202,206,210,214,218]
      .map(depth => px(x+80,y+depth));
    const result = {name,rows:getRows(s),effectSection:s.effectSection,
      card:card && {box:card.box,type:typeOf(card),labels:card.labels,comboboxes:card.controls.filter(e=>e.role==='combobox').map(e=>e.label),values:card.inputs.map(e=>e.value)},
      ramp,digest:sha(Buffer.from(png,'base64')),...extra};
    receipt.steps.push(result);
    await persist();
    return result;
  };
  try {
    for (const [i,value] of SWATCH.entries()) {
      await press((await open(INNER)).inputs[i]);
      await b.key('a','KeyA',mod);
      await b.cdp('Input.insertText',{text:value});
      await b.key('Enter');
      await expect(s => cardOf(s)?.inputs[i]?.value.toUpperCase()===value, `authored field ${i} = ${value}`);
    }
    const original = await record('custom-normal');
    assert.deepEqual(original.card?.values,SWATCH);
    await choose(combo(await open(INNER), s=>s===INNER),INNER);
    const reselected = await record('reselect-same-type');
    assert.deepEqual(reselected.card?.values,SWATCH,'choosing the current type is a no-op');
    assert.deepEqual(reselected.ramp,original.ramp);
    await undo();
    await open(INNER);
    const undoSameType = await record('undo-after-same-type');
    assert.equal(undoSameType.card?.values[4],'4','Undo skips the same-type no-op and restores the previous blur');
    await redo();
    await expect(s => cardOf(s)?.inputs[4]?.value==='8','redo restores authored blur');

    for (const mode of ['Multiply','Screen']) {
      await blend(mode);
      const changed = await record('set-'+mode.toLowerCase());
      assert.deepEqual(changed.rows,[INNER]);
      assert.deepEqual(changed.card?.values,SWATCH);
      assert.notDeepEqual(changed.ramp,original.ramp,`${mode} changes the actual edge`);
      await undo();
      await open(INNER);
      const undone = await record('undo-'+mode.toLowerCase());
      assert.deepEqual(undone.card?.comboboxes,original.card.comboboxes);
      assert.deepEqual(undone.ramp,original.ramp,`one Undo restores the normal pixels`);
      await redo();
      await open(INNER);
      const redone = await record('redo-'+mode.toLowerCase());
      assert.deepEqual(redone.ramp,changed.ramp);
      await undo();
      await open(INNER);
    }

    for (const type of TYPES.slice(1)) {
      const name = type.toLowerCase().replaceAll(' ','-');
      await choose(combo(await open(INNER), s=>s===INNER),type);
      await expect(s => getRows(s).includes(type),`${type} replaces the visible effect row`);
      const changed = await record('convert-'+name);
      assert.deepEqual(changed.rows,[type], 'type conversion replaces rather than appending');
      if (!changed.card) {
        await open(type);
        await record('reopen-'+name);
      }
      await undo();
      await expect(s => getRows(s).includes(INNER),'Undo restores the previous effect type');
      await b.stable();
      const undoKeptCard = typeOf(cardOf(await state()))===INNER;
      await open(INNER);
      const restored = await record('undo-'+name,{undoKeptCard});
      assert.deepEqual(restored.rows,[INNER]);
      assert.deepEqual(restored.card?.values,SWATCH);
      assert.deepEqual(restored.ramp,original.ramp);
    }

    await b.key('Escape');
    await press(await expect(s=>s.effectControls.find(e=>e.icon?.includes('plus')),'Effects add control'));
    await b.stable();
    const added = await state();
    if (getRows(added).length===1) {
      await press(await expect(s=>s.buttons.find(e=>e.label==='Layer Blur'
        && /option|menuitem/.test(e.role ?? '')), 'Layer Blur add-menu item'));
      await b.stable();
    }
    await open(INNER);
    const beforeStack = await record('stack-before');
    const stack = beforeStack.rows;
    assert(stack.includes(INNER) && stack.includes('Layer Blur') && !stack.includes('Drop Shadow'));
    await choose(combo(await open(INNER), s=>s===INNER),'Drop Shadow');
    const afterStack = await record('stack-convert');
    assert.equal(afterStack.rows.length,stack.length);
    const converted = afterStack.rows.indexOf('Drop Shadow');
    assert.notEqual(converted,-1);
    assert.equal(stack[converted],INNER);
    assert.deepEqual(afterStack.rows.with(converted,INNER),stack);
    await undo();
    await expect(s=>JSON.stringify(getRows(s))===JSON.stringify(stack),'restore selected stack row');
    await open(INNER);
    const restoredStack = await record('stack-undo');
    assert.deepEqual(restoredStack.rows,stack);
    assert.deepEqual(restoredStack.ramp,beforeStack.ramp);
    receipt.ok = true;
  } catch (error) {
    receipt.error = error.message;
    await record('where-stopped');
    throw error;
  } finally {
    await persist();
  }
}
