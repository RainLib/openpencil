// Offline readback of actual .op bytes. This script cannot create a link.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const seed=JSON.parse(await readFile(new URL('./two-screen.op',import.meta.url)));
const [path,mode='linked']=process.argv.slice(2);
assert(path&&['baseline','linked'].includes(mode),'Usage: node verify.mjs FILE [baseline|linked]');
const doc=JSON.parse(await readFile(path,'utf8'));
function nodes(source) {
  assert.equal(source.pages.length,2);
  return source.pages.map(({children})=>{
    assert.equal(children.length,1);
    const [frame]=children;
    assert.equal(frame.type,'frame');
    assert.equal(frame.children.length,1);
    const [cta]=frame.children;
    assert.equal(cta.type,'rectangle');
    return {frame,cta};
  });
}
const original=nodes(seed), active=nodes(doc);
for(const {frame,cta} of original) {
  assert(!Object.hasOwn(frame,'screen')&&!Object.hasOwn(cta,'events'),'seed must not pre-author routes');
}
const [{frame:a,cta:go},{frame:b,cta:back}]=active;
const wire={screens:[a.screen??null,b.screen??null],go:go.events??null,back:back.events??null};
if(mode==='linked') {
  assert.deepEqual(wire.screens,['/','/b']);
  assert.deepEqual(wire.go,{onTap:[{push:{path:'"/b"',transition:{kind:'fade',durationMs:800}}}]});
  assert.deepEqual(wire.back,{onTap:[{pop:null}]});
} else {
  assert.deepEqual(wire,{screens:[null,null],go:null,back:null});
}
for(const {frame,cta} of active) {
  if(mode==='linked'){delete frame.screen;delete cta.events;}
}
// Save may add the omitted UI metadata. Compare all authored content.
delete doc.editorMeta;
assert.deepEqual(doc,seed,'page order, type, IDs, geometry, styling and unrelated authored content');
console.log(JSON.stringify({mode,...wire}));
