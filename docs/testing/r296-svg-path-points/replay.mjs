// Open the real packaged CanvasKit editor on a private loopback server.
// Locate the artwork and controls from pixels, then use trusted input.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {waitFor, withEditor} from './replay-host.mjs';
import {withDaemon, get} from '../r60-slides-rail/harness.mjs';

const [bundle, output] = process.argv.slice(2);
assert(bundle && output, 'Usage: node replay.mjs /staged/web-package /new-output');
const out = resolve(output);
await mkdir(out);
const original = (await readFile(new URL(
  '../../../crates/op-editor-core/tests/fixtures/rainlib_logo_path.d', import.meta.url), 'utf8')).trim();
const fixture = join(out, 'fixture.op'), saved = join(out, 'saved.op');
await writeFile(fixture, JSON.stringify({
  version:'1.0.0', formatVersion:'1.2', children:[
    {type:'frame', id:'board', name:'RainLib SVG witness', x:0, y:0, width:480, height:510,
      layout:'none', fill:[{type:'solid', color:'#ffffff'}], children:[
        {type:'frame', id:'svg', name:'img', layout:'none', x:92, y:50,
          width:310, height:410, children:[
            {type:'path', id:'r296-logo', name:'Path', x:36, y:35, width:234.22, height:325.06,
              closed:true, fillRule:'evenodd', fill:[{type:'solid', color:'#373832'}], d:original},
          ]},
      ]},
  ]}));

function logo(doc) {
  const pending = [...(doc.pages?.[0]?.children ?? doc.children ?? [])];
  while (pending.length) {
    const item = pending.pop();
    if (item.id === 'r296-logo') return item;
    pending.push(...(item.children ?? []));
  }
  assert.fail('No Path in the managed document');
}

const report = {};
try {
  await withDaemon(bundle,false,(base,file)=>withEditor(base,out,async editor=>{
    const {b, click, find, modifier, shot, artwork, anchors} = editor;
    const current = async () => logo((await get(base,'/api/mcp/document')).document);
    assert.equal((await current()).d, original);
    await click('Path','treeitem');
    await b.move([10,80]);
    const before = await shot('01-selected');
    const {box,hit} = artwork(before);
    await b.click(hit);
    await b.click(hit,{clicks:2});
    await b.move([10,80]);
    const editing = await shot('02-anchors');
    const points = anchors(editing,box);
    assert(points.length >= 16, `expected a compound anchor overlay, found ${points.length}`);
    assert.equal((await current()).d, original, 'mode entry must not change artwork');
    const anchor = points.find(a=>points.every(b=>a===b||Math.hypot(a[0]-b[0],a[1]-b[1])>14));
    assert(anchor, 'an isolated user-visible anchor is draggable');
    const [x,y] = anchor;
    await b.drag([x,y],[x+15,y-13]);
    const edited = await waitFor(current,node=>node.d!==original,'drag updates SVG data');
    assert.equal(edited.fillRule,'evenodd');
    assert.equal((edited.d.match(/\bM\b/g) ?? []).length,5);
    await b.move([10,80]);
    await shot('03-anchor-moved');
    await b.key('Escape');
    await b.key('z','KeyZ',modifier);
    await waitFor(current,node=>node.d===original,'undo restores exactly the original SVG');
    await b.key('z','KeyZ',modifier|8);
    await waitFor(current,node=>node.d===edited.d,'redo restores the edited SVG');
    const start = b.events.length;
    await click('43540');
    await click('Save','menuitem');
    const save = await waitFor(()=>b.events.slice(start),events=>events.some(e=>
      e.method==='Network.responseReceived'&&e.params.response.url===base+'/api/file/save'&&
      e.params.response.status===200),'Save returns 200');
    assert(save.length);
    const disk = await waitFor(async()=>JSON.parse(await readFile(file,'utf8')),
      doc=>logo(doc).d===edited.d,'saved design contains the actual edit');
    await writeFile(saved, JSON.stringify(disk,null,2)+'\n');
    assert(await find('Path','treeitem'));
    report.modeEntry = 'trusted double-click';
    report.visibleSeparatedAnchorMarkers = points.length;
    report.anchorDrag = {from:anchor, to:[x+15,y-13]};
    report.undoAndRedo = true;
    report.saved = true;
  }),fixture);

  await withDaemon(bundle,false,(base)=>withEditor(base,out,async ({b, click, shot, artwork, anchors})=>{
    const disk = JSON.parse(await readFile(saved,'utf8'));
    const snapshot = (await get(base,'/api/mcp/document')).document;
    assert.deepEqual(logo(snapshot),logo(disk));
    await click('Path','treeitem');
    await b.move([10,80]);
    const before = await shot('04-reopened');
    const {box} = artwork(before);
    await b.key('Enter');
    const editing = await shot('05-reopened-anchors');
    assert(anchors(editing,box).length>=16);
    report.coldOpenAndEnter = true;
  }),saved);
} catch (error) {
  report.error = String(error);
  throw error;
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
}
