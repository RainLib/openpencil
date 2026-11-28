// Rotate and select real objects in the same offline anonymous reference.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export async function runComplex({b,out,before,snapshot,dimensions,enterScale,read,click,from}) {
  const cmd = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const change = async (field, text) => {
    await click(field.box);
    const a = {key:'a',code:'KeyA',modifiers:cmd,windowsVirtualKeyCode:65};
    await b.cdp('Input.dispatchKeyEvent',{...a,type:'rawKeyDown',commands:['selectAll']});
    await b.cdp('Input.dispatchKeyEvent',{...a,type:'keyUp'});
    await b.cdp('Input.insertText',{text});
    await b.key('Enter','Enter');
    await b.stable();
  };
  const previous = await snapshot();
  const angle = previous.entries.find(e=>e.tag==='INPUT'&&e.value==='0°');
  assert(angle);
  await change(angle,'30');
  const rotatedBefore = await snapshot();
  const rotation = rotatedBefore.entries.find(e=>e.tag==='INPUT'&&e.value==='30°')?.value;
  assert.equal(rotation,'30°');
  const r = await enterScale();
  const inspector = r.entries.filter(e=>e.tag==='INPUT'&&['W','H'].includes(e.parent))
    .map(({parent,value,box})=>({parent,value,box}));
  assert.deepEqual(inspector.map(f=>f.value),['116.6','101.96']);
  await b.cdp('Input.insertText',{text:'2x'});
  await b.key('Enter','Enter');
  await b.stable();
  const rotatedAfter = await until(async()=>dimensions(await snapshot()),'rotated scale applied');
  const rotatedPos = dimensions(rotatedBefore);
  assert.deepEqual([rotatedAfter.W,rotatedAfter.H],[200,120]);
  assert(Math.abs(rotatedAfter.X-rotatedPos.X+58.30)<0.02);
  assert(Math.abs(rotatedAfter.Y-rotatedPos.Y+50.98)<0.02);
  await b.key('z','KeyZ',cmd);
  await until(async()=>dimensions(await snapshot())?.W===100,'undo rotated scale');
  await b.key('z','KeyZ',cmd);
  await b.stable();
  const second = [from[0]+131,from[1]+80];
  await b.key('r','KeyR');
  await b.drag(second,[second[0]+58,second[1]+40]);
  await b.click([from[0]+50,from[1]+30],{modifiers:8});
  await b.stable();
  const selection = await enterScale();
  const multi = selection.entries.filter(e=>e.tag==='INPUT')
    .map(({parent,value,box,active})=>({parent,value,box,active}));
  assert.deepEqual(multi.map(f=>f.value),['189','120','1x']);
  assert(multi[2].active);
  await read('multi');
  await b.cdp('Input.insertText',{text:'2x'});
  await b.key('Enter','Enter');
  await b.stable();
  const [x0,y0] = [from[0]-94.5,from[1]-60];
  const one = async point => {
    await b.click(point);
    await b.stable();
    return until(async()=>dimensions(await snapshot()),'single object after multi Scale');
  };
  const applied = [await one([x0+100,y0+60]),await one([x0+320,y0+200])];
  assert.deepEqual(applied.map(({W,H})=>[W,H]),[[200,120],[116,80]]);
  await b.key('z','KeyZ',cmd);
  await b.stable();
  const restored = [await one([from[0]+50,from[1]+30]),await one([second[0]+29,second[1]+20])];
  assert.deepEqual(restored.map(({W,H})=>[W,H]),[[100,60],[58,40]]);
  const facts = {before,rotated:{before:rotatedPos,after:rotatedAfter,inspector,rotation},
    multi:{inspector:multi,applied,restored}};
  await writeFile(join(out,'complex.json'),JSON.stringify(facts,null,2)+'\n');
  console.log(JSON.stringify(facts));
}
