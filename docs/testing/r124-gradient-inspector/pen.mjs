// Extends the R122 pen-reference.mjs guest file-picker and deep-pick route.
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { guardNetwork, publicPenBoot } from '../r118-model-picker/network.mjs';
import { browserRun, center, chooser, delta, initialPenStops, svg } from './browser.mjs';

const origin = 'https://app.pen.dev';
const guest = 'location.origin==="https://app.pen.dev" && /Sign In/.test(document.body?.innerText) && /untitled[.]pen/i.test(document.body?.innerText)';
const publicStatic = (url,method,type) => publicPenBoot(url,method,type) ||
  (url.origin===origin && method==='GET' && /^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(url.pathname));

// Only DOM rendered by the guest UI. Chrome fires the actual pointer/keyboard events.
function ui() {
  const box = e => {
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>Math.round(v*1000)/1000);
  };
  const visible = e => {
    const [x,y,w,h]=box(e);
    return w>1&&h>1&&x<innerWidth&&y<innerHeight&&x+w>0&&y+h>0&&getComputedStyle(e).visibility!=='hidden';
  };
  const all = (sel, root=document) => root ? [...root.querySelectorAll(sel)].filter(visible) : [];
  const text = e => e?.innerText?.trim() ?? '';
  const icon = e => e?.querySelector('svg')?.getAttribute('class');
  const leaf = all('span,div').find(e=>e.childElementCount===0&&text(e)==='Linear'&&!e.closest('[role=dialog]'));
  const trigger = leaf?.parentElement;
  const mainSwatch = trigger && all('div,span,button',trigger.parentElement.parentElement).find(e=>
    box(e)[2]===16&&box(e)[3]===16&&getComputedStyle(e).backgroundImage.includes('linear-gradient'));
  const dialogs = all('[role=dialog][data-state=open]');
  const dialog = dialogs.find(e=>[...e.querySelectorAll('input')].some(n=>/\d%$/.test(n.value)));
  const color = dialogs.find(e=>e!==dialog);
  const inside = selector => dialog ? all(selector,dialog) : [];
  const rail = inside('div').find(e=>box(e)[2]>200&&getComputedStyle(e).backgroundImage.startsWith('linear-gradient(to right'));
  const knobs = inside('div[style]').filter(e=>e.style.left.endsWith('%')&&box(e)[2]===20);
  const fields = inside('input');
  const rowDel = inside('button').filter(e=>icon(e)?.includes('lucide-minus'));
  const swatches = inside('button').filter(e=>box(e)[2]===16&&box(e)[3]===16);
  const add = inside('button').find(e=>icon(e)?.includes('lucide-plus'));
  const type = inside('[role=combobox]').find(e=>text(e)==='Linear');
  const menu = all('[role=listbox]')[0];
  const active = document.activeElement;
  const name = all('input').find(e=>!e.closest('[role=dialog]')&&e.value==='Path'&&box(e)[1]<100);
  const toggle = all('button').find(e=>box(e)[1]>=52&&box(e)[1]<92&&icon(e)?.includes('panel-right-open'));
  const closestPanel = header => {
    if(!header)return;
    let found;
    for(let e=header.parentElement;e;e=e.parentElement) {
      const [x,y,w,h]=box(e);
      if(y===52&&w>=210&&w<=240&&x+w===innerWidth-8&&h>(found?.[3]??0))found=[x,y,w,h];
    }
    return found;
  };
  return {inspector:closestPanel(name), name:name&&box(name), inspectorExpand:toggle&&box(toggle),
    active:{tag:active.tagName,role:active.getAttribute('role'),value:active.value||undefined,box:box(active),
      stopField:fields.includes(active)?fields.indexOf(active):undefined,
      withinColorDialog:!!color?.contains(active)},
    entry:trigger&&{label:text(trigger),box:box(trigger),swatch:mainSwatch?box(mainSwatch):[box(trigger)[0]+4,box(trigger)[1]+4,16,16],
      swatchFromStyle:!!mainSwatch},
    gradient:dialog&&{box:box(dialog),tabs:inside('button[aria-label]').slice(0,4).map(e=>e.getAttribute('aria-label')),
      type:type&&{box:box(type),label:text(type)}, rail:rail&&box(rail),
      handles:knobs.map(e=>({at:e.style.left,box:box(e)})), add:add&&box(add),
      rows:Array.from({length:fields.length/3},(_,i)=>({
        fields:fields.slice(3*i,3*i+3).map(e=>({value:e.value,box:box(e)})),
        swatch:swatches[i]&&box(swatches[i]), remove:rowDel[i]&&box(rowDel[i]),
      }))},
    typeMenu:menu&&{box:box(menu),options:[...menu.querySelectorAll('[role=option]')].map(text)},
    stopColor:color&&{box:box(color),format:text(all('[role=combobox]',color)[0])||text(color)},
  };
}

function stageStops(stage) {
  return stage.gradient?.rows.map(row=>row.fields.map(field=>field.value));
}

export async function pen(out, view, observe = null) {
  await withChrome(async b=>{
    await b.size(...view);
    const gate = await guardNetwork(b,publicStatic);
    const {step,receipt,mod,pickPath,undo,done} = await browserRun(b,out,'pen',view,gate,origin+'/');
    const read = () => b.js(`(${ui})()`);
    const at = (tag,opts) => step(tag,read,opts);
    const esc = () => b.key('Escape');
    const enter = () => b.key('Enter');
    const wait = (pred,n) => until(async()=>pred(await read()),n,5000);
    const click = box => b.click(center(box));
    const control = label => until(()=>b.js(`(()=>{
      const e=[...document.querySelectorAll('button,[role^=menuitem]')].find(e=>{
        const r=e.getBoundingClientRect();
        return r.width&&r.height&&(e.getAttribute('aria-label')===${JSON.stringify(label)}||e.innerText.trim()===${JSON.stringify(label)});
      });
      if(e){const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];}
    })()`),label,6500);

    await until(()=>b.js(`(${guest}) && !!document.querySelector('canvas')`).catch(()=>false),'unsigned untitled guest editor',25000);
    assert.equal(await b.js('document.querySelectorAll(\'[role="treeitem"]\').length'),0);
    receipt.fileChooser = await chooser(b,async()=>{
      await click(await control('Primitives'));
      await click(await control('Import Image or SVG…'));
    },svg);
    assert(await b.js(guest));
    await until(()=>b.js('document.body.innerText.includes("r122-editable-import.svg")'),'imported SVG frame');
    await b.click([Math.round(view[0]*.61),195]); // Empty canvas, below the font-loader toast.
    // A blocked third-party font request can flash a transient guest notice. The SVG has no text.
    await delay(4500);
    await until(()=>b.js('!/Failed to load font/.test(document.body.innerText)'), 'guest font toast settled', 9000);
    await at('artwork',{locate:true});
    await pickPath();
    const selected = await at('selected');
    assert(selected.name, '68×22 Path selected from the authored gradient pixels');
    if(!selected.entry) {
      assert(selected.inspectorExpand,'collapsed Inspector can be expanded in the narrow window');
      await click(selected.inspectorExpand);
    }
    const entryUI = await wait(s=>s.entry?.box&&s,'Linear entry');
    const [sx,sy] = entryUI.entry.swatch;
    const entryShot = await at('entry',{points:[[sx+3,sy+8],[sx+13,sy+8]]});
    assert(delta(entryShot.probes.slice(0,1),entryShot.probes.slice(1))>75,'two authored hues in the clickable thumbnail');

    const ensureEditor = async () => {
      const current=await read();
      if (!current.gradient) {
        assert(current.entry);
        await click(current.entry.swatch);
        await wait(s=>s.gradient?.rail,'gradient swatch opens popover with rail');
      }
      return (await read()).gradient;
    };
    const f = async (row,column) => (await ensureEditor()).rows[row].fields[column].box;
    const replace = async (row,column,content) => {
      const point=center(await f(row,column));
      await b.click(point);
      await wait(s=>s.active.stopField===row*3+column,'focused stop input');
      const selectedAll = () => b.js(`(()=>{
        const e=document.activeElement;
        return e.tagName==='INPUT'&&e.selectionStart===0&&e.selectionEnd===e.value.length;
      })()`);
      await b.key('a','KeyA',mod);
      await b.stable();
      if (!await selectedAll()) await b.click(point,{clicks:3});
      assert(await selectedAll(),'select the complete text in the actual stop input');
      await b.cdp('Input.insertText',{text:content});
      await wait(s=>column===0?parseFloat(s.active.value)===Number(content):s.active.value===content,'exact stop draft');
    };
    const g = await ensureEditor();
    const original = await at('editor');
    const samePaint = stage => assert(delta(stage.paint,original.paint)<=1,'paint is restored');
    const originalStops = stage => assert.deepEqual(stageStops(stage), initialPenStops);
    originalStops(original);

    if (observe) {
      await observe({ b, read, at, mod, enter, esc, wait, click, replace, ensureEditor, pickPath, undo,
        receipt, original, samePaint, originalStops, stageStops });
      assert(await b.js(guest));
      await done();
      return;
    }

    await click(g.type.box);
    await wait(s=>s.typeMenu,'gradient type options');
    const typeMenu = await at('type-menu');
    assert(typeMenu.typeMenu.options.includes('Linear'),'opened the gradient type list, not blend mode');
    await esc();
    const typeEsc = await at('type-menu-escape');
    assert(!typeEsc.typeMenu);

    await click(await f(0,1));
    assert.equal((await at('color-focus')).active.stopField,1);
    await b.key('Tab');
    assert.equal((await at('color-tab')).active.stopField,2);
    await b.key('Tab','Tab',8);
    assert.equal((await at('color-shift-tab')).active.stopField,1);
    await replace(0,1,'FFB020');
    samePaint(await at('color-draft'));
    await enter();
    const recolored = await at('color-applied');
    assert.equal(stageStops(recolored)[0][1],'FFB020');
    assert(delta(recolored.paint,original.paint)>100);
    await esc();
    const colorEscape = await at('editor-escape');
    assert(!colorEscape.gradient&&colorEscape.entry,'Escape closed paint editor, kept path selected');
    await undo();
    samePaint(await at('color-undo'));
    await ensureEditor();
    originalStops(await at('color-restored'));

    await replace(0,0,'25');
    await enter();
    const repositioned = await at('offset-applied');
    assert.equal(stageStops(repositioned)[0][0],'25%');
    assert(delta(repositioned.paint,original.paint)>25);
    await b.click([110,210]);
    const canvasOutside = await at('outside-canvas');
    assert(canvasOutside.entry&&canvasOutside.gradient,'this empty canvas click kept Pen’s paint editor and selection');
    await undo();
    const offsetRestored = await at('offset-undo');
    originalStops(offsetRestored);
    samePaint(offsetRestored);

    const railPoint = ([x,y,w,h],fraction) => [x+w*fraction,y+h/2];
    await b.click(railPoint((await ensureEditor()).rail,.37));
    const inserted = await at('rail-added');
    assert.deepEqual(stageStops(inserted)[1],['37%','55869F','100']);
    const handle = inserted.gradient.handles.find(h=>h.at==='37%');
    assert(handle);
    const from = center(handle.box);
    await b.drag(from,[railPoint(inserted.gradient.rail,.6)[0],from[1]]);
    const dragged = await at('rail-dragged');
    assert.deepEqual(stageStops(dragged)[1],['60%','55869F','100']);
    assert(delta(dragged.paint,inserted.paint)>20);
    await undo();
    const railUndo = await at('rail-undo');
    if (stageStops(railUndo)?.length===3) {
      assert.equal(stageStops(railUndo)[1][0],'37%');
      await undo();
      const restored = await at('rail-insertion-undo');
      originalStops(restored);
      samePaint(restored);
    } else {
      originalStops(railUndo);
      samePaint(railUndo);
    }

    await click((await ensureEditor()).add);
    const plus = await at('plus-added');
    assert.equal(stageStops(plus).length,3);
    await undo();
    const plusUndo = await at('plus-undo');
    originalStops(plusUndo);
    samePaint(plusUndo);

    await replace(0,1,'123ABC');
    await esc();
    const draftEscape = await at('draft-escape');
    assert(!draftEscape.gradient&&draftEscape.entry);
    samePaint(draftEscape);
    await ensureEditor();
    const draftRestored = await at('draft-restored');
    originalStops(draftRestored);
    await click(draftRestored.name);
    const outsideName = await at('outside-name');
    assert(!outsideName.gradient&&outsideName.active.value==='Path');

    await click((await ensureEditor()).rows[0].swatch);
    await wait(s=>s.stopColor,'nested stop color picker');
    await at('stop-color-picker',{paint:false});
    await esc();
    const nestedEscape = await at('stop-color-escape');
    assert(!nestedEscape.stopColor&&nestedEscape.gradient);
    originalStops(nestedEscape);
    samePaint(nestedEscape);
    assert(await b.js(guest));
    await done();
  });
}
