import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import test from 'node:test';
import {penLayoutTopLeft} from './model.mjs';

const widths=[1298,760];
const read=async file=>JSON.parse(await readFile(new URL(file,import.meta.url)));
const pen=await Promise.all(widths.map(w=>read('pen-'+w+'.json')));
const xy=n=>[n.x,n.y];
const round=v=>+v.toFixed(6);
const sub=(a,b)=>a.map((v,i)=>round(v-b[i]));
const min=nodes=>nodes.map(penLayoutTopLeft)
  .reduce((a,p)=>p.map((v,i)=>Math.min(v,a[i])),[Infinity,Infinity]);

test('the intrinsic Text layout origin anchors the paste, not the glyph ink',()=>{
  assert.deepEqual(pen[0].textFields,{X:'-117',Y:'-287',W:'55',H:'19'});
  for(const r of pen){
    const c=r.cases.text,[node]=c.after;
    assert.equal(node.type,'text');
    assert.equal(node.content,'R150 gj');
    assert.equal(node.width,undefined);
    assert.equal(node.height,undefined);
    assert.deepEqual(xy(node),c.cursor);
    assert.deepEqual(sub(c.ink.text.after,c.point).slice(0,2),[1.5,4]);
    assert.deepEqual(c.ink.text.after.slice(2),[52,15]);
    assert.deepEqual(c.ink.text.before.slice(2),[52,15]);
    assert.equal(r.font.sha256,'0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8');
  }
});

test('a copied Frame goes at the root without translating or reusing its child',()=>{
  for(const [i,r] of pen.entries()){
    const c=r.cases.frame, [before]=c.before, [after]=c.after;
    const first=before.children[0], child=after.children[0];
    assert.equal(after.type,'frame');
    assert.equal(after.layout,'none');
    assert.deepEqual(xy(after),c.cursor);
    assert.equal(c.afterOutline[0].level,1);
    assert.equal(after.children.length,1);
    assert.notEqual(child.id,first.id);
    assert.deepEqual({...child,id:first.id},first);
    assert.deepEqual(xy(child),[[26,26],[14,29]][i]);
    assert.deepEqual(c.ink.frame.after.slice(0,2),c.point);
  }
});

test('a turned solid Rectangle anchors its transformed envelope instead of the wire corner',()=>{
  for(const [i,r] of pen.entries()){
    const c=r.cases.rotated,[before]=c.before,[after]=c.after;
    assert.equal(round(after.rotation-before.rotation),360);
    assert.deepEqual(sub(xy(after),c.cursor),[0,[46,29][i]]);
    assert.deepEqual(sub(penLayoutTopLeft(after),c.cursor),[0,0]);
    assert.deepEqual(sub(c.ink.rotated.after,c.point).slice(0,2),[.5,.5]);
  }
});

test('a mixed batch uses one layout-and-transform union delta, preserving reverse order',()=>{
  for(const [i,r] of pen.entries()){
    const c=r.cases.mixed;
    const expected=[[300,202.5],[176.364737,241]][i];
    assert.deepEqual(c.before.map(n=>n.type),['frame','text','rectangle']);
    assert.deepEqual(sub(c.cursor,min(c.before)),expected);
    assert.deepEqual(sub(min(c.after),c.cursor),[0,0]);
    assert.deepEqual(c.offsets,Array(3).fill(expected));
    assert.deepEqual(c.rootOrder,c.after.map(n=>n.id).reverse());
  }
});

test('trusted offline activations add fresh roots and the next Undo clears the batch',()=>{
  for(const r of pen){
    assert(!r.failure);
    assert.equal(r.network.applicationOrProviderRequestsDelivered,0);
    assert.equal(r.trusted.filter(e=>e.type==='keydown'&&e.key==='z'&&e.trusted).length,4);
    assert.equal(r.trusted.filter(e=>e.type==='click'&&e.label==='Paste here'&&e.trusted).length,4);
    for(const c of Object.values(r.cases)){
      assert.equal(c.pasteIo.length,1);
      assert.equal(c.pasteIo[0].method,'read');
      assert(c.pasteIo[0].activation);
      assert.equal(c.close[0],0);
      assert.deepEqual(c.selection,c.after.map(n=>n.id));
      assert(c.after.every(node=>c.before.every(n=>n.id!==node.id)));
      assert.deepEqual(c.undo,c.beforeOutline);
    }
  }
});

test('the R147 Web guard declines the new cases but keeps its Rectangle control',async()=>{
  const r=await read('web-baseline.json');
  assert.equal(r.mode,'baseline');
  assert(!r.failure);
  for(const w of widths){
    const lane=r.lanes[w], cases=lane.cases;
    for(const name of ['note','board','turn','note,board,turn'])assert(cases[name].declined);
    assert.deepEqual(cases['rectangle-control'],{
      poses:[['rectangle',...sub(lane.point,lane.origin)]],undo:true,
    });
  }
});
