import assert from 'node:assert/strict';
import { resolve, join } from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { round, runGuest, same, segment, shape } from './session.mjs';

const viewports={wide:[1100,760,2],narrow:[760,760,2]};
const grips={start:[0,0],end:[68,0],midpoint:[34,0]};
const outsideX={start:-17,end:86};
const [root,mode='wide',schedule='full']=process.argv.slice(2);
assert(root&&['wide','narrow','both'].includes(mode)&&['quick','full','landmarks'].includes(schedule),
  'Usage: node probe.mjs OUT [wide|narrow|both] [full|landmarks|quick]');
assert(resolve(root).startsWith('/tmp/')||resolve(root).startsWith('/private/tmp/'),
  'Use an explicit scratch output under /tmp');

async function observe(g,viewport) {
  const {b,read,shot,editor,close,select,copy,baseline,undo,cursor,traces,route,settings,at,local,receipt}=g;
  receipt.schedule=schedule;
  const trials=receipt.trials=[];
  const controls=receipt.controls={};
  const snapshots=receipt.brackets={};
  const orig=segment(baseline);
  const mods={Shift:[8,{key:'Shift',code:'ShiftLeft',windowsVirtualKeyCode:16}]};
  let snapMode='default';
  controls.hover={};
  for(const [key,point] of Object.entries({...grips,firstStop:[0,18],lastStop:[68,18]}))
    controls.hover[key]=await cursor(point);
  assert.equal(controls.hover.start,'grab');
  assert.equal(controls.hover.end,'grab');
  assert.notEqual(controls.hover.midpoint,'grab');

  const captureFrame=async (name)=>{await shot(name);return name;};
  async function drag(tag,grip,to,{edge=null,side=null,modifier,afterEscape,via,capture=false}={}) {
    const from=grips[grip], index=grip==='start'?0:1;
    const open=await editor();
    assert.equal(open.zoom,'100%');
    const start=await traces();
    const [bits,held]=mods[modifier]??[0,null];
    if(held)await b.cdp('Input.dispatchKeyEvent',{...held,type:'rawKeyDown',modifiers:bits});
    await b.move(at(from),{modifiers:bits});
    await b.down(at(from),{modifiers:bits});
    async function moves(a,z) {
      for(let i=1;i<=6;i++) {
        await b.move(at(a.map((v,j)=>v+(z[j]-v)*i/6)),{modifiers:bits,buttons:1});
        await b.stable();
      }
    }
    const frames={};
    if(via)await moves(from,via);
    await moves(via??from,to);
    if(capture&&afterEscape)frames.held=await captureFrame(tag+'-held');
    if(afterEscape) {
      await b.key('Escape');
      if(capture)frames.escapedHeld=await captureFrame(tag+'-escaped-held');
      await moves(to,afterEscape);
      if(capture)frames.movedAfterEscape=await captureFrame(tag+'-moved-after-escape');
    }
    await b.up(at(afterEscape??to),{modifiers:bits});
    if(held)await b.cdp('Input.dispatchKeyEvent',{...held,type:'keyUp',modifiers:0});
    await b.stable();
    const trace=await route(start,await traces());
    const last=kind=>trace.findLast(e=>e[0]===kind);
    const down=last('pointerdown'), motion=last('pointermove'), up=last('pointerup');
    assert(down&&motion&&up,'trusted down, held movement and up');
    assert.equal(motion[3],1);
    assert.equal(up[3],0);
    if(held)assert(trace.filter(e=>e[0].startsWith('pointer')).every(e=>e[5]===bits),'modifier observed in actual events');
    const went=local(motion.slice(1,3)), releasedAt=local(up.slice(1,3));
    const ui=await read();
    if(capture)frames.released=await captureFrame(tag+'-released');
    await close();
    const dismissed=await read();
    if(!dismissed.path)await select();
    if(capture)frames.closed=await captureFrame(tag+'-closed');
    const wire=await copy();
    const landed=segment(wire);
    const otherMatches=grip==='midpoint'?null:same(landed[1-index],orig[1-index]);
    const shapeMatches=isDeepStrictEqual(shape(wire),shape(baseline));
    const stopsMatch=isDeepStrictEqual(wire.fill.colors,baseline.fill.colors);
    const changed=!isDeepStrictEqual(wire.fill,baseline.fill)||!shapeMatches;
    const e=landed[index];
    const landing=edge===null||grip==='midpoint'?null:
      !otherMatches?'other-grip-moved':!same([e[0]],[went[0]])?'different-x':
      same([e[1]],[edge])?'edge':same([e[1]],[went[1]])?'free':'other-y';
    const t={tag,grip,mode:snapMode,modifier:modifier??null,from,to,afterEscape:afterEscape??null,
      edge,side,via:via??null,trace,went,releasedAt,landed,landing,otherMatches,shapeMatches,stopsMatch,
      released:{selectedPath:!!ui.path,editor:!!ui.gradient,fields:ui.gradient?.fields??null},
      closed:{selectedPath:!!dismissed.path,editor:!!dismissed.gradient},
      rawFill:wire.fill,frames,undo:null};
    if(!shapeMatches)t.changedShape=shape(wire);
    trials.push(t);
    if(changed) {
      await undo();
      await b.stable();
      if(!(await read()).path)await select();
      const restored=await copy();
      t.undo={shape:isDeepStrictEqual(shape(restored),shape(baseline)),
        fill:isDeepStrictEqual(restored.fill,baseline.fill)};
      assert.deepEqual(t.undo,{shape:true,fill:true},`${tag}: next trial requires the exact baseline after one Undo`);
    }
    const xy=landed.map(p=>p.join(',')).join(' / ');
    console.log(`${viewport} ${tag}: ${went.join(',')} -> ${xy}${landing?` (${landing})`:''}`);
    return t;
  }

  const tagFor=(grip,edge,side,d)=>`${grip}-${edge?'bottom':'top'}-${side}-${String(d).replace('.','p')}`;
  const runDistance=(grip,edge,side,d,opt)=>drag(tagFor(grip,edge,side,d)+
    (opt?.suffix?`-${opt.suffix}`:''),grip,[outsideX[grip],edge+d*(side==='above'?-1:1)],{edge,side,...opt});

  if(schedule==='landmarks') {
    // R138's coarse sweep also landed at Y=11. Isolate both sides of that
    // center without changing X or the authored stops, then turn object snap off.
    for(const grip of ['end','start'])for(const y of [6,6.25,15.75,16])
      await drag(`${grip}-center-y${y}`,grip,[outsideX[grip],y],{edge:11,side:y<11?'above':'below'});
    for(const d of [4.75,5])
      await runDistance('end',22,'above',d,{via:[86,29],suffix:'from-below'});
    controls.settingsOff=await settings(false,'settings-snap-to-objects-off');
    snapMode='snap-to-objects-off';
    for(const [grip,y] of [['end',6.25],['start',15.75]])
      await drag(`${grip}-center-y${y}-objects-off`,grip,[outsideX[grip],y],{edge:11,side:y<11?'above':'below'});
    return;
  }

  const reference=await runDistance('end',22,'above',3,{capture:true,suffix:'r135-near'});
  assert.deepEqual(reference.landed,[[0,0],[86,22]],'reproduce R135 near-edge end');
  const free=await runDistance('end',22,'below',9,{capture:true,suffix:'r135-free'});
  assert.deepEqual(free.landed,[[0,0],[86,31]],'reproduce R135 free end');
  const startFree=await drag('start-r135-free','start',[-17,-15],{capture:true});
  assert.deepEqual(startFree.landed,[[-17,-15],[68,0]],'reproduce R135 free start');

  if(schedule==='quick') {
    for(const [edge,side] of [[0,'above'],[0,'below'],[22,'above'],[22,'below']])
      for(const d of [1,4,5,6])await runDistance('end',edge,side,d);
    return;
  }

  // Use both physical sides of each Y edge, with X out of the Path to isolate Y.
  // A changed result is an observation, not proof of a monotonic/global radius.
  for(const grip of ['end','start'])for(const edge of [0,22])for(const side of ['above','below']) {
    const tag=tagFor(grip,edge,side,'sweep');
    const prior=trials.filter(t=>t.grip===grip&&t.edge===edge&&t.side===side);
    const ds=new Map(prior.map(t=>[Math.abs(t.to[1]-edge),t]));
    async function check(d) {
      if(!ds.has(d))ds.set(d,await runDistance(grip,edge,side,d));
      return ds.get(d);
    }
    for(const d of [1,3,5,8])await check(d);
    let ordered=()=>[...ds].sort((a,b)=>a[0]-b[0]);
    if(ordered().at(-1)[1].landing==='edge')await check(side==='above'&&edge===0||side==='below'&&edge===22?13:10);
    if(!ordered().some(([,t])=>t.landing==='edge'))await check(.5);
    // One split between the two closest unlike samples until at most 0.25 CSS px.
    const gaps=()=>ordered().slice(0,-1).map((a,i)=>[a,ordered()[i+1]])
      .filter(([[,a],[,z]])=>a.landing==='edge'&&z.landing!=='edge');
    for(let i=0;i<5;i++) {
      const pair=gaps().find(([[a],[z]])=>z-a>.25);
      if(!pair)break;
      const [[a],[z]]=pair;
      await check((a+z)/2);
    }
    snapshots[tag]={samples:ordered().map(([d,t])=>[d,round(Math.abs(t.went[1]-edge)),t.landing,t.tag]),
      bracket:gaps().map(([[,a],[,z]])=>[a.tag,z.tag])};
    if((viewport==='wide'&&grip==='end'&&edge===22&&side==='above')||
      (viewport==='narrow'&&grip==='start'&&edge===0&&side==='below')) {
      const pair=gaps()[0];
      if(pair)for(const [d] of pair)await runDistance(grip,edge,side,d,{capture:true,suffix:'boundary-crop'});
    }
  }

  const center=await drag('white-midpoint','midpoint',[47,21],{capture:true});
  controls.midpoint={unchanged:isDeepStrictEqual(center.rawFill,baseline.fill),released:center.released,closed:center.closed};
  assert(controls.midpoint.unchanged&&center.shapeMatches&&center.stopsMatch,'midpoint was not a paint edit');
  await drag('escape-and-move','start',[-17,-15],{capture:true,afterEscape:[-30,-25]});

  try {
    controls.settingsDefault=await settings(undefined,'settings-default');
    controls.settingsOff=await settings(false,'settings-snap-to-objects-off');
    snapMode='snap-to-objects-off';
    for(const [grip,edge,side,d] of [['end',22,'above',3],['end',22,'below',9],['end',22,'below',1],
      ['start',0,'below',1],['start',0,'above',3]])await runDistance(grip,edge,side,d,{suffix:'objects-off'});
    controls.settingsRestored=await settings(true,'settings-snap-to-objects-restored');
    snapMode='default-restored';
  } catch(error) {
    controls.settingsError=String(error);
    console.warn(viewport,controls.settingsError);
    return; // Modifier isolation requires a known default checkbox state.
  }
  for(const [edge,side,d] of [[22,'above',3],[22,'below',9],[0,'below',3]])
    await runDistance('end',edge,side,d,{suffix:'shift',modifier:'Shift'});
}

for(const key of mode==='both'?Object.keys(viewports):[mode])
  await runGuest(join(root,key),viewports[key],g=>observe(g,key));
