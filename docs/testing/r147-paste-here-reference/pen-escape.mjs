// Additional signed-out R147 control. Only the guest page's clipboard exists.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {center, itemName, openGuest} from './session.mjs';

const [outArg]=process.argv.slice(2);
assert(outArg,'Usage: node pen-escape.mjs NEW_OUT');
const out=resolve(outArg);
await mkdir(out);

for(const width of [1298,760]){
  const reference=JSON.parse(await readFile(new URL('pen-'+width+'.json',import.meta.url)));
  await withChrome(async b=>{
    const s=await openGuest(b,reference.view);
    const outline=ui=>ui.rows.map(({label,level,selected})=>({label,level,selected}));
    const pass=async()=>s.settled(320);
    const {drag}=reference.drawn[0];
    const point=reference.cases.selectedContainer.menu.point;
    const source=center([...drag[0],drag[1][0]-drag[0][0],drag[1][1]-drag[0][1]]);
    const push=async label=>b.click(center((await s.button(label)).box));

    await push('Sidebar');
    await pass();
    await push('Layers');
    await pass();
    await b.click([drag[1][0]+15,drag[1][1]+12]);
    await push('Rectangle');
    await pass();
    await b.drag(...drag);
    await until(async()=>(await s.read()).rows.some(r=>r.selected),'draw one scratch Rectangle');
    await push('Move');
    await pass();
    await b.click(source,{button:'right'});
    await b.click(center((await s.item('Copy')).box));
    const wire=await until(async()=>await s.copyWire(),'actual Copy wrote its node carrier');
    assert.equal(wire.length,1);
    assert.equal(wire[0].type,'rectangle');
    const io=()=>b.js('r147.io');
    const clipboard=await io();
    assert.equal(clipboard.length,1);
    assert.equal(clipboard[0].method,'write');
    assert(clipboard[0].activation);
    await pass();
    const before=outline(await s.read());
    assert(before[0].selected);

    assert((await s.target(point)).insideCanvas);
    await b.click(point,{button:'right'});
    const blankMenu=async()=>{
      const ui=await s.read();
      return ui.menus.find(m=>m.items.map(itemName).join(',')==='Paste here,Settings');
    };
    await until(blankMenu,'actual blank canvas menu');
    await pass();
    const menu=await blankMenu();
    assert.deepEqual(menu.box,reference.cases.selectedContainer.menu.box);
    const open=outline(await s.read());
    assert.deepEqual(open,before.map(row=>({...row,selected:false})));
    await b.key('ArrowDown');
    const row=await until(async()=>{
      const ui=await s.read();
      const item=ui.menus[0]?.items[0];
      return ui.active.label==='Paste here'&&item?.state.highlighted&&item;
    },'ArrowDown focuses and highlights Paste here');
    const focus=await s.accessible(row.id);
    assert.equal(focus.role,'menuitem');
    assert(focus.properties.focused);

    await b.key('Escape');
    await pass();
    const after=await s.read();
    assert.equal(after.menus.length,0);
    assert.equal(after.active.tag,'BODY');
    assert.deepEqual(outline(after),open);
    assert.deepEqual(await io(),clipboard,'hover and Escape do not read or overwrite Copy');
    await b.key('z','KeyZ',s.modifier);
    const undone=await until(async()=>{
      const ui=await s.read();
      return ui.rows.length===0&&ui;
    },'the next Undo removes the only actual edit, the drawn Rectangle');
    const keys=await b.js('r147.input.filter(e=>e.type==="keydown").map(e=>[e.key,e.trusted,e.modifiers])');
    const observed={browser:s.browser,view:reference.view,network:s.network(),point,menu:menu.box,
      before,open,keyboard:{name:focus.name,focused:focus.properties.focused,highlighted:row.state.highlighted},
      after:{outline:outline(after),focus:after.active.tag,menus:after.menus.length,clipboardUnchanged:true},
      nextUndo:{outline:outline(undone)},keys};
    await writeFile(join(out,'pen-escape-'+width+'.json'),JSON.stringify(observed,null,2)+'\n');
    console.log('Pen Escape',width,'passed');
  });
}
