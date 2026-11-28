#!/usr/bin/env node
// R52. Join browser capture and download receipts to independent Skia files.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {screenPng} from './replay-editor-pixels.mjs';
import {corners,strokePixels} from './replay-stroke-geometry-pixels.mjs';

const [,,baseDir,webDir,deckDir,skiaDir,desktopDir]=process.argv;
assert.ok(desktopDir,'Usage: node tools/compare-stroke-file-outputs.mjs BASE WEB DECK SKIA DESKTOP');
const read=dir=>readFileSync(join(dir,'canvas.ndjson'),'utf8').trim().split('\n').map(JSON.parse);
const [baseline,canvas,deck]=[baseDir,webDir,deckDir].map(read);
const ids=['miter','round','bevel'];
const l1=(a,b)=>a.reduce((sum,v,i)=>sum+Math.abs(v-b[i]),0);
const coverage=(v,k)=>ids.map(id=>v.fileOutputs.pages[id][k].join.sum);
const stage=s=>ids.map(id=>s[id].primary.sum);

const metrics=baseline.map(old=>{
  const {width,height,dpr}=old;
  const matching=r=>r.width===width&&r.height===height&&r.dpr===dpr;
  const cur=canvas.find(matching),slide=deck.find(matching);
  assert.ok(cur&&slide,'same viewport and device scale');
  const native=JSON.parse(readFileSync(join(skiaDir,`${width}-${dpr}x.json`)));
  assert.deepEqual(old.env,cur.env);
  assert.deepEqual(cur.env,slide.env);
  assert.deepEqual(native.view,[width,height]);
  assert.equal(native.dpr,dpr);
  for(const id of ids){
    assert.deepEqual(old.stages[id].primary.rows,cur.stages[id].primary.rows,'R50 edit pixels');
    assert.deepEqual(old.stages[id].legacy.rows,cur.stages[id].legacy.rows,'unset Join pixels');
  }
  assert.ok(cur.fileOutputs.local.checkedExactBaseline&&slide.fileOutputs.local.checkedExactBaseline);
  for(const item of [old,cur,slide])assert.ok(item.checks.file.cleanReopen);
  assert.ok(native.playDeck.escapeRestoredSelectedBoard);
  const p=corners(42,58);
  const desktop=ids.map(id=>strokePixels(screenPng(readFileSync(join(desktopDir,`file-${id}-${dpr}x.png`))),dpr,p.box,p.points));
  const outputVsSkiaCanvas=desktop.map((data,i)=>l1(data.rows.flat(),native[ids[i]].primary));
  if(dpr===2)assert.deepEqual(outputVsSkiaCanvas,[0,0,0],'aligned PNG and native viewport corners');
  return {width,height,dpr,cornerOrder:ids,
    baseline:{edit:stage(old.stages),filePng:coverage(old,'png'),fileSvg:coverage(old,'svg'),playCanvas:coverage(old,'play')},
    web:{edit:stage(cur.stages),filePng:coverage(cur,'png'),fileSvg:coverage(cur,'svg'),
      playCanvas:coverage(cur,'play'),playDeckAt100:coverage(slide,'play'),
      filePngVsCanvasKitL1:ids.map(id=>cur.fileOutputs.pages[id].png.aaL1ToCanvas??null)},
    native:{edit:ids.map(id=>native[id].sum),filePng:desktop.map(data=>data.sum),
      playCanvas:ids.map(id=>native.playCanvas[id].sum),playDeckBevelAt100:native.playDeck.bevel.sum,
      filePngVsSkiaCanvasL1:outputVsSkiaCanvas},
    editPixelsAndUnsetJoinExact:true,selectedPngAndSvgExact:true};
});
assert.equal(metrics.length,4,'two widths at two device scales');
console.log(JSON.stringify(metrics,null,2));
