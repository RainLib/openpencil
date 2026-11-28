#!/usr/bin/env node
// Trusted pointer/keyboard input in an isolated CanvasKit editor.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual as same} from 'node:util';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle, output] = process.argv.slice(2);
assert(bundle && output, 'Usage: node replay.mjs /web-package /evidence');
const out = resolve(output);
const fixture = fileURLToPath(new URL('../r82-scale-tool/fixture.op', import.meta.url));
const digest = createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out, {recursive:true});

const initial = [40, 0, 120, 80, 8, 10];
const factor = 2072, width = 2070, height = 2071;
const presets = 2074, center = 2084, topLeft = 2080, topRight = 2082, bottomRight = 2088;
const ratios = ['0.25x','0.5x','0.75x','1x','2x','3x','4x','5x','10x'];
const midpoint = ([x,y,w,h])=>[x+w*0.5,y+h*0.5];

for(const [lane,w,h] of [['wide',1298,1029],['narrow',820,900]]) {
  await withDaemon(bundle, false, base => withChrome(async b => {
    const receipt = {view:[w,h,2], digest, numeric:{}, palette:{}, focus:[], checks:{}};
    const write = () => writeFile(join(out, lane+'.json'), JSON.stringify(receipt,null,2)+'\n');
    const controls = () => b.js(
      "[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{" +
      "const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);" +
      "return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label')," +
      "value:e.getAttribute('aria-description'),role:e.getAttribute('role')," +
      "pressed:e.getAttribute('aria-pressed'),expanded:e.getAttribute('aria-expanded')," +
      "box:[x,y,r-x,b-y]};})");
    const byId = async id => (await controls()).find(e=>e.id===id);
    const named = async (label,role) => (await controls()).find(e=>e.label===label&&e.role===role);
    const ready = id => until(()=>byId(id), 'scale control '+id);
    const clicked = async id => b.click(midpoint((await ready(id)).box));
    const focus = () => b.js('document.activeElement.dataset.opA11yId || document.activeElement.id');
    const hasFocus = id => until(async()=>await focus()===String(id), 'keyboard focus '+id);
    const tool = name => until(async()=> (await named(name,'button'))?.pressed==='true', name+' active');
    const authored = () => get(base,'/api/mcp/document').then(r=>r.document.pages[0].children[0]);
    const geometry = n => [n.x,n.y,n.width,n.height,n.stroke.thickness,n.cornerRadius];
    const state = (values, label) => until(async()=>{
      const n = await authored();
      return same(geometry(n), values) && n;
    },label,8500);
    const shot = async tag => {
      await b.stable();
      const img = await b.shot();
      await writeFile(join(out,lane+'-'+tag+'.png'),Buffer.from(img,'base64'));
      return screenPng(img);
    };
    const scale = async () => {
      await b.key('k','KeyK');
      await tool('Scale');
      await hasFocus('op-ime-input');
      assert.equal((await ready(factor)).value,'1x');
      assert.equal((await ready(center)).pressed,'true');
    };
    const literal = value => b.cdp('Input.insertText',{text:value});
    const seed = async (id, text) => {
      await clicked(id);
      await hasFocus('op-ime-input');
      await b.key('a','KeyA',2);
      await literal(text);
    };
    const undo = async () => {
      await b.key('z','KeyZ',2);
      await state(initial,'single Undo restores all authored geometry and styles');
    };
    try {
      await b.size(w,h,2);
      const nav = await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
      assert(!nav.errorText,nav.errorText);
      const layer = await until(()=>named('R82 Rectangle','treeitem'),'real editable fixture loaded',20000);
      await b.click(midpoint(layer.box));
      await until(()=>byId(2000),'selected object in inspector');
      await state(initial,'original geometry');
      await b.js("const scaleEvents=window.scaleInputEvents=[];" +
        "for(const t of ['keydown','pointerdown','beforeinput','focusin']) " +
        "document.addEventListener(t,e=>scaleEvents.push({type:t,key:e.key,x:e.clientX,y:e.clientY,trusted:e.isTrusted}),true);");

      await scale();
      const right = w - 229;
      for (const [id, box] of [
        [2000,[right,52,221,261]], [width,[right+16,200,92.5,24]], [height,[right+114.5,200,92.5,24]],
        [factor,[right+16,230,78,24]], [presets,[right+95,230,20,24]],
        [topLeft,[right+121,230,26,20]], [bottomRight,[right+181,278,26,20]],
      ]) {
        const got = (await ready(id)).box;
        assert.deepEqual(got, box, 'matches Pen reference CSS geometry for '+id);
        receipt.palette[id] = got;
      }
      const img = await shot('center');
      assert.deepEqual([img.width,img.height],[w*2,h*2]);
      receipt.palette.pixels = [[right+175,237],[right+12,310],[right+45,211]]
        .map(([x,y])=>Array.from(img.pixel(x*2,y*2)));
      assert.deepEqual(receipt.palette.pixels[0].slice(0,3),[55,55,57],'painted anchor grid surface');
      await literal('200%');
      await until(async()=> (await byId(factor))?.value==='200%', 'automatic K focus replaced selected 1x');
      await state(initial,'draft has not written geometry');
      assert.equal((await ready(width)).value,'120');
      await b.key('Enter','Enter');
      receipt.numeric.percent = geometry(await state([-20,-40,240,160,16,20],'200% anchored at center'));
      await tool('Move');
      assert.equal(await byId(factor),undefined);
      await undo();

      for(const [name, anchor, field, text, expected] of [
        ['factor',topLeft,factor,'2',[40,0,240,160,16,20]],
        ['width',bottomRight,width,'150',[10,-20,150,100,10,12.5]],
        ['height',topRight,height,'120',[-20,0,180,120,12,15]],
      ]) {
        await scale();
        await clicked(anchor);
        await until(async()=> (await byId(anchor))?.pressed==='true','selected anchor');
        await seed(field,text);
        await b.key('Enter','Enter');
        receipt.numeric[name] = geometry(await state(expected, 'edited '+name));
        await tool('Move');
        await undo();
      }
      await scale();
      await literal('3x');
      await b.key('Escape','Escape');
      await tool('Scale');
      await state(initial,'first Escape cancels draft without leaving Scale');
      await b.key('Escape','Escape');
      await tool('Move');
      await state(initial,'second Escape leaves Scale without edits');

      await scale();
      for(const id of [presets, topLeft, topLeft+1]) {
        await b.key('Tab','Tab'); await hasFocus(id); receipt.focus.push(id);
      }
      await b.key('Tab','Tab',8); await hasFocus(topLeft);
      await b.key('Tab','Tab',8); await hasFocus(presets);
      await b.js(
        "(() => {const start=performance.now(), rows=window.scalePopupFrames=[];" +
        "function frame(t){const list=document.querySelector('[data-op-a11y-id=\"2075\"]');" +
        "if(list)rows.push([t-start,list.dataset.opBounds.split(',').map(Number)]);" +
        "if(t-start<500)requestAnimationFrame(frame);}requestAnimationFrame(frame);})()");
      await b.key('Enter','Enter');
      const menu = () => until(async()=> same((await byId(2075))?.box,[right-12,259,126,260]),'settled preset geometry');
      await menu();
      assert.equal((await ready(2075)).role, 'listbox');
      assert.deepEqual((await controls()).filter(e=>e.id>=2090&&e.id<=2098).map(e=>e.label),ratios);
      const menuImg = await shot('presets');
      assert.deepEqual(Array.from(menuImg.pixel((right+68)*2,360*2)).slice(0,3),[38,38,40]);
      const frames = await b.js('scalePopupFrames');
      assert(frames.some(([,r])=>r[2]-r[0]>119 && r[2]-r[0]<126), 'popup travels between endpoints');
      receipt.menuFrames = frames.map(([time,[x,y,r,b]])=>[Math.round(time),x,y,r-x,b-y]);
      await b.key('ArrowDown','ArrowDown'); await hasFocus(2090);
      await b.key('Home','Home'); await hasFocus(2090);
      await b.key('ArrowDown','ArrowDown'); await hasFocus(2091);
      await b.key('Enter','Enter');
      receipt.numeric.preset = geometry(await state([70,20,60,40,4,5],'0.5x by keyboard, center held'));
      await tool('Scale');
      assert.equal((await ready(factor)).value,'0.5x');
      assert.equal(await byId(2075),undefined);
      await clicked(2073);
      await tool('Move');
      await undo();

      await scale();
      await literal('2.5x');
      await clicked(topLeft);
      receipt.numeric.blur = geometry(await state([-50,-60,300,200,20,25],
        'blur commits on old center before new anchor takes effect'));
      assert.equal((await ready(topLeft)).pressed,'true');
      await tool('Scale');
      await clicked(presets);
      await menu();
      await clicked(2094);
      receipt.numeric.repeat = geometry(await state([-50,-60,240,160,16,20],
        '2x replaces the Scale session ratio at the current top left'));
      await tool('Scale');
      await clicked(2073);
      await tool('Move');
      await b.key('z','KeyZ',2);
      await state(receipt.numeric.blur, 'one Undo rolls back the second edit only');
      await undo();

      const events = await b.js('scaleInputEvents');
      assert(events.some(e=> e.trusted && e.type==='pointerdown' && e.y===240));
      assert(events.some(e=> e.trusted && e.type==='keydown' && e.key==='k'));
      assert(events.some(e=> e.trusted && e.type==='beforeinput'));
      receipt.checks = {draftIsolated:true,focusRestored:true,pointerAndKeyboard:true,historyBatched:true};
      receipt.trusted = events.filter(e=>e.trusted).length;
      console.log(JSON.stringify({lane,digest,numeric:receipt.numeric}));
    } catch (error) {
      receipt.failure = {error:String(error), focus:await focus(), controls:await controls(), node:await authored()};
      await shot('failure').catch(()=>{});
      throw error;
    } finally {
      await write();
    }
  }), fixture);
}
