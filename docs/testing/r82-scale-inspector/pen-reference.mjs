#!/usr/bin/env node
// Inspect only the visible Scale controls of a disposable anonymous design.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [dir, size = 'wide', motionOption] = process.argv.slice(2);
const view = {wide:[1298,1029,2], narrow:[820,900,2]}[size];
assert(dir && view && [undefined,'--motion','--workflow','--complex','--handles'].includes(motionOption),
  'Usage: node pen-reference.mjs /output wide|narrow [--motion|--workflow|--complex|--handles]');
const out = resolve(dir);
await mkdir(out, {recursive:true});

await withChrome(async b => {
  await b.size(...view);
  const n = await b.cdp('Page.navigate', {url:'https://app.pen.dev/'});
  assert(!n.errorText, n.errorText);
  await until(() => b.js(`location.origin==='https://app.pen.dev' &&
    /Sign In/.test(document.body.innerText) && /untitled\\.pen/i.test(document.body.innerText) &&
    document.querySelector('canvas') && document.querySelector('[aria-label="Move"]') &&
    !document.querySelector('[role="treeitem"]') ? true : false`).catch(()=>false), 'fresh anonymous Pen canvas', 25000);
  await b.cdp('Network.emulateNetworkConditions', {
    offline:true, latency:0, downloadThroughput:0, uploadThroughput:0,
  });
  assert.equal(await b.js('navigator.onLine'), false);
  await b.js(`{
    const seen = window.r82ScaleInput = [];
    for (const type of ['pointerdown','pointerup','keydown','input','focusin']) {
      addEventListener(type,e=>seen.push({type,key:e.key,target:e.target.tagName,
        x:e.clientX,y:e.clientY, label:e.target.getAttribute('aria-label') || e.target.title || null,
        trusted:e.isTrusted}),true);
    }
  }`);
  const [w, h] = view;
  const from = [Math.round(w*.43), Math.round(h*.36)], to = [from[0]+100, from[1]+60];
  await b.click(from);
  await b.key('r', 'KeyR');
  await b.drag(from, to);

  const snapshot = () => b.js(`(() => {
    const bounds = e => {const {x,y,width,height}=e.getBoundingClientRect(); return [x,y,width,height];};
    const visible = ([x,y,w,h]) => w>0 && h>0 && x+w>innerWidth-242 && x<innerWidth && y+h>0 && y<innerHeight;
    const text = s => s?.replace(/\\s+/g,' ').trim().slice(0,100);
    const entries = [...document.querySelectorAll('input,textarea,button,[role="radio"],[role="gridcell"],h2,h3')]
      .map(e=>({tag:e.tagName,box:bounds(e),label:e.getAttribute('aria-label'),
        title:e.getAttribute('title'), value:e.value, placeholder:e.getAttribute('placeholder'),
        type:e.type, role:e.getAttribute('role'), parent:text(e.parentElement.innerText),
        text:text(e.textContent), hidden:getComputedStyle(e).visibility==='hidden',
        pressed:e.getAttribute('aria-pressed'),checked:e.getAttribute('aria-checked'),
        childBackground:e.firstElementChild ? getComputedStyle(e.firstElementChild).backgroundColor : undefined,
        active:e===document.activeElement, range:e.tagName==='INPUT' ? [e.selectionStart,e.selectionEnd] : undefined}))
      .filter(e=>!e.hidden && visible(e.box));
    const tool = [...document.querySelectorAll('button[aria-label]')].map(e=>({
        label:e.getAttribute('aria-label'),box:bounds(e),pressed:e.getAttribute('aria-pressed')}))
      .filter(e=>/^(Scale|Move|Move Tools)$/.test(e.label));
    const panel = [...document.querySelectorAll('aside,[role="complementary"]')]
      .filter(e=>visible(bounds(e))).map(e=>({box:bounds(e),text:text(e.innerText)}));
    return {entries,tool,panel,focus:document.activeElement.tagName};
  })()`);
  const read = async tag => {
    await b.stable();
    const v = await snapshot();
    await writeFile(join(out,tag+'.png'), Buffer.from(await b.shot(),'base64'));
    return v;
  };
  function dimensions(state) {
    const fields = state.entries.filter(e=>e.tag==='INPUT' && ['X','Y','W','H'].includes(e.parent));
    const numbers = Object.fromEntries(fields.map(e=>[e.parent,Number(e.value)]));
    return ['X','Y','W','H'].every(key=>Number.isFinite(numbers[key])) && numbers;
  }
  const before = await until(async() => dimensions(await snapshot()), 'ordinary Inspector after actual drag');
  assert.deepEqual([before.W,before.H],[100,60]);
  await read('move');
  const click = ([x,y,w,h]) => b.click([x+w/2,y+h/2]);
  const factorField = entries => entries.find(e=>e.tag==='INPUT' && e.value==='1x');
  async function enterScale() {
    await b.key('k', 'KeyK');
    return until(async () => {
      const v = await snapshot();
      return v.tool.some(c=>c.label==='Scale') && factorField(v.entries) && v;
    }, 'K replaces the real tool and exposes its factor');
  }
  async function moved(expected,label) {
    await until(async () => {
      const snap = await snapshot();
      const d = dimensions(snap);
      return snap.tool.some(t=>t.label==='Move') && d && Object.keys(expected).every(k=>d[k]===expected[k]);
    }, label);
    return dimensions(await snapshot());
  }
  if (motionOption==='--workflow') {
    const {runWorkflow} = await import('../r85-scale-panel/reference-workflow.mjs');
    await runWorkflow({b, out, before, snapshot, dimensions, enterScale, read, click, w});
    return;
  }
  if (motionOption==='--complex') {
    const {runComplex} = await import('../r89-scale-complex/reference.mjs');
    await runComplex({b,out,before,snapshot,dimensions,enterScale,read,click,from});
    return;
  }
  if (motionOption==='--handles') {
    const {runHandles} = await import('../r89-scale-complex/reference-handles.mjs');
    await runHandles({b,out,before,snapshot,dimensions,enterScale,read,click,from});
    return;
  }
  const cases = [];
  const motion = {};
  async function observeMotion() {
    await b.js(`(() => {
      const t0 = performance.now();
      const trace = window.r82ScaleMotion = {frames:[], at:null};
      addEventListener('keydown', e=>{
        if (e.isTrusted) trace.at=performance.now()-t0;
      },{once:true,capture:true});
      function chain(e) {
        if (!e) return null;
        let outer=null, opacity=1, box=null;
        for (let a=e; a && a!==document.body; a=a.parentElement) {
          const {x,y,width,height}=a.getBoundingClientRect();
          if (a===e) box=[x,y,width,height];
          if (Math.abs(width-221) < 1 && x>innerWidth-250) outer=[x,y,width,height];
          opacity*=Number(getComputedStyle(a).opacity);
        }
        return {box,outer,opacity};
      }
      function take(t) {
        const inputs=[...document.querySelectorAll('input')];
        const factor=inputs.find(e=>(e.value==='1x'||e.value==='200%') &&
          e.getBoundingClientRect().x>innerWidth-250 && e.getBoundingClientRect().width>0);
        const position=inputs.find(e=>e.parentElement.innerText.trim()==='X' &&
          e.getBoundingClientRect().x>innerWidth-250 && e.getBoundingClientRect().width>0);
        trace.frames.push({t:t-t0,factor:chain(factor),position:chain(position)});
        if(t-t0<440) requestAnimationFrame(take);
      }
      requestAnimationFrame(take);
    })()`);
  }
  async function readMotion() {
    await delay(460);
    const r = await b.js('r82ScaleMotion');
    assert(Number.isFinite(r.at) && r.frames.length>=8,'trusted key and real paint opportunities');
    return r;
  }
  const primary = await b.js('navigator.platform.includes("Mac")') ? 4 : 2;
  for (const [name, anchorColumn, anchorRow, edit, literal, value] of [
    ['center',1,1,'factor','200%',2],
    ['top-left',0,0,'factor','2',2],
    ['bottom-right',2,2,'width','150',1.5],
  ]) {
    const trace = motionOption && name==='center';
    if (trace) {
      await b.move([30,h-57]);
      await observeMotion();
    }
    await enterScale();
    if (trace) motion.enter = await readMotion();
    else await delay(320);
    const scale = await read('scale-'+name);
    const factor = factorField(scale.entries);
    assert(factor?.active, 'K puts real focus in the factor field');
    assert.deepEqual(factor.range, [0,2], 'K selects the current factor');
    const [fx,fy] = factor.box;
    const anchors = scale.entries
      .filter(e=>e.tag==='BUTTON' && e.box[0]>fx+90 && e.box[1]>=fy && e.box[1]<fy+56 &&
        e.box[2]===26 && e.box[3]===20)
      .sort((a,b)=>a.box[1]-b.box[1] || a.box[0]-b.box[0]);
    assert.equal(anchors.length,9,'active 3-by-3 anchor buttons');
    if (anchorColumn!==1 || anchorRow!==1) {
      await click(anchors[anchorRow*3+anchorColumn].box);
      await b.stable();
    }
    const field = edit==='width'
      ? scale.entries.find(e=>e.tag==='INPUT' && e.parent==='W')
      : factor;
    if (name!=='center') {
      // Drive the target with normal keyboard selection rather than assigning its value.
      await click(field.box);
      const chord = {key:'a', code:'KeyA', modifiers:primary, windowsVirtualKeyCode:65};
      await b.cdp('Input.dispatchKeyEvent',{...chord,type:'rawKeyDown',commands:['selectAll']});
      await b.cdp('Input.dispatchKeyEvent',{...chord,type:'keyUp'});
      assert.equal(await b.js('document.activeElement.selectionStart'),0);
      assert(await b.js('document.activeElement.selectionEnd > 0'),'text is selected before replacement');
    }
    await b.cdp('Input.insertText',{text:literal});
    const draft = await snapshot();
    if (trace) await observeMotion();
    await b.key('Enter','Enter');
    const wanted = {
      X:before.X-(value-1)*before.W*anchorColumn/2,
      Y:before.Y-(value-1)*before.H*anchorRow/2,
      W:before.W*value,H:before.H*value,
    };
    const after = await moved(wanted, name+' Enter commits proportional geometry at the chosen anchor')
      .catch(async error => {
        const state = await read('unexpected-'+name);
        await writeFile(join(out, 'unexpected-'+name+'.json'), JSON.stringify({
          wanted, observed:dimensions(state), state, draft, anchors, field
        },null,2)+'\n');
        throw error;
      });
    if (trace) motion.apply = await readMotion();
    await read('after-'+name);
    await b.key('z','KeyZ',primary);
    const restored = await moved(before, 'one Undo restores the original geometry');
    cases.push({name,edit,literal,factor:field.box,anchors:anchors.map(e=>e.box),before,after,restored,
      drafting:draft.entries.find(e=>e.active && e.tag==='INPUT')?.value,
      scale:scale.entries.filter(e=>e.tag==='INPUT' && e.box[1]>=200 && e.box[1]<=230),
      tool:scale.tool});
  }
  const trusted = (await b.js('r82ScaleInput')).filter(e=>e.trusted);
  assert(trusted.some(e=>e.key==='k') && trusted.some(e=>e.type==='pointerdown'));
  await writeFile(join(out, 'inspect.json'), JSON.stringify({
    browser:(await b.cdp('Browser.getVersion')).product, size, view, from, to, cases, trusted,
  }, null, 2)+'\n');
  if (motionOption) await writeFile(join(out,'motion.json'),JSON.stringify(motion)+'\n');
  console.log(JSON.stringify({size,cases:cases.map(({name,before,after,restored})=>({name,before,after,restored}))}));
});
