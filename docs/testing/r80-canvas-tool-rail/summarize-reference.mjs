#!/usr/bin/env node
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [pen, baseline, matched] = process.argv.slice(2);
assert(pen && baseline && matched,
  'Usage: summarize-reference.mjs /pen-output /baseline-output /root-r77-integrated');
const read = async (dir,name) => JSON.parse(await readFile(join(dir,name),'utf8'));
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const png = async (dir,file) => {
  const bytes = await readFile(join(dir,file));
  return {image:screenPng(bytes), sha256:sha(bytes)};
};
const get = (i,x,y) => [...i.pixel(Math.floor(x*2),Math.floor(y*2))];
const samples = (i,x,y) => ({surface:get(i,x+7,y+83), move:get(i,x+18,y+50),
  moveEdge:get(i,x+18,y+48.5), bandEdge:get(i,x+18,y+0.5), frame:get(i,x+18,y+202)});
const baselineMeta = await read(baseline,'complete.json');
const receipt = {reference:await read(pen,'complete.json'),
  productBaseline:{wasmSha256:baselineMeta.digest, browser:baselineMeta.browser.product},
  matchedR77:{}, view:{}};
for (const file of ['c-away.png','pen-c-away.png']) {
  const {image,sha256} = await png(matched,file);
  receipt.matchedR77[file] = {sha256,samples:samples(image,394,248)};
}
for (const lane of ['wide','narrow']) {
  const {initial,expanded,menu,escape,scale,restored,shapeMenu,shapeEscape,edit} = await read(pen,lane+'.json');
  const phases = ['rail','expanded','hover','selection-menu','scale','ellipse','ellipse-undo'];
  const proof = Object.fromEntries(await Promise.all(phases.map(async phase => [phase,await png(pen,`${lane}-${phase}.png`)])));
  const before = await png(baseline,`${lane}-expanded.png`);
  const beforeHover = await png(baseline,`${lane}-frame-hover.png`);
  const [x,y] = initial.bands[0].box;
  const [bx,by] = baselineMeta.phase[lane].start.find(c=>c.id==='3000').box;
  const dims = edit.from.map((v,i)=>2*(v+[29,22][i]));
  const added = get(proof.ellipse.image,dims[0]/2,dims[1]/2);
  const previous = get(proof.expanded.image,dims[0]/2,dims[1]/2);
  const undone = get(proof['ellipse-undo'].image,dims[0]/2,dims[1]/2);
  assert.notDeepEqual(added,previous);
  assert.deepEqual(undone,previous);
  receipt.view[lane] = {
    viewport:initial.size, bands:initial.bands.map(c=>c.box),
    closedSlots:Object.fromEntries(initial.rail.map(c=>[c.label,c.box])),
    expandedSlots:Object.fromEntries(expanded.rail.map(c=>[c.label,c.box])),
    moveTools:{menu:menu.menu[0].box, rows:menu.menu.slice(1).map(c=>({text:c.text,box:c.box,checked:c.checked})),
      escape:escape.focus.label, scaleClick:scale.move.label, letterV:restored.move.label,
      trusted:[...menu.events,...escape.events,...scale.events].filter(e=>e.trusted && ['pointerup','keydown','focusin'].includes(e.type))},
    primitives:{box:shapeMenu.menu[0].box,rows:shapeMenu.menu.slice(1).map(c=>c.text),escape:shapeEscape.focus.label},
    primitiveEdit:{from:edit.from,to:edit.to,sample: {previous,added,undone},
      trusted:edit.state.events.filter(e=>e.trusted && ['pointerup','keydown'].includes(e.type))},
    pen:{...samples(proof.rail.image,x,y),frameHover:get(proof.hover.image,x+18,y+202),
      sha256:Object.fromEntries(Object.entries(proof).map(([phase,c])=>[phase,c.sha256]))},
    productBaseline:{...samples(before.image,bx,by), frameHover:get(beforeHover.image,bx+18,by+202),
      sha256:before.sha256, slots:Object.fromEntries(baselineMeta.phase[lane].start.map(c=>[c.name,c.box]))},
  };
}
console.log('{\n'+Object.entries(receipt).map(([key,value])=>`  ${JSON.stringify(key)}: ${JSON.stringify(value)}`).join(',\n')+'\n}');
