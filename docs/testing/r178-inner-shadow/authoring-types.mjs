// Extend the trusted authoring replay with the floating type picker and Save.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {isDeepStrictEqual} from 'node:util';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const INNER = 'Inner Shadow';
export const LAYER = 'Layer blur';
const OPTIONS = ['Drop shadow', INNER, LAYER, 'Background blur', 'Shader'];
const title = name => e => e.role==='dialog' && e.label===name;
const dimensions = ([x0,y0,x1,y1]) => [x0,y0,x1-x0,y1-y0];
const capture = async (ui,name) => {
  await ui.b.stable();
  await writeFile(join(ui.dir, name+'.png'), Buffer.from(await ui.b.shot(), 'base64'));
};

export async function effectCard(ui,name,values) {
  return until(async () => {
    const all = await ui.dom();
    const dialog = all.find(title(name));
    if (!dialog) return false;
    const siblings = all.filter(e=>e.parent===dialog.id);
    const trigger = siblings.find(e=>e.role==='combobox' && e.label===name);
    const fields = siblings.filter(e=>e.role==='textbox')
      .sort((a,b)=>a.box[1]-b.box[1] || a.box[0]-b.box[0]);
    return trigger && (values===undefined || isDeepStrictEqual(fields.map(f=>f.value),values))
      && {dialog,trigger,fields};
  }, `${name} actual effect card with ${values?.join('/') ?? 'live'} fields`, 4500);
}

async function typeMenu(ui,name) {
  const {dialog,trigger} = await effectCard(ui,name);
  await ui.click(trigger);
  assert.deepEqual(dimensions(trigger.box).slice(2),[210,24],'Pen-sized type trigger');
  await ui.find(e=>e.id===trigger.id && e.expanded==='true','the type combobox opened');
  const list = await ui.find(e=>e.parent===dialog.id && e.role==='listbox','type listbox in the active card');
  const choices = await until(async () => {
    const options = (await ui.dom()).filter(e=>e.parent===list.id && e.role==='option');
    return options.length===5 && options;
  }, 'five actual effect options', 4500);
  assert.deepEqual(choices.map(e=>e.label),OPTIONS);
  assert.deepEqual(choices.filter(e=>e.selected==='true').map(e=>e.label),[name]);
  const [x,y,w,h] = dimensions(list.box);
  assert(x>=8 && y>=8 && x+w<=ui.viewport[0]-8 && y+h<=ui.viewport[1]-8,'all menu rows fit the viewport');
  return {choices,list};
}

async function choose(ui,from,to,keyboard=false) {
  const menu = await typeMenu(ui,from);
  if (keyboard) {
    const movement = OPTIONS.indexOf(to) - OPTIONS.indexOf(from);
    const arrow = movement<0 ? 'ArrowUp' : 'ArrowDown';
    for (let i=0;i<Math.abs(movement);i++) await ui.b.key(arrow,arrow);
    await ui.b.key('Enter');
  } else {
    await ui.click(menu.choices.find(e=>e.label===to));
  }
  await until(async () => !(await ui.lookup(e=>e.id===menu.list.id)), 'type menu dismissed after commit', 4500);
  return dimensions(menu.list.box);
}

export async function exerciseTypes(ui,{c,check,authored,values}) {
  const {b,run} = ui;
  run.stage = 'effect type chooser';
  await c.reopen(values);
  await typeMenu(ui,INNER);
  await capture(ui,'type-menu');
  await b.key('Escape');
  await c.close();
  await check('Escape from type menu leaves the effect', [authored]);

  await c.reopen(values);
  await choose(ui,INNER,INNER);
  await check('same type keeps authored fields', [authored]);
  await effectCard(ui,INNER,values);

  const switched = [
    ['Drop shadow',{type:'shadow',offsetX:0,offsetY:4,blur:4,spread:0,color:'#00000040'},['000000','25','0','4','4'],157],
    [LAYER,{type:'blur',radius:4},['4'],97],
    ['Background blur',{type:'background_blur',radius:4},['4'],97],
    ['Shader',{type:'shader'},[],85],
  ];
  run.typeChanges = [];
  for (const [index,[name,effect,defaults,height]] of switched.entries()) {
    run.stage = `convert ${name}`;
    const input = index===0 ? 'keyboard' : 'pointer';
    const menu = await choose(ui,INNER,name,input==='keyboard');
    const expected = {...effect,visible:authored.visible};
    await check('convert to '+name, [expected]);
    const after = await effectCard(ui,name,defaults);
    assert.deepEqual(dimensions(after.dialog.box).slice(2),[262,height]);
    if (name==='Shader') {
      await ui.find(e=>e.parent===after.dialog.id && e.label==='No shader source configured','empty shader is reported in the card');
    }
    const slug = name.toLowerCase().replaceAll(' ','-');
    await capture(ui,'converted-'+slug);
    await b.key('z','KeyZ',2);
    await check('one Undo of '+name, [authored]);
    await effectCard(ui,INNER,values);
    await b.key('Z','KeyZ',10);
    await check('one Redo of '+name, [expected]);
    await effectCard(ui,name,defaults);
    await b.key('z','KeyZ',2);
    await check('restore authored shadow after '+name, [authored]);
    await effectCard(ui,INNER,values);
    run.typeChanges.push({name,input,menu,card:dimensions(after.dialog.box),defaults,historyKeptCard:true});
  }

  run.stage = 'edit converted radius';
  await choose(ui,INNER,LAYER);
  const {fields} = await effectCard(ui,LAYER,['4']);
  await ui.click(fields[0]);
  await until(() => b.js('document.activeElement.id === "op-ime-input"'),'real compact radius IME');
  await b.key('a','KeyA',2);
  await b.cdp('Input.insertText',{text:'13.5'});
  await effectCard(ui,LAYER,['13.5']);
  const blur = {type:'blur',radius:4,visible:authored.visible};
  await check('radius draft not applied until Enter',[blur]);
  await b.key('Enter');
  const saved = await check('commit converted radius',[{...blur,radius:13.5}]);
  await effectCard(ui,LAYER,['13.5']);
  await capture(ui,'radius-authored');
  await b.key('Escape');
  await until(async () => !await ui.lookup(title(LAYER)),'close blur card before Save');
  return saved;
}
