#!/usr/bin/env node
import assert from 'node:assert/strict';
import { mkdir, realpath, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { withChrome, until } from '../../../tools/replay-layer-tree-browser.mjs';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { hashFile, sha, validateReference } from '../r137-linear-box/model.mjs';
import { baseline, board, cases, checkDocument, checkFill, checkSaved, fixture, paint, path, plan, primary, r137Control } from './model.mjs';
import { session, whiteGrips } from './session.mjs';

const [outArg,bundleArg,daemonArg,width='both',mode='candidate']=process.argv.slice(2);
const controls={'r137-control':r137Control,
  'r136-control':'a5185a62fd0edd23b231860baba6893286b1f65daaea48cf4d26ad46ed214e4c'};
const control=Object.hasOwn(controls,mode);
assert(outArg&&bundleArg&&daemonArg&&['both','wide','narrow'].includes(width)&&(mode==='candidate'||control),
  'Usage: node replay.mjs NEW_OUT PACKAGE WEB_SERVER [both|wide|narrow] [candidate|r137-control|r136-control]');
const [out,bundle,daemon]=[resolve(outArg),await realpath(bundleArg),await realpath(daemonArg)];
const artifacts={wasm:await hashFile(join(bundle,'op_host_web_bg.wasm')),daemon:await hashFile(daemon)};
if(control)assert.equal(artifacts.wasm,controls[mode],'require the named predecessor package hash');
else assert(!Object.values(controls).includes(artifacts.wasm),'predecessor control is not a candidate');
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
validateReference();
await mkdir(out);
const writeJson=(file,value)=>writeFile(file,JSON.stringify(value,null,2)+'\n');
const source=join(out,'witness.op'), beforeCold=join(out,'before-cold-open.op');
const authored=fixture();
await writeJson(source,authored);
await writeJson(beforeCold,{version:'1.0.0',pages:[{id:'r138-before-page',name:'Before cold Open',children:[
  {type:'rectangle',id:'r138-before',name:'Before cold Open',x:42,y:52,width:100,height:60,fill:[{type:'solid',color:'#896248'}]},
]}]});
const sourceHash=await hashFile(source);

// Compare the actual mouse PointerEvent values with the registered canvas.
// Compatibility MouseEvent integer getters are not a geometric oracle.
const nearPoint=(point,expected)=>point.every((v,i)=>Math.abs(v-expected[i])<.003);
const onCanvas=e=>e.tag==='CANVAS';
async function traceDrag(s,before,spec,escaped) {
  const route=await s.trace(before);
  const down=route.filter(p=>p.type==='pointerdown'), up=route.filter(p=>p.type==='pointerup');
  const moved=route.filter(p=>p.type==='pointermove');
  assert.equal(down.length,1);
  assert.equal(up.length,1);
  assert([down[0],...moved,up[0]].every(onCanvas),'trusted gesture belongs to actual canvas');
  assert(down[0].buttons===1&&up[0].buttons===0&&moved.every(p=>p.buttons===1));
  assert(nearPoint(s.local(down[0].at),spec.from),'press is at the visible white grip or midpoint');
  if(spec.shift) {
    assert([down[0],...moved,up[0]].every(e=>e.modifiers&8),'Shift is held on each trusted pointer event');
    assert.deepEqual(route.filter(e=>e.key==='Shift').map(e=>e.type),['keydown','keyup']);
  }
  const ended=escaped?spec.afterEscape:spec.to;
  assert(nearPoint(s.local(up[0].at),ended)&&nearPoint(s.local(moved.at(-1).at),ended),'fractional final CSS position observed');
  if(escaped) {
    const i=route.findIndex(e=>e.type==='keydown'&&e.key==='Escape');
    const first=route.slice(0,i).filter(e=>e.type==='pointermove');
    assert(first.length>=1&&nearPoint(s.local(first.at(-1).at),spec.to),'last applied pose was reached before Escape');
    assert.equal(route.slice(i+1).filter(e=>e.type==='pointermove').length,6,'exactly six held moves after Escape');
  }
  return route;
}

async function raster(s,record,tag,pose,{overlay=false,closedAtBaseline}={}) {
  const image=await s.capture(tag), origin=s.stableOrigin(image), dpr=record.view[2];
  const result=paint(image,origin,dpr,pose,overlay);
  record.frames[tag].pathOriginDevice=origin;
  record.frames[tag].paint=result;
  assert(result.maxError<=2,`${tag}: canonical normalized paint, max RGB error ${result.maxError}`);
  if(closedAtBaseline) {
    const grips=whiteGrips(closedAtBaseline,image,origin,dpr,pose);
    record.frames[tag].whiteGripPixels=grips;
    assert(grips.every(n=>n>=8),`${tag}: actual moving and opposite white grips at the held pose, pixels ${grips}`);
    assert(result.baselineGap>20,`${tag}: unobscured held paint differs from baseline`);
    assert(result.physicalGap>24,`${tag}: normalized paint is not physical-grip interpolation`);
  }
  return result;
}

function sameSamples(a,b,label) {
  assert.deepEqual(a.samples.map(s=>[s.centerLocal,s.actual]),b.samples.map(s=>[s.centerLocal,s.actual]),label);
}

async function verify(view,lane,dir) {
  const r={mode,artifacts,sourceHash,trials:[]};
  const live=await withDaemonResult(bundle,source,async(base,file,b)=>{
    const s=await session(b,base,view,dir,artifacts,r,true);
    const specs=cases(lane);
    try {
      r.phase='prepare selected 100% Path';
      const closed=await s.prepare();
      const initial=await s.doc();
      assert.deepEqual(path(initial),path(authored));
      checkFill(primary(initial),baseline);
      await raster(s,r,'03-before-popup',baseline);
      await s.open();
      const open=await s.capture('04-popup-open');
      const origin=s.stableOrigin(open);
      r.whiteGripPixels=whiteGrips(closed,open,origin,view[2]);
      if(control) {
        r.phase='pre-endpoint negative control';
        assert(r.whiteGripPixels.every(n=>n<8),'historical browser has no visible white endpoint grips');
        await s.close();
        // Check real Settings and storage in the same disposable profile
        // without pretending the absent endpoint UI handles the gesture.
        r.settingsOff=await s.settings(false,'off');
        r.settingsOn=await s.settings(true,'restored');
        await s.pick();
        const saved=await s.save(file);
        checkSaved(saved.document,initial,baseline);
        assert.deepEqual(path(saved.posted),path(saved.document));
        r.save={status:saved.status,sha256:saved.sha256,fill:primary(saved.document)};
        // Only after saving the unchanged file, exercise and log a real
        // quarter-CSS-pixel route at the absent white control.
        const fractional=specs.edges.find(t=>t.tag==='end-bottom-above-4p75');
        await s.open();
        const since=await s.dirtyCount();
        await b.drag(s.at(fractional.from),s.at(fractional.to),{steps:6});
        await s.settle();
        const after=await s.doc();
        r.controlDrag={route:await traceDrag(s,since,fractional,false),authored:path(after)};
        assert.deepEqual(primary(after),primary(initial),'old endpoint route cannot edit canonical placement');
        r.phase='expected negative';
        return {initial,document:saved.document,pose:baseline,paint:r.frames['03-before-popup'].paint};
      }
      assert(r.whiteGripPixels.every(n=>n>=8),`real white baseline grips in both endpoint regions ${r.whiteGripPixels}`);
      const waitDoc=(expected,what)=>until(async()=>isDeepStrictEqual(await s.doc(),expected)&&true,what,8000);
      async function pose(expected,label) {
        return until(async()=>{
          const doc=await s.doc();
          try {return {doc,...checkDocument(doc,initial,expected)};}
          catch(error) {
            r.lastMismatch={label,error:error.message,path:path(doc)};
            return false;
          }
        },label,8000);
      }
      const moves=async(from,to,modifiers=0)=>{
        for(let i=1;i<=6;i++) {
          await b.move(from.map((v,j)=>v+(to[j]-v)*i/6),{buttons:1,modifiers});
          await b.stable();
        }
      };
      async function gesture(spec,{livePaint=false,escaped=false,reset=true}={}) {
        r.phase=spec.tag;
        await s.open();
        const stage={tag:spec.tag,grip:spec.grip,from:spec.from,asked:spec.to,expected:spec.landed,
          landmark:spec.landmark,side:spec.side};
        r.trials.push(stage);
        const since=await s.dirtyCount();
        const modifiers=spec.shift?8:0;
        const shiftKey=async(type,keys)=>b.cdp('Input.dispatchKeyEvent',{
          type,key:'Shift',code:'ShiftLeft',modifiers:keys,windowsVirtualKeyCode:16,
        });
        if(spec.shift)await shiftKey('rawKeyDown',modifiers);
        await b.move(s.at(spec.from),{modifiers});
        await b.down(s.at(spec.from),{modifiers});
        await moves(s.at(spec.from),s.at(spec.to),modifiers);
        if(livePaint || escaped) {
          assert(await s.isOpen()&&await s.isPath(),'held endpoint owns the existing editor and Path');
          await raster(s,r,spec.tag+'-held',spec.landed,{overlay:true,closedAtBaseline:closed});
          assert.deepEqual(await s.doc(),initial,'held preview has not published an authored edit');
        }
        if(escaped) {
          await s.escape();
          await until(async()=>!(await s.isOpen())&&await s.isPath(),'held Escape closes the popup and keeps the Path');
          const applied=await pose(spec.landed,'Escape finishes on last applied pose before further motion');
          stage.onEscape=applied.fill;
          const p=await raster(s,r,'escape-closed-while-held',spec.landed);
          await moves(s.at(spec.to),s.at(spec.afterEscape));
          sameSamples(p,await raster(s,r,'escape-six-further-held-moves',spec.landed),'held travel after Escape leaves paint identical');
          await waitDoc(applied.doc,'held motion after Escape has no document effect');
        }
        await b.up(s.at(escaped?spec.afterEscape:spec.to),{modifiers});
        if(spec.shift)await shiftKey('keyUp',0);
        stage.route=await traceDrag(s,since,spec,escaped);
        await s.pathSelected();
        const edit=await pose(spec.landed,spec.tag+' authored fill');
        delete r.lastMismatch;
        stage.observed={fill:edit.fill,segment:edit.segment,selected:await s.selected(),popup:await s.isOpen()};
        if(livePaint||escaped) {
          await s.close();
          await s.pathSelected();
          await raster(s,r,spec.tag+'-released',spec.landed);
        }
        if(reset) {
          await s.undo();
          await waitDoc(initial,spec.tag+' one Undo restores the exact original document');
          await s.pathSelected();
          stage.didUndo=true;
        }
        return {edit,stage};
      }

      for(const spec of specs.anchors)await gesture(spec,{livePaint:spec.tag.includes('free')});
      for(const spec of [...specs.edges,...specs.centers])await gesture(spec);
      r.settingsOff=await s.settings(false,'off');
      assert.deepEqual(r.settingsOff.before,['true','true','true']);
      await waitDoc(initial,'Settings toggle is not a document edit');
      for(const spec of specs.objectsOff)await gesture(spec);
      r.settingsOn=await s.settings(true,'restored');
      assert.deepEqual(r.settingsOn.before,['true','true','false']);
      for(const spec of specs.shifted)await gesture(spec);

      const mid=specs.midpoint;
      r.phase=mid.tag;
      await s.open();
      const since=await s.dirtyCount();
      await b.drag(s.at(mid.from),s.at(mid.to),{steps:6});
      await s.settle();
      r.midpoint={route:await traceDrag(s,since,mid,false),selection:await s.selected(),popup:await s.isOpen()};
      assert.deepEqual(r.midpoint.selection,[],'white midpoint deselects the Path as in Pen');
      assert.equal(r.midpoint.popup,false,'white midpoint dismisses the Linear popup');
      assert.deepEqual(await s.doc(),initial,'white midpoint is no geometry, stop, or node edit');
      const midpointShot=await s.capture('midpoint-released');
      s.stableOrigin(midpointShot);
      await s.close();
      await s.pick();
      r.midpoint.checkedPaint=await raster(s,r,'midpoint-after-reselect',baseline);

      const esc=specs.escape;
      const {edit,stage}=await gesture(esc,{escaped:true,reset:false});
      r.phase='one Undo and one Redo of held Escape';
      const keyCount=await s.dirtyCount();
      await s.undo();
      await waitDoc(initial,'exact original document after one Undo');
      await s.pathSelected();
      await raster(s,r,'history-one-undo',baseline);
      await s.redo();
      await waitDoc(edit.doc,'exact edited document after one Redo');
      await s.pathSelected();
      const redoPaint=await raster(s,r,'history-one-redo',esc.landed);
      sameSamples(r.frames['escape-six-further-held-moves'].paint,redoPaint,'Redo replays the one finished endpoint gesture');
      r.history=(await s.trace(keyCount)).filter(e=>e.type==='keydown');
      assert.deepEqual(r.history.map(e=>[e.key,e.modifiers&8]),[['z',0],['Z',8]]);
      stage.didUndo=true;
      stage.didRedo=true;

      r.phase='bound File Save';
      const saved=await s.save(file);
      const disk=checkSaved(saved.document,initial,esc.landed);
      const posted=checkSaved(saved.posted,initial,esc.landed);
      assert.deepEqual(disk.fill,edit.fill,'real disk preserves f64 and stops exactly');
      assert.deepEqual(posted,disk,'actual UI Save payload agrees with disk');
      r.save={status:saved.status,sha256:saved.sha256,...disk};
      r.phase='bound complete';
      return {initial,document:saved.document,pose:esc.landed,paint:redoPaint};
    } catch(error) {
      r.error=error.message;
      throw error;
    } finally {
      await s.done();
    }
  });

  const saved=join(dir,'saved.op'), coldDir=join(dir,'cold');
  const cold={mode,artifacts,view,sourceSha256:await hashFile(saved)};
  await withDaemonResult(bundle,beforeCold,async(base,file,b)=>{
    const s=await session(b,base,view,coldDir,artifacts,cold,false);
    try {
      assert.notEqual(base,r.origin,'cold Open uses a separate daemon and Chrome');
      assert(!(await s.doc()).pages[0].children.some(n=>n.id===board.id),'different starter is initially bound');
      await s.layer('Before cold Open');
      await s.capture('00-cold-starter');
      const starterHash=await hashFile(file);
      cold.phase='fresh File Open picker';
      cold.chooser=await s.fileOpen(saved);
      await s.prepare();
      const paint=await raster(s,cold,'03-picked-cold-paint',live.pose);
      sameSamples(live.paint,paint,'fresh profile renders the same actual pixels from the saved file');
      cold.phase='cold Save As readback';
      const exported=await s.saveAs();
      const proof=checkSaved(exported.document,live.initial,live.pose);
      assert.deepEqual(path(exported.document),path(live.document),'cold document retains exact f64 fill and authored shape');
      assert.equal(await hashFile(file),starterHash,'Open does not overwrite the previously bound starter');
      cold.savedAs={name:exported.name,sha256:exported.sha256,...proof};
      cold.phase='cold complete';
    } catch(error) {
      cold.error=error.message;
      throw error;
    } finally {
      await s.done();
    }
  });
  return {bound:r,cold};
}

async function withDaemonResult(bundle,source,run) {
  let value;
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{value=await run(base,file,b);}),source);
  return value;
}

const lanes={};
for(const [lane,view] of plan) {
  if(width!=='both'&&lane!==width)continue;
  const result=await verify(view,lane,join(out,lane));
  lanes[lane]={view,whiteGripPixels:result.bound.whiteGripPixels,trials:result.bound.trials.length,
    save:result.bound.save,cold:result.cold.savedAs};
  console.log(control?`CONTROL ${lane}: no white endpoint UI, real baseline Save and cold readback`:
    `PASS ${lane}: endpoint paint, snap and Escape, one Undo/Redo, Save 200 and real cold Open`);
}
assert.equal(await hashFile(source),sourceHash,'original synthetic fixture remained unchanged');
await writeJson(join(out,'replay.json'),{mode,artifacts,lanes});
