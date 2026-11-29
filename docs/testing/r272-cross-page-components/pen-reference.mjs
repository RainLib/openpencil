// Observe the same Pen component card before and after switching pages.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const out = resolve(process.argv[2] ?? 'target/pen-alignment-workspace/r272-reference');
const report = {source:'https://app.pen.dev/', viewport:[1298,1029,2]};
await mkdir(out, {recursive:true});
const locate = (selector, match, hit = true) => `(() => {
  for(const e of document.querySelectorAll(${JSON.stringify(selector)})) {
    const b=e.getBoundingClientRect();
    if (b.width>0&&b.height>0&&b.x>=0&&b.right<=innerWidth&&(${match})&&
        (!${hit}||e.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)))) {
      return [b.x+b.width/2,b.y+b.height/2];
    }
  }
  return null;
})()`;
const aria = value => locate('button', `e.ariaLabel===${JSON.stringify(value)}`);
const label = value => locate('button', `e.textContent.trim()===${JSON.stringify(value)}`);
const hasCard = locate('img', `e.alt==='Variants'&&e.complete&&e.naturalWidth>0`, false);
const layerList = `[...document.querySelectorAll('[role=treeitem]')].filter(e=>e.getBoundingClientRect().width>0).map(e=>e.innerText.trim())`;
const digest = value => createHash('sha256').update(value).digest('hex');

await withChrome(async b => {
  const click = async (locator, name) => b.click(await until(()=>b.js(locator), name, 8000));
  const screenshot = async name => {
    await b.stable();
    await writeFile(join(out, name+'.png'), Buffer.from(await b.shot(), 'base64'));
  };
  const thumb = () => b.js(`(async()=>{
    const image=[...document.querySelectorAll('img')].find(e=>e.alt==='Variants'&&e.complete&&e.naturalWidth);
    const bounds=image.getBoundingClientRect();
    const canvas=document.createElement('canvas');
    canvas.width=image.naturalWidth; canvas.height=image.naturalHeight;
    canvas.getContext('2d').drawImage(image,0,0);
    return {png:canvas.toDataURL(), box:[bounds.x,bounds.y,bounds.width,bounds.height], pixels:[canvas.width,canvas.height]};
  })()`);
  const components = async () => {
    await click(aria('Components'), 'Components tab');
    await until(()=>b.js(hasCard), 'rendered variant card', 14000);
    const {png,...meta} = await thumb();
    return {...meta, previewSha256:digest(Buffer.from(png.split(',')[1],'base64'))};
  };

  await b.size(...report.viewport);
  await b.cdp('Page.navigate',{url:report.source});
  await until(()=>b.js(`document.body?.innerText.includes('Sign In')&&!!document.querySelector('canvas')`), 'signed-out reference canvas', 25000);
  await click(aria('Frame'), 'Frame tool');
  await b.drag([428,355],[565,427]);
  await click(label('Create Component'), 'mark source component');
  await click(label('Create Variants'), 'create variant members');
  if (!await b.js(aria('Layers'))) {
    await click(aria('Sidebar'), 'open sidebar');
    await delay(360);
  }
  report.onSource = await components();
  await screenshot('pen-source-card');
  await click(aria('Layers'), 'Layers tab');
  report.sourceLayers = await until(async()=>{const v=await b.js(layerList);return v.includes('Variants')&&v;}, 'source layers');
  await screenshot('pen-source-layers');
  report.pageControls = await b.js(`(() => [...document.querySelectorAll('button,[role=tab]')].map(e=>{
    const r=e.getBoundingClientRect(); return {name:e.ariaLabel||e.title||e.innerText,box:[r.x,r.y,r.width,r.height],role:e.getAttribute('role')};
  }).filter(e=>e.box[0]>=0&&e.box[0]<386&&e.box[2]>0))()`);
  await writeFile(join(out,'reference.json'), JSON.stringify(report,null,2)+'\n');
  const add = locate('button', `e.getBoundingClientRect().x<386&&/(new|add|create) page/.test((e.ariaLabel||e.title||'').toLowerCase())`);
  await click(add, 'Add page');
  report.afterAddLayers = await b.js(layerList);
  await screenshot('pen-after-add');
  const second = locate('button,[role=tab],[role=option]', `e.textContent.trim()==='Page 2'`);
  const secondPoint = await b.js(second);
  if (secondPoint) await b.click(secondPoint);
  report.destinationLayers = await until(async()=>{
    const rows=await b.js(layerList); return !rows.includes('Variants')&&{rows};
  },'destination has no authored layers');
  report.onDestination = await components();
  await screenshot('pen-other-page-card');
  assert.equal(report.onDestination.previewSha256,report.onSource.previewSha256,'the thumbnail pixels are unchanged across pages');
  report.createHint = await b.js(`(() => {
    const text='Select an element to create a component.';
    const e=[...document.querySelectorAll('p,div,span')].find(e=>e.textContent.trim()===text&&e.children.length===0);
    if(!e)return null;
    const b=e.getBoundingClientRect(), s=getComputedStyle(e);
    return {text,box:[b.x,b.y,b.width,b.height],fontSize:s.fontSize,color:s.color};
  })()`);
  assert.ok(report.createHint);
  assert.equal(report.onDestination.box[1]-report.onSource.box[1],27.5);
  await click(hasCard, 'insert the off-page variant');
  await screenshot('pen-other-page-inserted');
  await click(aria('Layers'), 'destination layer tree');
  report.insertedLayers = await until(async()=>{const v=await b.js(layerList);return v.includes('Frame 1')&&v;}, 'linked member on Page 2');
  assert.deepEqual(report.insertedLayers,['Frame 1']);
  await writeFile(join(out,'reference.json'), JSON.stringify(report,null,2)+'\n');
});
console.log(JSON.stringify(report));
