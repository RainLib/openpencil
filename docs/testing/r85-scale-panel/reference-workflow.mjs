// Extra behavioral witnesses for the anonymous Pen draft from pen-reference.mjs.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export async function runWorkflow({b, out, before, snapshot, dimensions, enterScale, read, click, w}) {
  const readFocus = () => b.js(
    "(() => {const e=document.activeElement,r=e.getBoundingClientRect();return {" +
    "role:e.getAttribute('role'),label:e.getAttribute('aria-label'),tag:e.tagName," +
    "text:e.textContent?.trim().slice(0,28),box:[r.x,r.y,r.width,r.height]};})()");
  const brief = ({entries,tool,focus}) => ({
    tool:tool[0]?.label, focus,
    fields:entries.filter(e=>e.tag==='INPUT'&&e.box[1]>=200&&e.box[1]<=230)
      .map(e=>[e.parent,e.value,e.active]),
  });
  const settled = async () => { await b.stable(); return snapshot(); };
  const cmd = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  const assertScale = (state, values) => {
    assert.equal(state.tool,'Scale');
    assert.deepEqual(state.fields.map(f=>f[1]),values);
    return state;
  };
  const geometryClose = (g, expected) => {
    assert.deepEqual([g?.W,g?.H],[expected.W,expected.H]);
    assert(Math.abs(g.X-expected.X)<=1 && Math.abs(g.Y-expected.Y)<=1,
      'displayed preset coordinates stay within one document pixel');
  };
  const receipt = {before, keyboard:{}, editing:{}, menu:{}};
  const first = await enterScale();
  const f = first.entries.find(e=>e.tag==='INPUT'&&e.value==='1x');
  const preset = first.entries.find(e=>e.tag==='BUTTON'&&e.label==='Presets');
  const close = first.entries.find(e=>e.tag==='BUTTON'&&e.box[0]===w-46&&e.box[1]===171);
  assert(f && preset && close);
  const pivots = first.entries.filter(e=>e.tag==='BUTTON'&&e.box[2]===26&&e.box[3]===20&&e.box[1]>=230&&e.box[1]<=278)
    .sort((a,b)=>a.box[1]-b.box[1]||a.box[0]-b.box[0]);
  assert.equal(pivots.length,9);
  const field = text => b.cdp('Input.insertText',{text});
  await field('3x');
  receipt.editing.draft = assertScale(brief(await settled()),['100','60','3x']);
  await b.key('Escape','Escape');
  receipt.editing.cancel = assertScale(brief(await settled()),['100','60','1x']);
  await b.key('Escape','Escape');
  const move = await settled();
  assert.equal(brief(move).tool,'Move');
  assert.deepEqual(dimensions(move),before);

  await enterScale();
  const steps = [];
  for(let i=0;i<3;i++) {
    await b.key('Tab','Tab');
    await b.stable();
    steps.push(await readFocus());
  }
  assert.deepEqual(steps.map(x=>x.box),[preset.box,pivots[0].box,pivots[1].box]);
  receipt.keyboard.tab = steps;
  await b.key('Tab','Tab',8);
  await b.key('Tab','Tab',8);
  await b.js(
    "(() => {const t0=performance.now(), trace=window.scalePresetMotion={frames:[]};"+
    "function take(t) {const e=document.querySelector('[role=option]')?.closest('[role=listbox]');"+
    "if(e){const r=e.getBoundingClientRect();let alpha=1;"+
    "for(let a=e;a&&a!==document.body;a=a.parentElement)alpha*=Number(getComputedStyle(a).opacity);"+
    "trace.frames.push([t-t0,r.x,r.y,r.width,r.height,alpha]);}"+
    "if(t-t0<410)requestAnimationFrame(take);}"+
    "addEventListener('pointerdown',e=>{if(e.isTrusted)trace.input=performance.now()-t0;},{capture:true,once:true});"+
    "requestAnimationFrame(take);})()");
  await click(preset.box);
  await delay(430);
  receipt.menu.motion = await b.js('scalePresetMotion');
  assert(receipt.menu.motion.input>=0);
  assert(receipt.menu.motion.frames.some(f=>f[5]>0&&f[5]<1),'visible popup transition');
  receipt.menu.options = await b.js(
    "[...document.querySelectorAll('[role=option]')].map(e=>{const r=e.getBoundingClientRect();"+
    "return {text:e.innerText,box:[r.x,r.y,r.width,r.height]};}).filter(x=>x.box[2]>0)");
  assert.deepEqual(receipt.menu.options.map(e=>e.text), ['0.25x','0.5x','0.75x','1x','2x','3x','4x','5x','10x']);
  await read('preset-menu');
  await b.key('ArrowDown','ArrowDown');
  await b.stable();
  assert.equal((await readFocus()).text,'0.25x');
  await b.key('Home','Home');
  await b.key('ArrowDown','ArrowDown');
  await b.stable();
  assert.equal((await readFocus()).text,'0.5x');
  await b.key('Enter','Enter');
  receipt.keyboard.preset = assertScale(brief(await settled()),['50','30','0.5x']);
  await click(close.box);
  receipt.keyboard.geometry = dimensions(await settled());
  geometryClose(receipt.keyboard.geometry,{X:before.X+25,Y:before.Y+15,W:50,H:30});
  await b.key('z','KeyZ',cmd);
  await until(async()=>dimensions(await snapshot())?.W===100,'undo real keyboard preset');

  await enterScale();
  await field('250%');
  await click(pivots[0].box);
  receipt.editing.blur = assertScale(brief(await settled()),['250','150','2.5x']);
  await click(preset.box);
  await delay(270);
  await click(receipt.menu.options.find(e=>e.text==='2x').box);
  receipt.editing.repeat = assertScale(brief(await settled()),['200','120','2x']);
  await click(close.box);
  const g = dimensions(await settled());
  geometryClose(g,{X:before.X-75,Y:before.Y-45,W:200,H:120});
  receipt.editing.geometry = g;
  await b.key('z','KeyZ',cmd);
  receipt.editing.firstUndo = dimensions(await settled());
  geometryClose(receipt.editing.firstUndo,{X:before.X-75,Y:before.Y-45,W:250,H:150});
  await b.key('z','KeyZ',cmd);
  receipt.editing.secondUndo = dimensions(await settled());
  geometryClose(receipt.editing.secondUndo,before);
  // A choice from the toolbar still returns keyboard focus to its
  // disclosure, even with a selection. Only the bare K focuses 1x.
  const toggle = (await snapshot()).tool.find(e=>e.label==='Move Tools');
  await click(toggle.box);
  const scaleItem = await until(()=>b.js(
    "(()=>{const e=[...document.querySelectorAll('[role=menuitemradio]')].find(e=>e.innerText.startsWith('Scale'));"+
    "if(!e)return false;const r=e.getBoundingClientRect();return r.width>0&&[r.x,r.y,r.width,r.height];})()"),
    'real Move Tools option');
  await delay(160);
  await click(scaleItem);
  await delay(180);
  receipt.keyboard.toolbarFocus = await readFocus();
  assert.equal(receipt.keyboard.toolbarFocus.label,'Move Tools');
  assertScale(brief(await settled()),['100','60','1x']);
  await b.key('v','KeyV');
  assert.equal(brief(await settled()).tool,'Move');
  const active = await enterScale();
  await click(pivots[2].box);
  await click(active.entries.find(e=>e.tag==='INPUT'&&e.parent==='H').box);
  const select = {key:'a', code:'KeyA', modifiers:cmd, windowsVirtualKeyCode:65};
  await b.cdp('Input.dispatchKeyEvent',{...select,type:'rawKeyDown',commands:['selectAll']});
  await b.cdp('Input.dispatchKeyEvent',{...select,type:'keyUp'});
  await field('90');
  await b.key('Enter','Enter');
  receipt.editing.height = dimensions(await settled());
  geometryClose(receipt.editing.height,{X:before.X-50,Y:before.Y,W:150,H:90});
  await writeFile(join(out,'workflow.json'),JSON.stringify(receipt,null,2)+'\n');
  console.log(JSON.stringify({geometry:g,keyboard:receipt.keyboard.geometry,menu:receipt.menu.options}));
}
