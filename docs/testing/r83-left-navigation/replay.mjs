#!/usr/bin/env node
// Public Pen DOM/pixels and real Chrome input in fresh anonymous profiles.
// The product uses an isolated local daemon and the checked-in R12 art.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {crc32, deflateSync} from 'node:zlib';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, repo, withDaemon} from '../r60-slides-rail/harness.mjs';

const [mode, dir, bundle] = process.argv.slice(2);
assert(['pen', 'baseline', 'verify'].includes(mode) && dir && (mode === 'pen' || bundle),
  'Usage: node replay.mjs pen|baseline|verify OUTPUT [WEB_BUNDLE]');
const out = resolve(dir);
await mkdir(out, {recursive:true});
const primary = process.platform === 'darwin' ? 4 : 2;
const fixture = join(repo, 'docs/testing/fixtures/editor-layer-tree.op');
const center = ([x,y,w,h]) => [x + w/2, y + h/2];
const labels = ['Chat history','Chat','Agent','Layers','Slides','Components','Libraries'];
const views = [['wide',1298,1029],['narrow',820,900]];
const isPen = mode === 'pen';
const assertParity = isPen || mode === 'verify';
const selectionName = isPen ? 'Rectangle' : 'Mint';
const rootName = isPen ? 'Frame 2' : 'Stack A';
const inactiveTarget = 'Slides';
const css = (image,x,y) => image.pixel(Math.floor(x*2),Math.floor(y*2)).toString('hex');
const hash = value => createHash('sha256').update(value).digest('hex');

function observe() {
  const events = [];
  const parse = el => {
    const r = el.getBoundingClientRect();
    const [x,y,right,bottom] = el.getAttribute('data-op-bounds')?.split(',').map(Number) ?? [];
    return {id:el.getAttribute('data-op-a11y-id'), name:el.getAttribute('aria-label') ||
      (el.localName === 'button' ? el.innerText.trim() : null), role:el.getAttribute('role') || el.localName,
      box:x === undefined ? [r.x,r.y,r.width,r.height] : [x,y,right-x,bottom-y],
      pressed:el.getAttribute('aria-pressed'), selected:el.getAttribute('aria-selected'),
      level:el.getAttribute('aria-level'), expanded:el.getAttribute('aria-expanded'),
      focusVisible:el.matches(':focus-visible'), tab:el.tabIndex};
  };
  for (const type of ['pointermove','pointerdown','pointerup','click','keydown','keyup','focusin']) addEventListener(type,e =>
    events.push({type,key:e.key,x:e.clientX,y:e.clientY,offsetX:e.offsetX,offsetY:e.offsetY,trusted:e.isTrusted,
      target:e.target.getAttribute?.('aria-label'),shift:e.shiftKey||false}),true);
  window.r83 = {
    read() {
      const visible = ({box:[x,y,w,h]}) => w>0 && h>0 && x>=0 && y>=0 && x<innerWidth && y<innerHeight;
      const controls = [...document.querySelectorAll('button,[role=treeitem],[role=tree],[data-op-a11y-id]')]
        .map(parse).filter(visible);
      const headings = [...document.querySelectorAll('h2')].map(e=>({text:e.textContent.trim(),
        box:parse(e).box, band:parse(e.parentElement).box})).filter(h=>h.box[0]>=8 && h.box[0]<100 && h.box[1]<150);
      const inspectorFields = [...document.querySelectorAll('input')].filter(e => {
        const r = e.getBoundingClientRect(); return r.x > innerWidth*0.6 && r.width>12 && r.y>42;
      }).map(e=>e.value);
      return {view:[innerWidth,innerHeight,devicePixelRatio], scale:visualViewport.scale,
        focus:parse(document.activeElement), online:navigator.onLine, controls, headings, inspectorFields};
    },
    takeEvents:() => events.splice(0),
  };
}

function measureChip(image, row, surface) {
  const y = row.box[1] + row.box[3] / 2;
  const color = css(image, 160, y);
  if (color === surface) return null;
  const pixels = [];
  for (let x = 9; x < 385; x += .5) if (css(image,x,y) === color) pixels.push(x);
  return {left:pixels[0], right:pixels.at(-1)+.5, y, color};
}

function pose(image, [w,h], right) {
  // Only opaque fixture ink in the shared, uncovered screen band. Exclude
  // the Sidebar, its card images, the toolbar and the open Inspector.
  const [r,g,b] = isPen ? [204,204,204] : [96,218,158];
  const box = [Infinity,Infinity,-1,-1];
  let count = 0;
  for (let y = 145*2; y < (h-180)*2; y++) {
    for (let x = 432*2; x < Math.min(w,right)*2; x++) {
      const p = image.pixel(x,y);
      if (p[0] !== r || p[1] !== g || p[2] !== b) continue;
      box[0] = Math.min(box[0],x); box[1] = Math.min(box[1],y);
      box[2] = Math.max(box[2],x+1); box[3] = Math.max(box[3],y+1);
      count++;
    }
  }
  return count >= 100 ? {bounds:box.map(v=>v/2),area:count/4} : null;
}

function railCrop(image) {
  // Crop the already captured pixels. A second browser screenshot with
  // a clip can itself move Chrome's hover hit-test area on macOS.
  const top = 49*2, width = 394*2, height = 300*2;
  const raw = Buffer.alloc(height * (width*3+1));
  for (let y=0; y<height; y++) {
    for (let x=0; x<width; x++) image.pixel(x,y+top).copy(raw,y*(width*3+1)+1+x*3);
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width,0); header.writeUInt32BE(height,4);
  header[8] = 8; header[9] = 2;
  const chunk = (type, bytes) => {
    const result = Buffer.alloc(bytes.length+12);
    result.writeUInt32BE(bytes.length,0); result.write(type,4);
    bytes.copy(result,8);
    result.writeUInt32BE(crc32(result.subarray(4,-4)),result.length-4);
    return result;
  };
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'), chunk('IHDR',header),
    chunk('IDAT',deflateSync(raw)), chunk('IEND',Buffer.alloc(0))]);
}

async function run(b, base) {
  const read = () => b.js('r83.read()');
  const match = async (name, role = 'button') => (await read()).controls.find(c=>c.name===name && c.role===role);
  const byId = (ui, id) => ui.controls.find(c=>c.id===id);
  const art = () => match(selectionName, 'treeitem');
  const click = async (name, role) => b.click(center((await until(()=>match(name,role),name)).box));
  const resting = async () => { await b.move([625,36]); await delay(225); };
  const snapshots = {};
  const sha256 = isPen ? null : hash(await readFile(join(bundle,'op_host_web_bg.wasm')));
  const record = async (view, name, crop) => {
    const ui = await read();
    const raw = Buffer.from(await b.shot(),'base64');
    const image = screenPng(raw);
    assert.deepEqual([image.width,image.height], ui.view.slice(0,2).map(x=>x*2));
    assert.equal(ui.scale,1);
    const buttons = ui.controls.filter(c=>c.role==='button');
    const tabs = Object.fromEntries(buttons.filter(c=>labels.includes(c.name) && c.box[1]<100 && c.box[0]<390)
      .map(c=>[c.name,c]));
    const present = buttons.find(c=>c.name==='Present');
    const play = isPen ? buttons.find(c=>/^(Play|Start presentation|Preview)$/i.test(c.name)) : byId(ui,'1021');
    const inspector = byId(ui,'2000') ?? null;
    const p = {tabs, side:buttons.find(c=>c.name==='Sidebar'), headings:ui.headings, present, play,
      rows:ui.controls.filter(c=>c.role==='treeitem'), inspector, inspectorName:ui.inspectorFields.find(f=>f===selectionName),
      focus:ui.focus, view:ui.view, online:ui.online, events:await b.js('r83.takeEvents()'),
      sample:{surface:css(image,90,131), divider:css(image,200,142.5), focusOutside:css(image,300,62),
        layers:tabs.Layers && css(image,tabs.Layers.box[0]+5,87),
        slides:tabs.Slides && css(image,tabs.Slides.box[0]+5,87)}};
    assert(p.events.every(e=>e.trusted), `${name} has engine-delivered browser input only`);
    snapshots[view][name] = p;
    if (crop) await writeFile(join(out,`${view}-${name}.png`),railCrop(image));
    const receipt = {mode,sha256,browser:(await b.cdp('Browser.getVersion')).product,views:snapshots};
    await writeFile(join(out,'receipts.json'),JSON.stringify(receipt,null,2)+'\n');
    return [p,image];
  };

  await b.size(1298,1029,2);
  await b.cdp('Page.navigate',{url:isPen ? 'https://app.pen.dev/' : base+'/?theme=dark&locale=en-US'});
  await until(async()=> {
    try {
      return await b.js(isPen ? `location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) &&
        /untitled\.pen/i.test(document.body.innerText) && !!document.querySelector('canvas') &&
        !document.querySelector('[role=treeitem]') && !!document.querySelector('button[aria-label="Sidebar"]')` :
        `!!document.querySelector('[data-op-a11y-id][aria-label="Sidebar"]')`);
    } catch { return false; }
  },'editor startup',26000);
  if (isPen) {
    await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    assert.equal(await b.js('navigator.onLine'),false);
  }
  await b.js(`(${observe})()`);
  if (!await match('Layers')) {
    await click('Sidebar');
    await until(async()=>(await match('Sidebar'))?.box[0]===398,'open Sidebar settles');
  }
  await click('Layers');
  await until(async()=>(await match('Layers'))?.pressed==='true','Layers is really active');
  if (isPen) {
    await resting();
    snapshots.wide = {};
    const [blank] = await record('wide','empty',true);
    assert.deepEqual(blank.rows,[]);
    assert.equal(blank.tabs.Layers.pressed,'true');
    // Scratch art authored exclusively through visible tool buttons and real
    // pointer drags. No Pen file import, clipboard, or application internals.
    for (const [tool, from, to] of [
      ['Frame',[490,180],[765,350]], ['Frame',[785,450],[1035,630]],
      ['Rectangle',[505,203],[655,270]],
    ]) {
      await click(tool); await b.drag(from,to); await delay(225);
    }
  }
  await until(art,'populated synthetic art',15000);

  for (const [view,w,h] of views) {
    snapshots[view] ??= {};
    await b.size(w,h,2);
    await until(async()=>JSON.stringify((await read()).view) === JSON.stringify([w,h,2]),'settled DPR-2 viewport');
    if (!await match('Layers')) await click('Sidebar');
    await click('Layers');
    await click(selectionName,'treeitem');
    await until(async()=>(await art())?.selected==='true','real selected layer');
    // R12 already uses Fit after the narrow Inspector appears. The witness
    // is then sampled in screen space and must not move on chrome toggles.
    if (!isPen) await b.key('1','Digit1',8);
    await resting();
    const mirror = async () => isPen ? null : get(base,'/api/mcp/selection');
    const selection = isPen ? null : await until(async()=>{
      const selection = await mirror();
      return selection.selectedIds.length===1 && selection.selectedIds[0]==='leaf-b' && selection;
    },'selected child reaches the real local document mirror');
    const [layers, layerImage] = await record(view,'layers',true);
    assert.equal(layers.tabs.Layers.pressed,'true');
    assert.equal(layers.tabs.Slides.pressed,'false');
    assert.deepEqual(layers.side.box,[398,(h-404)/2+4,28,28]);
    assert(isPen ? layers.inspectorName === selectionName : layers.inspector, 'selected layer owns Inspector');
    const witness = pose(layerImage,[w,h],layers.inspector?.box[0] ?? w-235);
    if (!isPen) assert(witness, 'product workbench has visible Mint ink after Fit');
    const selectedRow = layers.rows.find(c=>c.name===selectionName);
    layers.selectedChip = measureChip(layerImage,selectedRow,layers.sample.surface);

    const root = await match(rootName,'treeitem');
    await b.move([83,center(root.box)[1]]);
    await delay(160);
    await b.move([100,center(root.box)[1]]);
    await delay(225);
    const [rowHover, rowImage] = await record(view,'row-hover',true);
    rowHover.hoverChip = measureChip(rowImage,root,layers.sample.surface);
    assert.deepEqual(rowHover.rows.filter(c=>c.selected==='true').map(c=>c.name),[selectionName]);

    await b.move(center(layers.tabs.Slides.box));
    await delay(240);
    const [hover] = await record(view,'tab-hover',true);
    assert(hover.sample.slides !== layers.sample.slides, 'inactive tab has its own hover wash');
    assert.equal(hover.tabs.Slides.pressed,'false');
    assert.equal(hover.tabs.Layers.pressed,'true');
    await resting();
    if (mode === 'verify') {
      // The CanvasKit listener receives integer offsetX/Y, so choose an
      // integral pixel inside the half-open 1px gap.
      for (const [point,tag] of [[[284,78],'gap'],[[329,78],'empty-destination']]) {
        await b.click(point);
        await resting();
        const [after] = await record(view,tag,false);
        assert.equal(after.tabs.Layers.pressed,'true',tag+' must not activate a tab');
        assert.deepEqual(after.rows.filter(row=>row.selected==='true').map(row=>row.name),[selectionName],
          tag+' must not clear or change canvas selection');
        assert.deepEqual((await mirror()).selectedIds,selection.selectedIds);
      }
    }

    // Pen starts Tab on the clicked button. OP's semantic mirror accepts a
    // real keyboard sequence, which can start at the browser document.
    await click('Layers');
    const firstTab = async () => { await b.key('Tab'); await delay(60); return (await read()).focus.name; };
    let focus = await firstTab();
    for (let i=0; focus !== inactiveTarget && i<36; i++) focus = await firstTab();
    assert.equal(focus,inactiveTarget,'actual keyboard focus reaches inactive Slides');
    const [focused] = await record(view,'tab-focus',true);
    assert(focused.focus.focusVisible);
    assert.equal(focused.tabs.Slides.pressed,'false');
    assert.deepEqual(focused.rows.filter(c=>c.selected==='true').map(c=>c.name),[selectionName]);
    if (isPen) {
      // Supply Chrome's native Enter character as well as the raw key. A
      // browser button need not implement the product's raw-key handler.
      await b.cdp('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',text:'\r',windowsVirtualKeyCode:13});
      await b.cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
      await delay(230);
      focused.keyboardActivated = !!await match('Present');
      if (!focused.keyboardActivated) await click('Slides');
    } else {
      await b.key('Enter');
    }
    await until(()=>match('Present'),'keyboard opens real Slides navigator');
    await resting();
    const [slides, slideImage] = await record(view,'slides',true);
    assert.equal(slides.tabs.Slides.pressed,'true');
    assert.equal(slides.tabs.Layers.pressed,'false');
    assert(slides.events.some(e=>e.type==='keydown' && e.key==='Enter'));
    assert(slides.present.box[3]===32);
    assert(slides.rows.length>=2);
    assert.deepEqual(slides.rows[0].box,[20,155,354,160]);

    if (assertParity) {
      for (const sample of [layers,hover,focused,slides]) {
        assert.deepEqual(sample.tabs.Layers.box,[255,64,29,29]);
        assert.deepEqual(sample.tabs.Slides.box,[285,64,29,29]);
        assert.equal(sample.sample.surface,'27272a');
        assert.equal(sample.sample.divider,'333338');
      }
      assert.equal(layers.sample.layers,'3d3d3f');
      assert.equal(layers.sample.focusOutside,'27272a');
      assert.equal(hover.sample.slides,'3d3d3f');
      assert.equal(slides.sample.slides,'3d3d3f');
      const ring = Buffer.from(focused.sample.focusOutside,'hex');
      assert(ring.every((v,i)=>Math.abs(v-[61,60,66][i]) <= 1),'dark keyboard ring is painted outside the button');
      assert.deepEqual(layers.rows[0].box,[9,149,376,28]);
      assert.equal(layers.selectedChip.left,15);
      assert.equal(layers.selectedChip.right,379);
      assert.equal(layers.selectedChip.color,'283751');
      assert.deepEqual([rowHover.hoverChip?.left,rowHover.hoverChip?.right,rowHover.hoverChip?.color],
        [15,379,'313133']);
      if (!isPen) assert(!slides.tabs.Components && !slides.tabs.Libraries && !slides.tabs['Chat history']);
    }

    if (isPen) {
      assert.equal(slides.inspectorName,selectionName,'switching the Pen navigator retains Inspector selection');
    } else {
      assert.deepEqual(await mirror(),selection,'switching navigator does not select a board');
      assert.deepEqual(slides.inspector.box,layers.inspector.box,'same Inspector geometry');
      assert.deepEqual(pose(slideImage,[w,h],layers.inspector.box[0]),witness,'same canvas pose under Slides');
      const play = slides.play;
      assert(play,'the real external Play control remains');
      await click('Present');
      await until(async()=>!(await match('Sidebar')),'real presentation entered');
      await b.key('Escape');
      await until(()=>match('Present'),'Escape restores Slides and its action bar');
      await resting();
      const [returned, returnedImage] = await record(view,'present-return',false);
      assert.deepEqual(returned.play.box,play.box);
      assert.deepEqual(await mirror(),selection,'return from Present preserves the selected nested layer');
      assert.deepEqual(pose(returnedImage,[w,h],layers.inspector.box[0]),witness,'return restores the edit pose');
    }

    await click('Layers');
    await until(async()=>(await art())?.selected==='true','return to Layers with original node still selected');
    await click('Sidebar');
    await until(async()=>(await match('Sidebar'))?.box[0]===12,'external Sidebar closes and moves once');
    await resting();
    const [closed, closedImage] = await record(view,'sidebar-closed',false);
    assert(!closed.tabs.Layers);
    await click('Sidebar');
    await until(async()=>(await match('Sidebar'))?.box[0]===398,'external Sidebar opens');
    await resting();
    const [open, openImage] = await record(view,'sidebar-reopened',false);
    assert.deepEqual(open.rows.filter(c=>c.selected==='true').map(c=>c.name),[selectionName]);
    if (!isPen) {
      assert.deepEqual(await mirror(),selection);
      assert.deepEqual(open.inspector.box,layers.inspector.box);
      const getPose = image => pose(image,[w,h],layers.inspector.box[0]);
      assert.deepEqual(getPose(closedImage),witness,'R80 Sidebar close leaves art parked');
      assert.deepEqual(getPose(openImage),witness,'R80 Sidebar reopen leaves art parked');
      open.pose = {initial:witness,closed:getPose(closedImage),reopened:getPose(openImage)};

      // The R12 fixture has exactly two real pages. Find the active page
      // chip in the screenshot, then use its visible sibling's hit target.
      const ys = [];
      for (let y=96; y<h-107; y+=.5) if (css(openImage,151,y)==='303030') ys.push(y);
      assert(ys.length>=48 && ys.length<=58,'visible active Pages row');
      const pageY = ys[Math.floor(ys.length/2)], doc = await get(base,'/api/mcp/document');
      open.pages = {activeY:pageY, nextY:pageY+32};
      if (mode==='verify') assert(pageY>h-186,'product-only Pages live below the workbench tree');
      await b.click([151,pageY+32]);
      await until(async()=>!await art(),'click switches to the empty alternate page');
      const [empty] = await record(view,'alternate-page',false);
      assert(!empty.tabs.Slides, 'an empty product page does not expose a fake Slides destination');
      if (mode==='verify') assert.deepEqual(empty.tabs.Layers.box,layers.tabs.Layers.box);
      await b.click([151,pageY]);
      await until(art,'original authored page is reachable again');
      assert.deepEqual((await get(base,'/api/mcp/document')).document,doc.document,'switching pages does not edit the art');

      await b.click([369,pageY-30]);
      await until(async()=>(await get(base,'/api/mcp/document')).document.pages.length===3,'real + adds a page');
      await b.key('z','KeyZ',primary);
      await until(async()=>(await get(base,'/api/mcp/document')).document.pages.length===2,'one Undo removes only the added page');
      const [back] = await record(view,'page-undo',false);
      back.pageUndo = true;
    }
    await record(view,'complete',false);
    console.log(mode,view,'verified');
  }
}

if (isPen) await withChrome(b=>run(b));
else await withDaemon(bundle,false,base=>withChrome(b=>run(b,base)),fixture);
