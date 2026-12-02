#!/usr/bin/env node
// Cross-check the independently built R56 baseline and actual paint receipts.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

const [,,baseDir,webDir,deckDir,skiaDir]=process.argv;
assert.ok(skiaDir,'node tools/compare-open-cap-receipts.mjs BASE WEB DECK SKIA');
const read=dir=>readFileSync(join(dir,'canvas.ndjson'),'utf8').trim().split('\n').map(JSON.parse);
const [baseline,web,deck]=[baseDir,webDir,deckDir].map(read);
const caps=['none','round','square'];
const routes=['edit','png','svg','play'];
const end=p=>[p.extension,p.corner];
const checks={none:[0,0],round:[255,0],square:[255,255]};
const exportStats=(row,route)=>caps.map(cap=>{
  const result=row.stages[cap][route];
  return Object.fromEntries(Object.entries(result.measured).map(([key,p])=>[
    key,p.map(v=>({probes:end(v.probes),sum:v.sum,partial:v.partial})),
  ]));
});

const metrics=baseline.map(before=>{
  const {width,height,dpr}=before;
  const same=row=>row.width===width&&row.height===height&&row.dpr===dpr;
  const after=web.find(same), slides=deck.find(same);
  assert.ok(after&&slides);assert.deepEqual(after.env,before.env);assert.deepEqual(slides.env,before.env);
  const native=JSON.parse(readFileSync(join(skiaDir,`${width}-${dpr}x.json`),'utf8'));
  assert.deepEqual(native.view,[width,height]);assert.equal(native.dpr,dpr);
  for(const cap of caps)for(const route of routes){
    const old=before.stages[cap][route],cur=after.stages[cap][route];
    for(const key of Object.keys(old.ignored))assert.equal(old.ignored[key].sha256,cur.ignored[key].sha256,
      `${width} DPR ${dpr} R56 ${route} ${key} unchanged`);
    for(const p of Object.values(cur.measured).flat())assert.deepEqual(end(p.probes),checks[cap]);
    for(const p of Object.values(slides.stages[cap][route].measured).flat())assert.deepEqual(end(p.probes),checks[cap]);
  }
  for(const row of [before,after,slides]){
    assert.deepEqual(row.undo.history,[false,true,false]);
    assert.deepEqual(row.undo.before,row.undo.restored);
    assert.deepEqual(row.undo.before,row.save.after);
    assert.equal(row.save.cap,'square');
  }
  assert.ok(after.local.exactBaseline&&slides.local.exactBaseline);
  assert.deepEqual(native.history,[0,1,0,1,0]);
  assert.ok(native.controlsExact&&native.saveOpenPixelsExact&&native.styleUndoPixelsExact);
  for(let i=0;i<caps.length;i++)for(const lane of [native.edit,native.canvasPlay]){
    for(const p of lane[i].probes)assert.deepEqual(p.slice(0,2),checks[caps[i]]);
  }
  for(const p of native.deckSquare.probes)assert.deepEqual(p.slice(0,2),checks.square);
  return {width,height,dpr,capOrder:caps,baseline:Object.fromEntries(routes.map(r=>[r,exportStats(before,r)])),
    web:Object.fromEntries([...routes.map(r=>[r,exportStats(after,r)]),['deckAt100',exportStats(slides,'play')]]),
    native,exclusionsEqualToBaseline:true,selectedExportsExact:true};
});
assert.equal(metrics.length,4);
console.log(JSON.stringify(metrics));
