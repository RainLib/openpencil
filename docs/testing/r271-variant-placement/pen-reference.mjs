// Probe placement of an authored variant set in a fresh signed-out Pen tab.
import assert from 'node:assert/strict';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const out = resolve(process.argv[2] ?? 'target/pen-alignment-workspace/r271-reference');
await mkdir(out, {recursive:true});
const report = {viewport:[1298,1029,2], source:'https://app.pen.dev/'};
const center = ([x,y,w,h]) => [x+w/2,y+h/2];
const find = (query, pred, requireHit = true) => `(() => {
  for (const e of document.querySelectorAll(${JSON.stringify(query)})) {
    const r = e.getBoundingClientRect();
    if (r.width>0&&r.height>0&&r.x>=0&&r.y>=0&&r.right<=innerWidth&&(${pred})) {
      if (${requireHit}&&!e.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))) continue;
      return [r.x,r.y,r.width,r.height];
    }
  }
  return null;
})()`;
const name = n => find('button', `e.getAttribute('aria-label')===${JSON.stringify(n)}`);
const label = n => find('button', `e.textContent.trim()===${JSON.stringify(n)}`);
const readInspect = `(() => {
  const rows = [...document.querySelectorAll('button,[role=combobox]')].filter(e=>{
    const r=e.getBoundingClientRect(); return r.x>1050&&r.y>53&&r.y<280&&r.width>0;
  });
  return rows.map(e=>({name:e.textContent.trim(),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),title:e.title||null}))
    .filter(e=>e.name||e.label);
})()`;
const readLayers = `[...document.querySelectorAll('[role=treeitem]')].map(e=>({
  name:e.innerText.trim(),selected:e.getAttribute('aria-selected'),level:e.getAttribute('aria-level'),
  icon:e.querySelector('svg')?.getAttribute('class')?.split(' ').slice(0,2).join(' ')
}))`;

await withChrome(async b => {
  const click = async (q, title) => {
    const at = await until(()=>b.js(q),title,8000);
    await b.click(center(at));
    return at;
  };
  const shot = async file => {
    await b.stable();
    await writeFile(join(out,file+'.png'),Buffer.from(await b.shot(),'base64'));
  };
  await b.size(...report.viewport);
  await b.cdp('Page.navigate',{url:report.source});
  await until(()=>b.js(`document.body?.innerText.includes('Sign In')&&!!document.querySelector('canvas')`),
    'fresh signed-out Pen and canvas',25000);
  await click(name('Frame'),'draw frame');
  await b.drag([398,356],[540,423]);
  await click(label('Create Component'),'mark source');
  await click(label('Create Variants'),'create two-source set');
  report.afterCreate = await until(async()=>{
    const rows=await b.js(readInspect);
    return rows.some(row=>row.label==='variant'&&row.name==='Frame 1-2')&&rows;
  },'the newly created member is selected',9000);
  await shot('pen-created-member');
  if (!await b.js(name('Components'))) {
    await click(name('Sidebar'),'show sidebar');
    await delay(350);
  }
  const showComponents = async () => {
    await click(name('Components'),'show component cards');
    await until(()=>b.js(`Array.from(document.querySelectorAll('input')).some(e=>e.placeholder.startsWith('Search components'))`),
      'Components search is visible',8000);
  };
  const showLayers = async () => {
    await click(name('Layers'),'show layers');
    await b.stable();
    return until(async() => {
      const items = await b.js(readLayers);
      return items.some(row=>row.name==='Variants')&&items;
    },'variant group in the layer tree');
  };
  report.beforeComponents = await showLayers();
  await showComponents();
  await shot('pen-panel-at-open');
  const card = await until(()=>b.js(find('img[alt="Variants"]','true',false)),'single Variants preview',9000);
  report.cards = await b.js(`[...document.querySelectorAll('img')].filter(e=>e.alt&&e.getBoundingClientRect().width>100&&e.getBoundingClientRect().x<380).map(e=>e.alt)`);
  assert.deepEqual(report.cards,['Variants']);
  report.cardBounds = card;
  report.surface = await b.js(`(() => {
    const measure = e => { const r = e.getBoundingClientRect(), s = getComputedStyle(e);
      return {box:[r.x,r.y,r.width,r.height],background:s.backgroundColor,color:s.color,radius:s.borderRadius,disabled:e.disabled??null}; };
    const search = [...document.querySelectorAll('input')].find(e=>e.placeholder.startsWith('Search components'));
    const create = [...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Create Component'&&e.getBoundingClientRect().x<380);
    return {search:measure(search),create:measure(create)};
  })()`);
  await shot('pen-card');

  await b.click(center(card));
  await delay(350);
  report.afterClick = await b.js(readInspect);
  await shot('pen-card-after-click');
  report.clickedLayers = await showLayers();
  assert.equal(report.clickedLayers.length,report.beforeComponents.length+1);
  assert.equal(report.clickedLayers[0].name,'Frame 1');
  assert.equal(report.clickedLayers[0].selected,'false');
  assert.equal(report.clickedLayers.at(-1).selected,'true');
  await b.click([830,369]);
  await b.stable();
  report.instanceInspector = await b.js(readInspect);
  assert.ok(report.instanceInspector.some(row=>row.label==='Go to component'));
  assert.ok(report.instanceInspector.some(row=>row.label==='Detach Instance'));
  assert.ok(report.instanceInspector.some(row=>row.label==='variant'&&row.name==='Frame 1'));
  report.instanceLayers = await b.js(readLayers);
  assert.equal(report.instanceLayers[0].selected,'true');
  await shot('pen-inserted-instance');
  await showComponents();

  // If Chromium starts an HTML drag from the thumbnail, forward its real
  // intercepted drag payload rather than synthesizing a transfer object.
  const drags = [];
  const off = b.listen('Input.dragIntercepted',e=>drags.push(e.data));
  await b.cdp('Input.setInterceptDrags',{enabled:true});
  const from = center(card), drop = [850,600];
  await b.move(from);
  await b.down(from);
  await b.move([from[0]+16,from[1]+8],{buttons:1});
  await b.move([from[0]+40,from[1]+25],{buttons:1});
  await b.stable();
  if (drags.length) {
    const data = drags[0];
    report.dragMimeTypes = data.items.map(item=>item.mimeType);
    for (const type of ['dragEnter','dragOver','drop']) {
      await b.cdp('Input.dispatchDragEvent',{type,x:drop[0],y:drop[1],data});
    }
  } else {
    await b.move([500,550],{buttons:1});
    await b.move(drop,{buttons:1});
  }
  await b.up(drop);
  off();
  await delay(350);
  report.afterDrop = await b.js(readInspect);
  await shot('pen-card-after-drop');
  report.layers = await showLayers();
  report.additionalRootsAfterDrag = report.layers.filter(item=>item.level==='1').length
    - report.instanceLayers.filter(item=>item.level==='1').length;
  await shot('pen-result-layers');
});
await writeFile(join(out,'reference.json'),JSON.stringify(report,null,2)+'\n');
console.log(JSON.stringify(report));
