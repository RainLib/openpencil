// Trusted measurement of the stop editor in a disposable Pen document.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { center } from '../r124-gradient-inspector/browser.mjs';
import { pen } from '../r124-gradient-inspector/pen.mjs';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';

const [out,mode]=process.argv.slice(2);
assert(out&&(!mode||mode==='--summarize'),'Supply an output directory and optional --summarize');

function controls(){
  const box=e=>{
    const {x,y,width,height}=e.getBoundingClientRect();
    return [x,y,width,height].map(n=>Math.round(n*1000)/1000);
  };
  const label=e=>e.getAttribute('aria-label')||e.title||e.innerText?.trim()||'';
  const describe=e=>({name:label(e),box:box(e),tag:e.tagName,
    role:e.getAttribute('role'),type:e.getAttribute('type'),value:e.value,
    selected:e.getAttribute('aria-selected'),step:e.getAttribute('step'),
    icon:e.querySelector('svg')?.getAttribute('class')});
  const visible=e=>box(e)[2]>1&&box(e)[3]>1&&getComputedStyle(e).visibility==='visible';
  const dialogs=[...document.querySelectorAll('[role=dialog][data-state=open]')].filter(visible);
  const main=dialogs.find(e=>[...e.querySelectorAll('input')].some(i=>/\d%$/.test(i.value)));
  const nested=dialogs.find(e=>e!==main);
  const list=(where,q)=>where?[...where.querySelectorAll(q)].filter(visible).map(describe):[];
  const menu=[...document.querySelectorAll('[role=listbox]')].find(visible);
  return {main:main&&box(main),nested:nested&&box(nested),menu:menu&&box(menu),active:describe(document.activeElement),
    buttons:list(nested,'button'),combos:list(nested,'[role=combobox]'),
    inputs:list(nested,'input'),options:list(document,'[role=option]'),
    eyeApi:typeof window.EyeDropper,eyeCalls:window.r133EyeCalls??null};
}

async function observe({b,at,click,ensureEditor,esc,wait,receipt,stageStops,original}){
  const snapshot=()=>b.js(`(${controls})()`);
  const settle=()=>b.stable();
  const probe=async(name,condition)=>{
    if(condition)await until(async()=>condition(await snapshot()),name,9000);
    await at(name,{paint:false});
    return snapshot();
  };
  const base=stageStops(original);
  const checkStops=async()=>assert.deepEqual(stageStops(await at('unchanged-'+receipt.picker.formats.length,{paint:false})),base);
  const reopen=async()=>{
    if(!(await snapshot()).nested) await click((await ensureEditor()).rows[0].swatch);
    return until(async()=>{const s=await snapshot();return s.combos.length===1&&s;},'nested picker is open');
  };
  await reopen();
  const opened=await probe('picker-open',s=>s.combos.length===1);
  receipt.picker={opened,formats:[],menuEscape:null,persistence:null,eye:null};
  await click(opened.combos[0].box);
  const all=await probe('format-list',s=>s.options.length>1);
  const labels=all.options.map(o=>o.name);
  receipt.picker.options=all.options;
  receipt.picker.menuBox=all.menu;
  await esc();
  receipt.picker.menuEscape=await probe('format-escape',s=>!s.options.length);
  for(const format of labels){
    const now=await reopen();
    await click(now.combos[0].box);
    const options=await until(async()=>{
      const view=await snapshot();return view.options.find(o=>o.name===format);
    },'actual '+format+' option');
    await click(options.box);
    const mode=await probe('format-'+format.toLowerCase(),s=>s.combos[0]?.name===format&&!s.options.length);
    receipt.picker.formats.push({format,mode});
    await checkStops();
  }

  // Reopen the same stop before any document edit.
  await esc();
  await wait(s=>s.gradient&&!s.stopColor,'Escape returns to the stop editor');
  await click((await ensureEditor()).rows[0].swatch);
  receipt.picker.persistence=await probe('picker-reopened',s=>s.combos.length===1);
  const eyedrop=receipt.picker.persistence.buttons.find(n=>/pipette|dropper|pick color/i.test(n.icon??n.name));
  if(eyedrop){
    // Avoid touching the real desktop. Record the product's use of
    // EyeDropper and feed a deterministic sRGB return on this scratch page.
    await b.js(`(() => {
      window.r133EyeCalls=[];
      Object.defineProperty(window,'EyeDropper',{configurable:true,value:class {
        async open(options){
          r133EyeCalls.push({method:'open',hasSignal:!!options?.signal,isActive:navigator.userActivation.isActive});
          return {sRGBHex:'#ff8426'};
        }
      }});
    })()`);
    await click(eyedrop.box);
    await settle();
    const after=await probe('after-controlled-eyedropper');
    const applied=await at('eye-result',{paint:false});
    receipt.picker.eye={button:eyedrop,after,stops:stageStops(applied)};
  }
}

function summarize({view,browser,fixture,steps,picker,network}){
  const {opened,menuBox,options,menuEscape,formats,persistence,eye}=picker;
  const stopFields=step=>steps[step].gradient.rows.map(r=>r.fields.map(f=>f.value));
  const original=stopFields('editor');
  assert.deepEqual(formats.map(f=>f.format),['RGBA','HEX','CSS','HSL']);
  formats.forEach((_,i)=>assert.deepEqual(stopFields(`unchanged-${i+1}`),original));
  assert(menuEscape.main&&!menuEscape.nested&&!menuEscape.options.length);
  assert.deepEqual(menuEscape.active.box,steps.editor.gradient.rows[0].swatch);
  assert.equal(persistence.combos[0].name,'HSL');
  assert.deepEqual(eye.after.eyeCalls,[{method:'open',hasSignal:false,isActive:true}]);
  assert.deepEqual(eye.stops, [[original[0][0],'FF8426',original[0][2]],original[1]]);
  assert.equal(network.applicationOrProviderRequestsDelivered,0);
  return {view,browser,svgSha256:fixture.svgSha256,editorChunk:network.publicEditorChunk,
    panel:opened.nested,formatTrigger:opened.combos[0].box,optionsBox:menuBox,
    options:Object.fromEntries(options.map(o=>[o.name,o.box])),original,
    modes:Object.fromEntries(formats.map(({format,mode})=>[format,
      mode.inputs.map(i=>({box:i.box,value:i.value}))])),
    escapeWithList:{gradient:menuEscape.main,nested:null,focus:menuEscape.active.box},
    reopenedFormat:persistence.combos[0].name,
    eye:{box:eye.button.box,api:opened.eyeApi,calls:eye.after.eyeCalls,
      substitute:'#ff8426',stops:eye.stops},applicationOrProviderRequestsDelivered:0};
}

const reference={};
for(const [name,w] of [['wide',1100],['narrow',760]]){
  if(!mode) await pen(join(out,name),[w,760,2],observe);
  reference[name]=summarize(JSON.parse(await readFile(join(out,name,'receipt.json'))));
  console.log(`R133 ${name}: nested picker controls and behavior ${mode?'confirmed from receipt':'measured'}`);
}
await writeFile(join(out,'reference.json'),JSON.stringify(reference,null,2)+'\n');
