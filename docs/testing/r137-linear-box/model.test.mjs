import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { canonical, frame, hashFile, here, json, makeFixture, raster, sampledRgb, specs, validateReference } from './model.mjs';

test('R135 angles recover both grip positions while box-space paint rejects physical projection',validateReference);

test('the canonical verifier detects dropped, clamped and float32-rounded geometry',()=>{
  // Unit input only. No candidate file is created from this synthetic
  // document. Positive browser tests must come through the real chooser.
  const doc=makeFixture(false);
  const author=(key)=>doc.pages[0].children[0].children.find(n=>n.id==='r137-'+key).fill[0];
  for(const s of specs) author(s.key).boxGeometry=structuredClone(s.boxGeometry);
  canonical(doc,'box');
  const fill=author('start'), exact=fill.angle;
  fill.angle=Math.fround(exact);
  assert.throws(()=>canonical(doc,'box'),/start.*118\.610/);
  fill.angle=exact;
  const centerY=fill.boxGeometry.center[1];
  fill.boxGeometry.center[1]=0;
  assert.throws(()=>canonical(doc,'box'),/normalized center/);
  fill.boxGeometry.center[1]=centerY;
  const length=fill.boxGeometry.length;
  fill.boxGeometry.length=1;
  assert.throws(()=>canonical(doc,'box'),/normalized length/);
  fill.boxGeometry.length=length;
  delete fill.boxGeometry;
  assert.throws(()=>canonical(doc,'box'),/normalized center/);
  canonical(makeFixture(false),'legacy');
});

test('the committed native raster and browser screenshot agree with frozen legacy receipts',async()=>{
  const record=await json(here('control.json'));
  const png=here('frozen-skia-frame.png'), web=here('frozen-browser-start.png');
  const image=await readFile(png).then(b=>screenPng(b.toString('base64')));
  assert.deepEqual([image.width,image.height],[frame.width*2,frame.height*2]);
  assert.equal(await hashFile(png),record.native.narrow.pngSha256);
  assert.equal(await hashFile(web),record.browser.narrow.startSelectedPngSha256);
  const browser=await readFile(web).then(b=>screenPng(b.toString('base64')));
  const origin=record.browser.narrow.legacy.find(s=>s.id==='opened').originDevice;
  const start=specs.find(s=>s.key==='start');
  // That browser screenshot selects Start. Its dimension badges can cover
  // adjacent Paths, which were individually sampled in their own frames.
  assert.deepEqual(sampledRgb(raster(browser,origin,2,'legacy',[start])).start,record.browser.narrow.legacyRgb.start);
  assert.deepEqual(sampledRgb(raster(image,[0,0],2,'legacy')),record.native.narrow.legacyRgb);
});
