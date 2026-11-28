#!/usr/bin/env node
// Visible Pen UI only. All authoring is in a blank anonymous disposable profile.
import assert from 'node:assert/strict';
import {mkdir, mkdtemp, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome, waitFor} from '../r11-render-performance/cdp.mjs';
import {button, click, evaluate, key, move, shot} from '../r27-presentation/capture.mjs';
import {chrome, media, narrow, viewport, wide} from '../r32-presentation-camera/capture.mjs';

const out = resolve(process.argv[2] ?? '');
assert(process.argv[2], 'Usage: node pen-reference.mjs /new-output');
await mkdir(out);
let browser;
for (const [lane,size,dx,panelDx] of [['wide',wide,0,0],['narrow',narrow,-145,-478]]) {
  await run(size, () => exercise(lane,dx,panelDx));
  await run(size, () => exerciseFrame(lane,dx));
}

async function run(size, scenario) {
 const profile = await mkdtemp(join(tmpdir(), 'r82-pen-'));
 try {
  browser = await openChrome(process.env.OPENPENCIL_CHROME_BIN || chrome, profile);
  await browser.call('Page.enable');
  await viewport(browser, size);
  await media(browser, false);
  const nav = await browser.call('Page.navigate', {url:'https://app.pen.dev/'});
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate(browser, `location.origin==='https://app.pen.dev' && document.querySelector('canvas') &&
    /Sign In/.test(document.body.innerText) && /untitled\\.pen/i.test(document.body.innerText) &&
    document.querySelector('[aria-label="Move"]') && !document.querySelector('[role="treeitem"]') ? true : false`),
  'anonymous blank Pen editor', 24000);
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions', {offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await evaluate(browser, 'navigator.onLine'), false);
  await evaluate(browser, `window.r82Input=[];
    for(const type of ['pointerdown','pointerup','keydown']) addEventListener(type, e =>
      r82Input.push({type,key:e.key,x:e.clientX,y:e.clientY,trusted:e.isTrusted}),true)`);
  await scenario();
 } finally {
   if (browser) await Promise.race([browser.close(), sleep(3500)]);
   browser = undefined;
   await rm(profile, {recursive:true,force:true,maxRetries:6,retryDelay:100});
 }
}

async function exercise(lane, dx, panelDx) {
  const draw = (from,to) => drag(browser, [from[0]+dx,from[1]], [to[0]+dx,to[1]]);
  const record = name => dump(lane+'-'+name);
  const strokeAndBounds = (w,h,r,s, x, y) => {
    const data = [null,x,y,'0°',w,h,'100',r,'CCCCCC','100','000000','100',s];
    return data.map(e=>e==null?null:String(e));
  };
  const inputs = saved => saved.controls.filter(n=>n.tag==='input' && n.box[0]>0).map(n=>n.value);
  const compare = (saved, expected) => expected.forEach((value,i)=>{if(value!==null) assert.equal(inputs(saved)[i],value);});
  await key(browser, 'r');
  await draw([460,340], [580,420]);
  await record('rectangle');
  await click(browser, 1264+panelDx,630);
  await sleep(200);
  await field(1208+panelDx,706, '8');
  await field(1200+panelDx,508, '10');
  const original = await record('stroke-added');
  const [,x,y] = inputs(original);
  compare(original,strokeAndBounds(120,80,10,8,x,y));
  await draw([580,420], [640,430]);
  const moved = await record('move-corner');
  const [, , , , movedW, movedH] = inputs(moved);
  assert(Math.abs(Number(movedW)-180)<=1 && Math.abs(Number(movedH)-90)<=1);
  compare(moved,strokeAndBounds(movedW,movedH,10,8,x,y));
  await undo();
  await key(browser, 'k');
  await sleep(240);
  await click(browser,730+dx,270);
  await sleep(180);
  const empty = await record('scale-unselected');
  assert(empty.controls.some(n=>n.label==='Scale'));
  assert.equal(inputs(empty).length,0);
  await click(browser,520+dx,380);
  await sleep(180);
  const before = await record('scale-before');
  assert(before.controls.some(n=>n.label==='Scale'));
  assert.deepEqual(inputs(before).slice(1,4), ['120','80','1x']);
  await draw([580,420], [640,430]);
  const after = await record('scale-corner');
  assert(after.controls.some(n=>n.label==='Scale'));
  assert.deepEqual(inputs(after).slice(1,4), ['180','120','1.5x']);
  await key(browser,'v');
  await sleep(220);
  compare(await record('scale-corner-inspector'),strokeAndBounds(180,120,15,12,x,y));
  await undo();
  compare(await record('scale-undone'),strokeAndBounds(120,80,10,8,x,y));
  await key(browser,'k');
  await sleep(220);
  await draw([580,363], [640,363]);
  assert.deepEqual(inputs(await record('scale-side')).slice(1,4), ['180','120','1.5x']);
  await undo();
  await draw([580,420], [520,410]);
  assert.deepEqual(inputs(await record('scale-smaller')).slice(1,4), ['105','70','0.88x']);
  await undo();
  await draw([580,420], [590,460]);
  assert.deepEqual(inputs(await record('scale-height')).slice(1,4), ['180','120','1.5x']);
  await undo();
  await draw([580,420], [550,460]);
  assert.deepEqual(inputs(await record('scale-mixed')).slice(1,4), ['180','120','1.5x']);
  await undo();
  await draw([515,380], [528,391]);
  await record('scale-body');
}

async function exerciseFrame(lane,dx) {
  const draw = (from,to) => drag(browser,[from[0]+dx,from[1]],[to[0]+dx,to[1]]);
  const record = name => dump(lane+'-'+name);
  const inputs = saved => saved.controls.filter(n=>n.tag==='input'&&n.box[0]>0).map(n=>n.value);
  await key(browser,'f');
  await sleep(200);
  await draw([250,480],[450,630]);
  const blankFrame = inputs(await record('frame-empty'));
  const frameName = blankFrame[0];
  assert.match(frameName,/^Frame \d+$/);
  assert.deepEqual(blankFrame.slice(4,6), ['200','150']);
  // Clicking empty canvas before T leaves no prior inspector field focused.
  await click(browser,640+dx,540);
  await key(browser,'t');
  await sleep(200);
  await click(browser,286+dx,554);
  await browser.call('Input.insertText',{text:'R82 text'});
  await key(browser,'Escape');
  await sleep(200);
  await record('frame-text');
  await click(browser,272+dx,472);
  await sleep(190);
  const pickedFrame = inputs(await record('frame-picked'));
  assert.equal(pickedFrame[0], frameName);
  assert.deepEqual(pickedFrame.slice(4,6), ['200','150']);
  await key(browser,'k');
  await sleep(200);
  await record('frame-selected');
  await draw([450,630],[550,705]);
  assert.deepEqual(inputs(await record('frame-scaled')).slice(0,4), [frameName,'300','225','1.5x']);
  await key(browser,'v');
  await click(browser,325+dx,604);
  await sleep(200);
  const text = inputs(await record('frame-text-after'));
  assert.deepEqual(text.slice(1,6),['54','111','0°','92','33']);
  assert.deepEqual(text.slice(10,12),['24','Auto']);

}

async function field(x,y,value) {
  await click(browser,x,y);
  await key(browser,'a',process.platform==='darwin'?4:2);
  await browser.call('Input.insertText',{text:value});
  await key(browser,'Enter');
  await sleep(190);
}

async function undo() {
  await key(browser,'z',process.platform==='darwin'?4:2);
  await sleep(240);
}

async function dump(name) {
  await shot(browser,join(out,name+'.png'));
  const evidence = await evaluate(browser, `({size:[innerWidth,innerHeight,devicePixelRatio],events:r82Input.splice(0),text:document.body.innerText, controls:[...document.querySelectorAll('input,button[aria-label],[role="treeitem"]')].map(e=>{
    const r=e.getBoundingClientRect();const svg=e.querySelector('svg');
    return {tag:e.localName,label:e.getAttribute('aria-label')||e.title||e.placeholder||e.innerText,value:e.value,
      pressed:e.getAttribute('aria-pressed'),background:getComputedStyle(e).backgroundColor,box:[r.x,r.y,r.width,r.height],
      icon:svg&&e.getAttribute('aria-label')==='Scale'?{viewBox:svg.getAttribute('viewBox'),paths:[...svg.querySelectorAll('path,polyline,line,rect')].map(el=>el.outerHTML)}:undefined};
  }).filter(n=>n.box[2]>0)})`);
  await writeFile(join(out,name+'.json'),JSON.stringify(evidence,null,2));
  assert(evidence.events.every(e=>e.trusted));
  return evidence;
}

async function drag(browser, from, to) {
  await move(browser, ...from);
  await button(browser, ...from, true);
  for (let i=1;i<=8;i++) {
    await move(browser, ...from.map((v,j)=>v+(to[j]-v)*i/8), true);
    await sleep(19);
  }
  await button(browser, ...to, false);
  await sleep(240);
}
