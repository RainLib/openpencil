#!/usr/bin/env node
// Anonymous scratch Chrome only. All authoring happens after going offline.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {assetRefs,button,cachePenFont,canvasInk,installAudit,mid,screenPng,setPenField,stable,tap,ui,until,withChrome}
  from '../r107-move-selection/browser-lib.mjs';
import {add,blurWithHeldMouse,center,fields,finalDelta,firstDelta,geometry,installPointerAudit,
  mouseFurther,mouseHeld,movedInk,nearGeometry,originalGeometry,outside,penCount,points,resized,snapshot,touch,translated,views}
  from './observe.mjs';

const [out,lane]=process.argv.slice(2), view=views[lane];
assert(out&&view,'Usage: node pen-reference.mjs OUT wide|narrow');
const dir=resolve(out,'pen',lane);
await mkdir(dir,{recursive:true});

await withChrome(async b=>{
  await b.size(...view);
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await b.cdp('Page.bringToFront');
  await until(()=>b.js(String.raw`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) && /untitled\.pen/i.test(document.body.innerText) && !!document.querySelector('[aria-label="Move"]')`).catch(()=>false),'anonymous blank Pen',45000);
  const font=await cachePenFont(b);
  assert.equal(await b.js('navigator.onLine'),false);
  await installAudit(b);
  await installPointerAudit(b);
  const mod=await b.js('navigator.platform.includes("Mac")')?4:2;
  const count=async()=>penCount(await ui(b));
  const [w,h]=view;
  const ink=async()=>canvasInk(screenPng(await b.shot()),view).rectangles;
  const draw=async(p,q,x,y)=>{
    await b.key('r','KeyR'); await b.drag(p,q,{steps:6});
    await setPenField(b,'X',String(x),mod); await setPenField(b,'Y',String(y),mod);
    const entries=fields(await ui(b));
    assert.deepEqual(Object.values(entries).map(f=>Number(f.value)),[x,y,q[0]-p[0],q[1]-p[1]]);
    assert(Object.values(entries).every(f=>!f.disabled),'rectangle geometry fields are editable');
    await b.key('v','KeyV'); await b.click(outside); await stable(b);
    return entries;
  };
  if((await ui(b)).rows.length)await tap(b,'Sidebar');
  const a=[Math.round(w/2)-170,Math.round(h/2)-132];
  const aFields=await draw(a,add(a,[100,60]),-196,-132);
  const bd=add((await ink())[0].slice(0,2),[131,80]);
  const bFields=await draw(bd,add(bd,[58,40]),-65,-52);
  assert.equal(await b.js(`document.querySelector('[aria-label="Zoom level"]').textContent.trim()`),'100%');
  const originalInk=await ink(), at=points(originalInk);
  const take=(tag,settle)=>snapshot(b,dir,tag,view,'pen',null,settle);
  const pair=async rects=>{
    await b.click(outside); await b.click(center(rects[0]));
    await b.click(center(rects[1]),{modifiers:8});
    await until(async()=>await count()===2,'two selected');
  };
  async function readAfterCapture(rects) {
    // No click/clipboard reads between pointerdown and release, or between
    // release and Undo in the primary lane. Reselection here is explicit.
    const individual=[];
    for(const box of rects) {
      await b.click(center(box));
      await stable(b,140);
      const values=await until(async()=>{
        const u=await ui(b), f=fields(u);
        return Object.keys(f).length===4&&penCount(u)===1?f:null;
      },'single editable geometry');
      individual.push(values);
    }
    await pair(rects);
    const index=await b.js('r107.copies.length');
    await b.click(center(rects[0]),{button:'right'});
    await b.move(mid((await button(b,'Copy as','menuitem')).box));
    await tap(b,'Copy as JSON','menuitem');
    const receipt=await until(()=>b.js(`r107.copies[${index}]`),'trusted Copy as JSON');
    assert(receipt.activation);
    await until(async()=>!(await ui(b)).buttons.some(e=>e.role==='menuitem'),'copy menu closed');
    const nodes=JSON.parse(receipt.items[0].data).sort((a,b)=>a.x-b.x);
    assert.equal(nodes.length,2);
    for(const [i,row] of geometry(nodes).entries())for(const [j,f] of Object.values(individual[i]).entries()) {
      assert(!f.disabled);
      assert(Math.abs(Number(f.value)-row[j])<=.011,'each editable Inspector field matches the serialized author data');
    }
    return {individual,nodes};
  }
  const report={lane,view,font,browser:await b.cdp('Browser.getVersion'),beforeFields:[aFields,bFields],
    at,originalInk,scenarios:{}};
  report.original=await readAfterCapture(originalInk);
  assert.deepEqual(geometry(report.original.nodes),originalGeometry);

  // An Escape sample is repeated to inspect its released author fields without
  // contaminating the primary sample's selection or immediate one-Undo result.
  async function mouseScenario(intent,mode,inspectReleased=false,delta=firstDelta) {
    const tag=`${intent}-${mode}${inspectReleased?'-author':''}`;
    await pair(originalInk);
    const phases={before:await take(tag+'-before')};
    const from=at[intent], initial=await mouseHeld(b,from,delta);
    phases.held=await take(tag+'-held');
    assert.equal(movedInk(phases.held.rectangles,originalInk),mode!=='press-escape','witness the actual drag threshold');
    let end=initial;
    if(mode.endsWith('escape')) {
      await b.key('Escape','Escape');
      phases.afterEscape=await take(tag+'-after-escape');
      end=await mouseFurther(b,from,finalDelta,delta);
      phases.afterFurther=await take(tag+'-further-still-held');
    } else if(mode==='blur') {
      phases.blurred=await blurWithHeldMouse(b,async()=>({n:await b.js('r114.length'),
        selection:await count(),fields:fields(await ui(b)),focus:await b.js('document.hasFocus()')}));
      phases.refocused=await take(tag+'-refocused-still-held');
    } else end=await mouseFurther(b,from,finalDelta,firstDelta);
    await b.up(end);
    phases.released=await take(tag+'-released');
    const changed=movedInk(phases.released.rectangles,originalInk);
    let releasedAuthor=null, afterUndoAuthor=null;
    if(inspectReleased)releasedAuthor=await readAfterCapture(phases.released.rectangles);
    if(changed) {
      await b.key('z','KeyZ',mod);
      phases.undo=await take(tag+'-undo');
      assert(!movedInk(phases.undo.rectangles,originalInk),'one Undo restored painted geometry');
      afterUndoAuthor=await readAfterCapture(phases.undo.rectangles);
      assert.deepEqual(afterUndoAuthor.nodes,report.original.nodes,'one Undo restored the full authored nodes');
    } else if(!releasedAuthor)releasedAuthor=await readAfterCapture(phases.released.rectangles);
    report.scenarios[tag]={intent,mode,from,initial,end,phases,changed,releasedAuthor,afterUndoAuthor};
    console.log(lane,tag,JSON.stringify(Object.fromEntries(Object.entries(phases)
      .map(([k,p])=>[k,[p.selection,p.rectangles,Object.values(p.fields).map(f=>f.value)]]))));
  }
  for(const intent of ['blank','corner']) {
    await mouseScenario(intent,'escape');
    await mouseScenario(intent,'escape',true);
    await mouseScenario(intent,'release',true);
    await mouseScenario(intent,'blur',true);
    await mouseScenario(intent,'press-escape',true,[0,0]);
  }
  for(const intent of ['blank','corner']) {
    const tag=intent+'-touch-cancel',from=at[intent];
    await pair(originalInk);
    const phases={before:await take(tag+'-before')};
    await touch(b,'touchStart',from);
    await touch(b,'touchMove',add(from,firstDelta));
    phases.held=await take(tag+'-held');
    await touch(b,'touchCancel');
    phases.cancelled=await take(tag+'-cancelled');
    const author=await readAfterCapture(phases.cancelled.rectangles);
    report.scenarios[tag]={intent,mode:'touch',from,phases,author};
    if(JSON.stringify(author.nodes)!==JSON.stringify(report.original.nodes)) {
      await b.key('z','KeyZ',mod);
      const undone=await take(tag+'-undo');
      assert.deepEqual((await readAfterCapture(undone.rectangles)).nodes,report.original.nodes);
    }
  }
  await pair(originalInk);
  const before=await take('tap-before');
  await b.click(at.blank);
  report.scenarios.tap={phases:{before,released:await take('tap-released')}};
  report.events=await b.js('r114');
  assert(report.events.every(e=>e.trusted&&!e.online),'offline and trusted including focus and cancellation controls');
  for(const intent of ['blank','corner']){
    const want=intent==='blank'?translated(finalDelta):resized(finalDelta);
    const escape=report.scenarios[`${intent}-escape`];
    assert.equal(escape.phases.held.selection,2);
    for (const phase of ['afterEscape','afterFurther','released','undo'])assert.equal(escape.phases[phase].selection,0);
    assert(movedInk(escape.phases.afterEscape.rectangles,originalInk));
    assert.equal(movedInk(escape.phases.afterFurther.rectangles,escape.phases.afterEscape.rectangles),intent==='blank');
    if(intent==='corner') {
      assert(escape.phases.held.canvas.custom);
      assert.deepEqual(escape.phases.afterFurther.canvas,escape.phases.held.canvas);
      assert.equal(escape.phases.released.canvas,'default');
    }
    nearGeometry(geometry(report.scenarios[`${intent}-escape-author`].releasedAuthor.nodes),
      intent==='blank'?translated(finalDelta):resized(firstDelta));
    nearGeometry(geometry(report.scenarios[`${intent}-press-escape-author`].releasedAuthor.nodes),originalGeometry);
    nearGeometry(geometry(report.scenarios[`${intent}-release-author`].releasedAuthor.nodes),want);
    // Discriminating evidence, not a fallback to interpreting only final paint.
    const keyEvents=report.events.slice(escape.phases.held.n,escape.phases.afterEscape.n);
    assert(keyEvents.some(e=>e.t==='keydown'&&e.key==='Escape'));
    assert(keyEvents.every(e=>e.t!=='pointerup'&&e.t!=='pointercancel'));
    const afterFurtherEvents=report.events.slice(escape.phases.afterEscape.n,escape.phases.afterFurther.n);
    assert(afterFurtherEvents.some(e=>e.t==='pointermove'&&e.buttons===1));
    assert(afterFurtherEvents.every(e=>e.t!=='pointerup'&&e.t!=='pointercancel'));
    const touchPhases=report.scenarios[`${intent}-touch-cancel`].phases;
    assert(report.events.slice(touchPhases.held.n,touchPhases.cancelled.n).some(e=>e.t==='pointercancel'&&e.type==='touch'));
  }
  report.assets=assetRefs(b.events).filter(e=>e.url.includes('/page-')||e.url.endsWith('.wasm'));
  for(const asset of report.assets) {
    const body=await b.cdp('Network.getResponseBody',{requestId:asset.requestId});
    asset.sha256=createHash('sha256').update(Buffer.from(body.body,body.base64Encoded?'base64':'utf8')).digest('hex');
  }
  await writeFile(join(dir,'observations.json'),JSON.stringify(report,null,2)+'\n');
});
