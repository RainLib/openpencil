// Narrow reference tests for the stop opacity wire value and isolated drag.
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { center, delta, pathPoint } from '../r124-gradient-inspector/browser.mjs';
import { pen } from '../r124-gradient-inspector/pen.mjs';
import { until } from '../../../tools/replay-layer-tree-browser.mjs';

const [out, lane='both'] = process.argv.slice(2);
assert(out && ['both','wide','narrow'].includes(lane));

async function observe({b, read, at, mod, enter, esc, wait, click, replace, ensureEditor, pickPath, undo,
  receipt, original, samePaint, originalStops, stageStops}) {
  // Real Copy is confined to this disposable page, not the OS clipboard.
  await b.js(`(() => {
    window.r131Copies = [];
    Object.defineProperty(navigator, 'clipboard', { configurable:true, value:{
      async write(items) {
        for (const item of items) if (item.types.includes('text/html'))
          r131Copies.push(await (await item.getType('text/html')).text());
      },
      async writeText() {},
    }});
  })()`);

  await replace(0,2,'50');
  samePaint(await at('opacity-uncommitted'));
  await enter();
  await ensureEditor();
  const tinted = await at('opacity-committed');
  assert.equal(Number(stageStops(tinted)[0][2]),50);
  assert(delta(tinted.paint,original.paint)>20,'50% alters the authored Path interior');
  await esc();
  await wait(s=>!s.gradient,'closed Gradient editor before Copy');
  await b.key('c','KeyC',mod);
  if (!await b.js('r131Copies.length')) {
    await b.click(pathPoint(receipt.artworkOrigin,[55,106]),{button:'right',modifiers:mod});
    const copy = await until(()=>b.js(`(() => {
      const e=[...document.querySelectorAll('[role=menuitem]')].find(v=>/^Copy(?:\\s+[⌘⌃].+)?$/.test(v.innerText.trim()));
      if(!e)return null;const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];
    })()`),'real Copy menu entry');
    await click(copy);
  }
  const html = await until(()=>b.js('r131Copies.at(-1)'),'actual rich clipboard fragment');
  const encoded = html.match(/data-pen-node-clipboard="([A-Za-z0-9+/=]+)"/);
  assert(encoded,'Pen node carrier');
  const { remoteData } = JSON.parse(Buffer.from(encoded[1],'base64').toString('utf8'));
  const find = nodes => nodes.flatMap(n => [n, ...find(n.children ?? [])]);
  const copied = find(remoteData.nodes).find(n => n.type==='path' && Array.isArray(n.fill?.colors ?? n.fill?.stops))
    ?? find(remoteData.nodes).find(n => n.type==='path');
  assert(copied,'clipboard contains the authored gradient Path');
  receipt.opacity = { valueBefore:stageStops(original)[0][2], valueAfter:stageStops(tinted)[0][2],
    firstHueBefore:stageStops(original)[0][1], firstHueAfter:stageStops(tinted)[0][1], wire:copied.fill };

  await undo();
  await ensureEditor();
  const restored = await at('opacity-single-undo');
  originalStops(restored); samePaint(restored);

  await click((await ensureEditor()).rows[0].swatch);
  await wait(s=>s.stopColor,'nested picker');
  await at('nested-picker',{paint:false});
  receipt.nestedColorControls = await b.js(`(() => {
    const dialog=[...document.querySelectorAll('[role=dialog][data-state=open]')].find(d=>
      ![...d.querySelectorAll('input')].some(n=>/%$/.test(n.value))&&d.querySelector('[role=combobox]'));
    if (!dialog) return null;
    const buttons=[...dialog.querySelectorAll('button')].map(e=>e.getAttribute('aria-label')||e.title||e.innerText.trim()).filter(Boolean);
    const fields=[...dialog.querySelectorAll('input')].map(e=>[e.getAttribute('aria-label'),e.value]);
    return {buttons,fields};
  })()`);
  await esc();
  assert((await read()).gradient,'nested Escape leaves Gradient editor open');

  const ed = await ensureEditor();
  const end = ed.handles.find(h=>h.at==='100%');
  assert(end);
  const [x,,,h] = ed.rail;
  const from = center(end.box);
  const to = [x+ed.rail[2]*.72,from[1]];
  await b.drag(from,to);
  const moved = await at('isolated-stop-move');
  assert.equal(stageStops(moved).length,2);
  assert.notEqual(stageStops(moved)[1][0],'100%');
  assert(delta(moved.paint,original.paint)>15);
  await undo();
  const firstUndoFrame = await at('isolated-stop-single-undo');
  const editorStayedOpen = !!firstUndoFrame.gradient;
  const entryStayedVisible = !!firstUndoFrame.entry;
  const blankAfterUndo = firstUndoFrame.paint.every(p=>delta([p],[[24,24,27]])<=1);
  receipt.isolatedDrag = { from, to, railHeight:h, after:stageStops(moved),
    firstUndoPaint:firstUndoFrame.paint, blankAfterUndo, editorStayedOpen, entryStayedVisible };
  if (blankAfterUndo) {
    // Do not try to select a node Undo removed. A single Redo reveals
    // whether the previous import snapshot also retained the drag value.
    await b.key('Z','KeyZ',mod|8);
    const redone = await at('isolated-stop-redo-import');
    const redonePaint = delta(redone.paint,firstUndoFrame.paint)>30;
    receipt.isolatedDrag.redoPixelDelta=delta(redone.paint,firstUndoFrame.paint);
    if (!redonePaint) return;
  }
  if (!(await read()).entry) {
    await pickPath();
    const picked = await wait(s=>s.name&&s,'real Path selected after Undo or Redo');
    if (!picked.entry && picked.inspectorExpand) await click(picked.inspectorExpand);
    await wait(s=>s.entry,'restored Gradient entry after selecting the Path');
  }
  await ensureEditor();
  const recovered = await at('isolated-stop-recovered');
  if (!blankAfterUndo) { originalStops(recovered); samePaint(recovered); }
  Object.assign(receipt.isolatedDrag, {
    recovery:blankAfterUndo?'Redo then select':'Undo', recoveredStops:stageStops(recovered),
  });
}

for (const [name,width] of [['wide',1100],['narrow',760]]) {
  if (lane==='both'||lane===name) {
    await pen(join(out,name),[width,760,2],observe);
    console.log(`R131 ${name}: opacity copy and isolated stop Undo measured`);
  }
}
