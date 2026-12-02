import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import test from 'node:test';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const asset=file=>readFile(new URL(file,import.meta.url));
const load=async file=>JSON.parse(await asset(file));
const widths=[1298,760];
const pen=Object.fromEntries(await Promise.all(widths.map(async w=>[w,await load('pen-'+w+'.json')])));
const subtract=(a,b)=>a.map((v,i)=>v-b[i]);
const pos=node=>[node.x,node.y];
const outline=items=>items.map(({label,level})=>[label,level]);
const selected=items=>items.filter(r=>r.selected).map(r=>r.row);

test('offline empty clipboard leaves Paste here enabled and returns focus without insertion',()=>{
  for(const w of widths){
    const r=pen[w], c=r.empty;
    assert(!r.failure&&r.offlineBeforeActions);
    assert.equal(r.network.applicationOrProviderRequestsDelivered,0);
    assert.deepEqual(c.menu.items.map(x=>x.name),['Paste here','Settings']);
    assert.deepEqual(c.menu.box,[c.menu.point[0]+2,c.menu.point[1]-5,160,73]);
    const [x,y]=c.menu.box;
    assert.deepEqual(c.menu.items.map(i=>i.box),[[x+4,y+4,152,28],[x+4,y+41,152,28]]);
    for(const state of [c.idle,c.hover]){
      assert.equal(state.ax.role,'menuitem');
      assert.equal(state.ax.name,'Paste here');
      assert(state.ax.properties.focusable);
      assert(!state.ax.properties.disabled);
      assert.equal(state.state.ariaDisabled,null);
      assert(!state.state.disabled&&!state.state.dataDisabled);
    }
    assert.equal(c.idle.focus.role,'menu');
    assert(!c.idle.state.highlighted);
    assert.equal(c.hover.focus.label,'Paste here');
    assert(c.hover.state.highlighted&&c.hover.ax.properties.focused);
    assert.deepEqual(c.idle.swatch,[39,39,42]);
    assert.deepEqual(c.hover.swatch,[59,130,246]);
    assert.deepEqual(c.after.clipboard,[{method:'read',types:[],activation:true}]);
    assert.deepEqual(c.after.outline,[]);
    assert.equal(c.after.menus,0);
    assert.equal(c.after.focus.tag,'BODY');
  }
});

test('the tracked idle and hover pixels belong to the measured local menu row',async()=>{
  const menu=pen[1298].empty.menu.box;
  for(const type of ['idle','hover']){
    const state=pen[1298].empty[type], image=screenPng((await asset('pen-1298-empty-'+type+'.png')).toString('base64'));
    assert.deepEqual([image.width,image.height],[320,146]);
    const [x,y,w,h]=state.box;
    const point=[(x+w-13-menu[0])*2,(y+h/2-menu[1])*2].map(Math.floor);
    assert.deepEqual([...image.pixel(...point)],state.swatch);
  }
});

test('original context point is the root origin even after a frame selection and a left flip',()=>{
  const expected={
    1298:[[49,-106.5],[255,263.5]],
    760:[[95,42],[256,205]],
  };
  for(const w of widths){
    const {single:a,selectedContainer:b}=pen[w].cases;
    assert.equal(b.before.selectedContainer,pen[w].frame.id);
    assert.deepEqual(selected(b.before.outline),[0]);
    assert.deepEqual(b.menu.selection,[]);
    for(const [i,c] of [a,b].entries()){
      assert.deepEqual(c.placement.cursorDoc,subtract(c.menu.point,c.before.origin));
      assert.deepEqual(c.placement.cursorDoc,expected[w][i]);
      assert.deepEqual(c.placement.docsAfter,[expected[w][i]]);
      assert.equal(c.placement.parent,null);
      assert.deepEqual(c.placement.levels,[1]);
      assert.notDeepEqual(c.activation.point,c.menu.point);
    }
    assert.deepEqual(subtract(b.placement.docsAfter[0],a.placement.docsAfter[0]),
      subtract(b.menu.point,a.menu.point));
  }
  const compact=pen[760].cases.selectedContainer;
  assert.deepEqual(compact.menu.point,[662,585]);
  assert.deepEqual(compact.menu.box,[500,580,160,73]);
  assert.equal(compact.menu.box[0]+compact.menu.box[2]+2,compact.menu.point[0]);
});

test('two copy orders keep one group translation and reverse payload order at the front',()=>{
  const {multi:a,multiReverse:b}=pen[1298].cases;
  for(const c of [a,b]){
    assert.deepEqual(c.placement.unionTopLeft,c.placement.cursorDoc);
    assert(!c.placement.docsAfter.some(p=>subtract(p,c.placement.cursorDoc).every(n=>n===0)));
    assert.deepEqual(c.placement.docsAfter.map((p,i)=>subtract(p,c.placement.docsBefore[i])),
      Array(2).fill(c.placement.worldOffset));
    assert.deepEqual(c.stacking,[...c.placement.selectedIds].reverse());
    assert.deepEqual(selected(c.after.outline),[0,1]);
  }
  assert.deepEqual(a.seed.nodes.map(n=>n.width),[74,45]);
  assert.deepEqual(b.seed.nodes.map(n=>n.width),[45,74]);
  assert.deepEqual(subtract(a.placement.docsAfter[1],a.placement.docsAfter[0]),[138,-32]);
});

test('the wide Enter activation reuses the pointer-open anchor',()=>{
  const r=pen[1298], c=r.cases.keyboard;
  assert.equal(c.activation.path,'ArrowDown then Enter');
  assert.equal(c.activation.focused.label,'Paste here');
  assert.deepEqual(c.placement.docsAfter,[[123,345.5]]);
  assert.deepEqual(c.placement.docsAfter[0],subtract(c.menu.point,c.before.origin));
  const key=r.trusted.find(e=>e.type==='keydown'&&e.key==='Enter');
  assert(key.trusted&&key.label==='Paste here');
});

test('Escape preserves the post-open selection and the next real Undo',async()=>{
  for(const width of widths){
    const r=await load('pen-escape-'+width+'.json');
    assert.deepEqual(r.view,pen[width].view);
    assert.deepEqual(r.menu,pen[width].cases.selectedContainer.menu.box);
    assert.deepEqual(r.keys.map(([key,trusted])=>[key,trusted]),[
      ['ArrowDown',true],['Escape',true],['z',true],
    ]);
    assert.deepEqual(r.keyboard,{name:'Paste here',focused:true,highlighted:true});
    assert(r.before[0].selected&&!r.open[0].selected);
    assert.deepEqual(r.after.outline,r.open);
    assert(r.after.clipboardUnchanged);
    assert.equal(r.after.focus,'BODY');
    assert.equal(r.after.menus,0);
    assert.deepEqual(r.nextUndo.outline,[]);
    assert.equal(r.network.applicationOrProviderRequestsDelivered,0);
  }
});

test('each paste selects fresh editable root IDs, leaves its originals intact and undoes once',()=>{
  for(const w of widths){
    const r=pen[w], cases=Object.values(r.cases);
    assert.equal(cases.length,w===1298?5:2);
    assert.equal(r.trusted.filter(e=>e.type==='keydown'&&e.key==='z').length,cases.length);
    for(const c of cases){
      const witnesses=c.selectedCopy.nodes;
      const ids=witnesses.map(n=>n.id);
      assert.deepEqual(ids,c.placement.selectedIds);
      assert.equal(new Set(ids).size,c.seed.nodes.length);
      assert(witnesses.every(n=>!c.seed.nodes.some(old=>old.id===n.id)));
      assert.deepEqual(c.originalsWhilePasted,c.seed.nodes);
      for(const pasted of witnesses){
        const src=c.seed.nodes.find(n=>n.width===pasted.width&&n.height===pasted.height);
        const {id,x,y,...content}=pasted;
        const {id:oldId,x:oldX,y:oldY,...oldContent}=src;
        assert.deepEqual(content,oldContent);
        assert.deepEqual(subtract(pos(pasted),pos(src)),c.placement.worldOffset);
      }
      const n=ids.length;
      assert.deepEqual(outline(c.after.outline.slice(n)),outline(c.before.outline));
      assert.deepEqual(selected(c.after.outline),Array.from({length:n},(_,i)=>i));
      assert.deepEqual(c.undo.selectionBeforeUndo,selected(c.after.outline));
      assert.deepEqual(outline(c.undo.outline),outline(c.before.outline));
      assert.deepEqual(selected(c.undo.outline),[]);
      assert.equal(c.after.menus,0);
      assert.equal(c.after.focus.tag,'BODY');
      assert.equal(c.undo.focus.tag,'BODY');
      assert.equal(c.before.zoom,'100%');
      assert.equal(c.after.zoom,'100%');
      assert.deepEqual(c.after.sourceInk,c.before.sourceInk);
      assert.deepEqual(c.after.clipboard,[{method:'read',types:[['text/html','text/plain']],activation:true}]);
      assert(r.trusted.some(e=>e.type==='contextmenu'&&e.trusted&&e.at.every((v,i)=>v===c.menu.point[i])));
    }
  }
});

test('the supplied OpenPencil predecessor has only Settings at the same blank targets',async()=>{
  const r=await load('openpencil-baseline.json');
  assert.equal(r.mode,'baseline');
  for(const w of widths){
    const {root,rows,unchanged}=r.lanes[w].baseline;
    assert.equal(root.name,'Canvas');
    assert.deepEqual(rows,['Settings']);
    assert.deepEqual(root.box.slice(2),[160.40625,36]);
    assert(unchanged);
  }
});
