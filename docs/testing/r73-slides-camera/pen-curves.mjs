import assert from 'node:assert/strict';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {evaluate,openScreencast} from '../r27-presentation/capture.mjs';
import {media} from '../r32-presentation-camera/capture.mjs';

const center=([x,y,w,h])=>[x+w/2,y+h/2];

export async function exercise({b,out,record,select,press,point,wheel}) {
  const cast=await openScreencast(out,'https://app.pen.dev');
  const sample=(id,selected,wait=540)=>record(id,selected,{shot:true,wait});
  async function pan() {await wheel(56,-25);await wheel(31,-12);}
  async function zoom() {await wheel(0,-140,2);}
  async function prepare(tag) {
    await select('C');
    await record(tag+'-fit',['C']);
    await pan();await zoom();
    await sample(tag+'-before',['C']);
  }
  const results=[];
  async function run(tag,action,selected) {
    await prepare(tag);
    const f=await cast.watch(b,join(out,tag),action,690);
    results.push({tag,frames:f.frames});
    await sample(tag+'-after',selected);
  }
  try {
    await run('same-1',()=>select('C'),['C']);
    await run('same-2',()=>select('C'),['C']);
    await run('switch-a',()=>select('A'),['A']);
    await run('switch-b',()=>select('B'),['B']);
    await run('early-a',async()=>{await select('A');await press('Escape');},[]);
    await run('same-escape',async()=>{await select('C');await sleep(100);await press('Escape');},[]);
    await run('pan-interrupt',async()=>{await select('C');await sleep(100);await pan();},['C']);
    await run('zoom-interrupt',async()=>{await select('C');await sleep(100);await zoom();},['C']);
    const shown=await sample('before-collapse',['C']);
    const toggle=shown.inspectorTrigger??shown.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
    assert(toggle);
    await point(center(toggle.rect));
    assert(!(await sample('collapsed',['C'])).panel.inspector);
    await run('collapsed-same',()=>select('C'),['C']);
    await run('collapsed-escape',async()=>{await select('C');await sleep(100);await press('Escape');},[]);
    await media(b,true);
    assert(await evaluate(b,"matchMedia('(prefers-reduced-motion: reduce)').matches"));
    await run('reduced-same',()=>select('C'),['C']);
    await run('reduced-escape',async()=>{await select('C');await sleep(100);await press('Escape');},[]);
  } finally {
    cast.close();
  }
  return {results,reducedMedia:true};
}
