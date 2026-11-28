#!/usr/bin/env node
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {join} from 'node:path';
import {draft} from './matrix.mjs';
import {launchPredictions,returnPrediction,returnResiduals} from './models.mjs';

const root=process.argv[2];
assert(root,'Usage: node analyze.mjs /unpacked-traces');
const read=async (...parts)=>JSON.parse(await readFile(join(root,...parts),'utf8'));
const n=(value,places=3)=>Number(value.toFixed(places));
const position=p=>Object.fromEntries(Object.entries(p).map(([k,v])=>[k,v.map(x=>n(x,2))]));
const pct=(values,q)=>values.length?values.slice().sort((a,b)=>a-b)[Math.ceil(values.length*q)-1]:null;
const lanes=(await readdir(root,{withFileTypes:true})).filter(e=>e.isDirectory()).map(e=>e.name).sort();
const reference=[],browser=[];
for(const lane of lanes) {
  if(!/^(pen-|control-|sweep-|pair-base-|pair-fixed-|reduce-|saved-|reopen-|compat-)/.test(lane))continue;
  const done=await read(lane,'complete.json');
  const [name,width]=lane.split('-').slice(-2);
  const baseline=lane.startsWith('pair-base-');
  const pen=/^(pen|control|sweep)-/.test(lane);
  for(const key of done.cases) {
    const a=await read(lane,`${key}.json`), measured=a.pose.source!=='wheel projection';
    const rank=pen?a.before.ranking:a.ranks;
    const {winner,stripMargin}=launchPredictions(rank,a.before.mask.left,done.view,draft(name).order,a.case.last);
    const fit=returnPrediction(rank,a.before.mask.left,done.view,a.case.zoom);
    const residuals=returnResiduals(a.after,fit,done.view);
    const row={
      lane,key,source:a.pose.source,route:a.case.route,prior:a.case.last,zoom:a.case.zoom,
      cameraPan:a.pose.chosen,shown:a.shown,selected:pen?a.after.fields[0]:a.edited,focus:a.after.focus,
      beforePlates:Object.keys(a.before.plates),winningModels:winner,stripMargin:n(stripMargin),
      returnZoom:a.after.zoom,returnModelZoom:n(fit.zoom),returnModelShowsBoard:fit.editable(a.shown),
      returnModelBounds:position(fit.projected),returnPlates:a.after.plates,residuals,
    };
    if(pen) {
      assert.deepEqual(a.before.selected,[],`${lane}/${key} selection must be empty`);
      assert.equal(row.selected,`R48 ${row.shown}`);
      reference.push(row);
    } else {
      if(measured)assert.equal(row.shown,winner[baseline?'fullCenter':'strip'],`${lane}/${key}`);
      Object.assign(row,{returnEdited:a.edited,entry:a.entry,exit:a.exit});
      browser.push(row);
    }
  }
}

const certified=reference.filter(r=>r.source!=='wheel projection');
assert.equal(reference.length,76,'replay all three public collections at both widths for both drafts');
assert.equal(certified.length,66);
const launch=Object.fromEntries(Object.keys(certified[0].winningModels).map(model=>[
  model,certified.filter(r=>r.winningModels[model]===r.shown).length
]));
const exact=certified.filter(r=>r.source==='pixel-axes');
const errors=exact.flatMap(r=>r.residuals.map(p=>({...p,lane:r.lane,key:r.key})));
const absErrors=errors.map(r=>Math.abs(r.residual));
const zoomMatches=certified.filter(r=>Math.abs(r.returnZoom-r.returnModelZoom)<=0.006).length;
const obscured=certified.filter(r=>!r.returnPlates[r.shown]).length;
const film=[];
if(lanes.includes('r15-play')) {
  for(const rep of [1,2,3])for(const phase of ['a-replay','a-to-b','b-settled','b-to-a','closed-idle']) {
    const {trace,tail}=await read('r15-play',`trial-${rep}`,`${phase}.json`);
    const t=trace.submits.map(f=>f.raf?.time);
    assert(t.every(x=>x!==undefined));
    assert.equal(t.length,new Set(t).size);
    const firstSoloB=phase==='a-to-b'?trace.submits.concat(tail?.submits??[]).find(f=>
      f.shader.some(s=>s.screen==='B') && !f.shader.some(s=>s.screen==='A')):null;
    const input=trace.events.find(e=>e.trusted&&e.type==='mousedown');
    film.push({rep,phase,submits:t.length,observerRaf:trace.raf.length,
      submitSpanMs:t.length?n(trace.submits.at(-1).end-trace.submits[0].end):null,
      firstSoloBFromPressMs:firstSoloB&&input?n(firstSoloB.end-input.entry):null});
  }
}

const references={count:reference.length,certified:certified.length,launch,zoomMatches,selectedOffscreen:obscured,
  returnEdges:{count:errors.length,absMedian:n(pct(absErrors,.5)),absP95:n(pct(absErrors,.95)),
    absMax:n(Math.max(...absErrors)),flagged:errors.filter(r=>Math.abs(r.residual)>3)},cases:reference};

async function compact() {
  const slug=lane=>lane.split('-').slice(-2).join('-');
  const id=r=>`${slug(r.lane)}/${r.key}`;
  const referenceById=new Map(certified.map(r=>[id(r),r]));
  const counts=values=>Object.fromEntries([...new Set(values)].map(v=>[v,values.filter(x=>x===v).length]));
  const metrics=Object.fromEntries(['pair-base','pair-fixed','reduce','saved','reopen','compat'].map(name=>{
    const rows=browser.filter(r=>r.lane.startsWith(name+'-'));
    const measured=rows.filter(r=>r.source!=='wheel projection');
    const paired=measured.filter(r=>referenceById.has(id(r)));
    return [name,{trials:rows.length,measuredPoses:measured.length,pairedReference:paired.length,
      agreesWithReference:paired.filter(r=>r.shown===referenceById.get(id(r)).shown).length,
      deliveredEntrySubmits:counts(rows.map(r=>r.entry.submits)),
      deliveredExitSubmits:counts(rows.map(r=>r.exit.submits))}];
  }));
  const base=browser.filter(r=>r.lane.startsWith('pair-base-'));
  const fixed=new Map(browser.filter(r=>r.lane.startsWith('pair-fixed-')).map(r=>[id(r),r]));
  assert.equal(base.length,40);assert.equal(fixed.size,base.length);
  const paired=base.map(a=>[a,fixed.get(id(a))]);
  const precise=paired.filter(([a,b])=>a.source==='pixel-axes'&&b.source==='pixel-axes');
  const diffs=precise.flatMap(([a,b])=>a.cameraPan.map((p,i)=>Math.abs(p-b.cameraPan[i])));
  const launchDifferences=paired.filter(([a,b])=>a.shown!==b.shown).map(([a,b])=>({
    case:a.key,draft:slug(a.lane),baseline:a.shown,candidate:b.shown,
  }));
  const pass=/test result: ok\. (\d+) passed; \d+ failed; (\d+) ignored/g;
  const results=file=>readFile(join(root,file),'utf8').then(body=>[...body.matchAll(pass)]);
  const libraries=await results('libraries.log'), native=await results('native.log');
  assert.equal(libraries.length,5);assert.equal(native.length,5);
  const tests=Object.fromEntries(['editorCore','editorUI','nativeHost','webHost','previewCore']
    .map((name,i)=>[name,Number(libraries[i][1])]));
  tests.ignored=libraries.reduce((acc,m)=>acc+Number(m[2]),0);
  tests.nativeDeckIntegration=native.reduce((acc,m)=>acc+Number(m[1]),0);
  const {cases,...publicReference}=references;
  return {releaseCandidate:await read('provenance-match.json'),publicReference,browser:metrics,
    matchedPixelPosePairs:precise.length,maxPairedCSSPanDifference:n(Math.max(...diffs)),launchDifferences,film,tests};
}

const output=process.argv.includes('--summary')?await compact():{references,browser,film};
console.log(JSON.stringify(output,null,2));
