import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export async function runHandles({b,out,before,snapshot,dimensions,enterScale,read,click,from}) {
  const cmd = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const angle = (await snapshot()).entries.find(e=>e.tag==='INPUT'&&e.value==='0°');
  assert(angle);
  await click(angle.box);
  const a = {key:'a',code:'KeyA',modifiers:cmd,windowsVirtualKeyCode:65};
  await b.cdp('Input.dispatchKeyEvent',{...a,type:'rawKeyDown',commands:['selectAll']});
  await b.cdp('Input.dispatchKeyEvent',{...a,type:'keyUp'});
  await b.cdp('Input.insertText',{text:'30'});
  await b.key('Enter','Enter');
  await b.stable();
  const rotatedBefore = dimensions(await snapshot());
  await enterScale();
  const box = await read('rotated-scale');
  const measure = img=>Object.fromEntries(img.entries.filter(e=>e.tag==='INPUT')
    .map(e=>[e.parent||'factor',e.value]));
  const center=[from[0]+50,from[1]+30];
  const [w,h] = [116.6,101.96];
  const points = [[center[0]+w/2,center[1]+h/2],
    [center[0]+50*Math.cos(Math.PI/6)+30*Math.sin(Math.PI/6),
     center[1]-50*Math.sin(Math.PI/6)+30*Math.cos(Math.PI/6)],
    [center[0]+50*Math.cos(Math.PI/6)-30*Math.sin(Math.PI/6),
     center[1]+50*Math.sin(Math.PI/6)+30*Math.cos(Math.PI/6)]];
  const cursors = [];
  for (const point of points) {
    await b.move(point);
    await b.stable();
    cursors.push(await b.js(`(() => {
      const e=document.elementFromPoint(${point[0]},${point[1]});
      return [getComputedStyle(e).cursor, ...[...document.querySelectorAll('canvas')].map(c=>getComputedStyle(c).cursor)]
        .map(v=>v.startsWith('image-set(') ? 'custom' : v);
    })()`));
  }
  const pre = {before,rotatedBefore,fields:measure(box),from,points,cursors};
  await writeFile(join(out,'handles-pre.json'),JSON.stringify(pre,null,2)+'\n');
  assert.deepEqual(cursors.map(c=>c.at(-1)),['default','custom','default']);
  const start = points[1];
  const dx=(start[0]-center[0]),dy=(start[1]-center[1]);
  let held;
  await b.drag(start,[start[0]+dx,start[1]+dy],{mid:async()=>{ held=measure(await read('rotated-held')); }});
  const after = await read('rotated-dragged');
  await b.key('v','KeyV');
  const committed = await until(async()=>dimensions(await snapshot()),'Move reads rotated drag');
  await b.key('z','KeyZ',cmd);
  await b.stable();
  const undone = dimensions(await snapshot());
  assert.deepEqual(undone,rotatedBefore);
  assert.deepEqual([committed.W,committed.H],[150,90]);
  await b.key('z','KeyZ',cmd);
  await b.stable();
  assert.deepEqual(dimensions(await snapshot()),before);
  const second=[from[0]+131,from[1]+80];
  await b.key('r','KeyR');
  await b.drag(second,[second[0]+58,second[1]+40]);
  await b.click(center,{modifiers:8});
  const groupBefore = measure(await enterScale());
  assert.deepEqual(groupBefore,{W:'189',H:'120',factor:'1x'});
  const br=[from[0]+189,from[1]+120];
  let groupHeld;
  await b.drag(br,[br[0]+94.5,br[1]+60],{mid:async()=>{ groupHeld=measure(await read('group-held')); }});
  const groupAfter = measure(await read('group-dragged'));
  const one = async (point,wanted) => {
    await b.click(point);
    await b.stable();
    return until(async()=>{
      const d=dimensions(await snapshot());
      return d && Math.abs(d.W-wanted)<0.5 && d;
    },'Move reads separated selection after drag');
  };
  await b.key('v','KeyV');
  const groupCommitted=[await one(center,150),await one([from[0]+220,from[1]+135],87)];
  await b.key('z','KeyZ',cmd);
  await b.stable();
  const groupUndone=[await one(center,100),await one([second[0]+29,second[1]+20],58)];
  assert(groupCommitted.every((n,i)=>Math.abs(n.H-[90,60][i])<0.25));
  assert.deepEqual(groupUndone.map(n=>[n.W,n.H]),[[100,60],[58,40]]);
  const facts = {...pre,held,after:measure(after),committed,undone,
    stationaryOpposite:[center[0]-dx,center[1]-dy],
    group:{before:groupBefore,held:groupHeld,after:groupAfter,committed:groupCommitted,undone:groupUndone}};
  await writeFile(join(out,'handles.json'),JSON.stringify(facts,null,2)+'\n');
  console.log(JSON.stringify(facts));
}
