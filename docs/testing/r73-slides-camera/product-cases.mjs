import assert from 'node:assert/strict';
import {setTimeout as sleep} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const edges=(p,id)=>p.plates[id]?.bounds??null;
const edgeDiff=(x,y)=>x&&y?Math.max(...x.map((v,i)=>Math.abs(v-y[i]))):Infinity;
const only=(r,s)=>r.selected.join(',')===s;

export async function exercise({b,view,lane,shape,record,select,hit,find,focus,wheel,mirror,apiState,downloadSelected}) {
  await until(()=>b.js('r73.ready()'),'real board bridge observer');
  const [w,h]=view;
  const escape=()=>b.key('Escape');
  const pan=async()=>{await wheel(56,-25);await wheel(31,-12);};
  const zoom=()=>wheel(0,-140,2);
  const take=(name,sel,shot=false)=>record(name,sel,{shot,wait:380});
  const controls={};
  const initialVersion=(await apiState()).version;
  let checked=0;

  async function trace(name,action,wait=410) {
    await b.js('r73.start('+JSON.stringify(name)+')');
    await action();
    await sleep(wait);
    const output=await b.js('r73.stop()');
    const frames=output.raw.submits;
    assert.equal(frames.length,output.frames.length,'submitted production bridge frame count');
    assert(frames.every(f=>f.raf),'no synchronous draw owner '+name);
    assert.equal(new Set(frames.map(f=>f.raf.time)).size,frames.length,'single submit per rAF '+name);
    assert(output.raw.events.every(e=>e.trusted),'trusted browser input only');
    checked+=frames.length;
    return output;
  }
  async function prepare(tag) {
    await select('C');await take(tag+'-fit',['C']);
    await pan();await zoom();
    return take(tag+'-before',['C'],true);
  }
  async function caseRun(tag,action,selected) {
    const before=await prepare(tag);
    controls[tag]=await trace(tag,action);
    const after=await take(tag+'-after',selected,true);
    return {before,after};
  }
  const early=target=>async()=>{await select(target);await escape();};
  const late=async()=>{await select('C');await sleep(100);await escape();};

  await escape();await take('initial',[]);
  for(const id of ['A','C','B']) {
    await select(id);
    const before=await take(id+'-stable',[id],true);
    await escape();
    const after=await take(id+'-stable-esc',[],true);
    assert.equal(after.zoom,before.zoom);
    assert(edgeDiff(edges(before,id),edges(after,id))<=1);
    assert.deepEqual(after.actorSelection,[]);
  }
  await caseRun('same-1',()=>select('C'),['C']);
  await caseRun('same-2',()=>select('C'),['C']);
  await caseRun('switch-a',()=>select('A'),['A']);
  await caseRun('switch-b',()=>select('B'),['B']);
  await caseRun('early-a',early('A'),[]);
  await caseRun('early-b',early('B'),[]);
  await caseRun('same-escape',late,[]);
  await select('C');await take('identical-before',['C']);
  controls['identical-escape']=await trace('identical-escape',early('C'));
  await take('identical-escape-after',[],true);
  for(const target of ['A','B']) {
    await caseRun('switch-escape-'+target,async()=>{
      await select(target);await sleep(115);await escape();
    },[]);
  }
  for(const [tag,gesture] of [['pan-interrupt',pan],['zoom-interrupt',zoom]]) {
    await caseRun(tag,async()=>{await select('C');await sleep(100);await gesture();},['C']);
    controls[tag+'-idle']=await trace(tag+'-idle',()=>{},300);
    assert.equal(controls[tag+'-idle'].raw.submits.length,0);
  }
  await select('C');assert((await take('collapse-at',['C'])).panel.inspector);
  await b.click([w-34,72]);
  assert.equal((await take('collapsed',['C'])).panel.inspector,null);
  await caseRun('collapsed-same',()=>select('C'),['C']);
  await caseRun('collapsed-escape',late,[]);
  await select('C');await take('collapsed-before-reopen',['C']);await b.click([w-34,72]);
  await take('reopened',['C']);
  await select('C');const base=await take('before-pdf',['C']);
  await hit('Export PDF','button');await escape();
  assert(only(await take('closed-pdf',['C']),'R48 C'));
  assert.equal(await find('Export all slides'),undefined);
  if(shape==='original')controls.pdf=await downloadSelected();

  const ix=base.panel.inspector;
  await b.click([ix[0]+74,ix[1]+20]);
  await until(async()=>(await focus()).id==='op-ime-input','name entry');
  await escape();await take('closed-name',['C']);
  assert.notEqual((await focus()).id,'op-ime-input');

  await pan();const beforePlay=await take('before-play',['C']);
  await hit('Present','button');
  await until(()=>find('Exit presentation'),'real Deck');
  const placed=await record('play',undefined,{stage:true,shot:true,wait:725});
  assert.deepEqual(Object.keys(placed.plates),['C']);
  await escape();const returned=await record('play-return',['C'],{shot:true,wait:850});
  assert(edgeDiff(edges(beforePlay,'C'),edges(returned,'C'))<=1);
  controls.closedIdle=await trace('closedIdle',()=>{},320);
  assert.equal(controls.closedIdle.raw.submits.length,0);

  const reduce=()=>b.cdp('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:'reduce'},
  ]});
  await caseRun('live-reduce',async()=>{await select('C');await sleep(92);await reduce();},['C']);
  assert(await b.js("matchMedia('(prefers-reduced-motion: reduce)').matches"));
  await caseRun('reduced-same',()=>select('C'),['C']);
  await caseRun('reduced-escape',late,[]);
  controls.reducedIdle=await trace('reducedIdle',()=>{},300);
  assert.equal(controls.reducedIdle.raw.submits.length,0);
  assert.deepEqual(await mirror(),[]);
  const version=(await apiState()).version;
  assert.equal(initialVersion,version,'editor camera never publishes document content');
  return {controls,checked,version,lane,w,h};
}
