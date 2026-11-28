#!/usr/bin/env node
// Keep numeric receipts in git, and the original clips/fonts in scratch.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const [penPath,metricsPath,baselinePath,replacedSha]=process.argv.slice(2);
assert(penPath&&metricsPath&&baselinePath,
  'Usage: node compact.mjs PEN_JSON BRIDGE_METRICS_JSON BASELINE_JSON [HASH_IF_PACKAGE_REPLACED]');
const [pen,metrics,baseline]=[penPath,metricsPath,baselinePath].map(f=>JSON.parse(readFileSync(f)));
assert.equal(pen.font.sha256,metrics.font.sha256);
assert.equal(metrics.active.sha256,baseline.font.sha256);
assert.equal(metrics.wasmSha256,baseline.wasmSha256);
assert(pen.environment.offline&&baseline.cases.length===40&&metrics.inMemoryBridgeSha256);
const finalWasmSha256=replacedSha??baseline.finalWasmSha256;
if(replacedSha){
  assert(/^[a-f\d]{64}$/.test(replacedSha)&&replacedSha!==baseline.wasmSha256);
  assert([undefined,replacedSha].includes(baseline.finalWasmSha256));
}else{
  assert.equal(finalWasmSha256,baseline.wasmSha256);
  assert.equal(baseline.saved?.length,13);
}

// These are visual transcriptions of the selected clips. Spaces owned by a
// line are asserted independently against the OpenPencil rendering receipt.
const clips={
  alignment16:{68:'alignme|nt',69:'alignmen|t',74:'alignmen|t',75:'alignment'},
  sentence16:{68:'Text for|alignme|nt',74:'Text for|alignmen|t',75:'Text for|alignment'},
  'fraction-band16':{67.99:'alignme|nt',68:'alignme|nt',68.01:'alignmen|t',68.05:'alignmen|t',
    73.99:'alignmen|t',74:'alignmen|t',74.01:'alignment'},
  x16:{65.4:'X alignm|ent',68:'X alignm|ent'},
  go16:{68:'Go align|ment'},
  'one-cluster16':{35:'Go|alig|nme|nt',38:'Go|align|men|t',39:'Go al|ignm|ent'},
  'go-edge16':{38:'Go|align|men|t',38.01:'Go al|ignm|ent'},
  'another-word16':{40:'Go|occu|patio|n',48:'Go oc|cupati|on',60:'Go occ|upation',69:'Go occu|pation',
    75:'Go|occupatio|n',80:'Go|occupatio|n',88:'Go|occupation'},
  hyphen16:{68:'re-align|ment',88:'re-|alignment'},
  spaced16:{72:'Studio|notes',94:'Studio|notes',94.01:'Studio notes'},
  alignment24:{103:'alignme|nt',103.01:'alignmen|t',104:'alignmen|t',111:'alignmen|t',111.01:'alignment',112:'alignment'},
  av16:{20:'A|V',20.01:'AV'},
  office16:{43:'offic|e',43.01:'office'},
  'alignment-tracked':{83:'alignmen|t',83.01:'alignment'},
};
const close=(a,b,tolerance=1/64)=>assert(Math.abs(a-b)<=tolerance,`${a} != ${b}`);
const samples=pen.cases.map(p=>{
  assert(p.auto.widthReadOnly&&p.auto.heightReadOnly&&p.auto.leading==='Auto');
  assert(p.trusted.some(e=>e.type==='beforeinput'&&e.data===p.text));
  const table=metrics.table.find(r=>r.id===p.id);
  const m=metrics.active.rows.find(r=>r.id===p.id);
  const shaped=m.paragraph.unrounded;
  const pitch=p.size===24?29:19;
  assert.equal(p.auto.width,Math.ceil(shaped.intrinsic),p.id+' fresh Auto width');
  assert.equal(p.auto.height,pitch,p.id+' fresh Auto line pitch');
  const autoCaret=p.caret?.stops.map(c=>c.x);
  if(autoCaret){
    assert.equal(p.caret.style.opticalSizing,'none');
    close(autoCaret.at(-1),shaped.longest);
  }
  const fixed=p.fixed.map(w=>{
    assert(w.actual===w.request&&!w.widthReadOnly&&w.heightReadOnly,p.id+' only W authored');
    assert(p.trusted.some(e=>e.type==='beforeinput'&&e.data===String(w.request)),p.id+' trusted W input');
    const diagnostic=shaped.wrap.find(r=>r.width===w.request);
    assert(diagnostic,p.id+' same probe width');
    assert.equal(w.height,diagnostic.snapped.lines.length*pitch,p.id+' snapped line pitch at W'+w.request);
    const lines=clips[p.id]?.[w.request]?.split('|');
    if(lines)assert.deepEqual(diagnostic.snapped.lines.map(t=>t.trimEnd()),lines,p.id+' raster at W'+w.request);
    if(w.caret)assert.equal(w.caret.inlineRect[2],Math.ceil(w.request),p.id+' visible edit box');
    return {w:w.actual,h:w.height,...(lines?{lines,shot:w.shot}:{}),
      ...(!Number.isInteger(w.actual)?{budget:diagnostic.snapped.width,raw:diagnostic.lines}:{}),
      ...(w.caret?{inlineWidth:w.caret.inlineRect[2],stops:w.caret.stops.map(s=>[s.offset,s.x,s.y])}:{})};
  });
  return {id:p.id,text:p.text,size:p.size,tracking:p.auto.tracking,auto:[p.auto.width,p.auto.height],ink:p.ink.bounds,
    ...(autoCaret?{caret:autoCaret,opticalSizing:p.caret.style.opticalSizing}:{}),
    hmtx:table.advance,liveAdvance:m.active,unhintedAdvance:m.skFont.noHint.advance,
    cssOpticalAuto:m.css[0].advance,cssOpsz14:m.css[1].advance,shapedAdvance:shaped.longest,fixed};
});
const header={font:pen.font,axes:metrics.font.axes,unitsPerEm:metrics.font.unitsPerEm,
  wasmSha256:baseline.wasmSha256,shippedBridgeSha256:metrics.bridgeSha256,
  testedSourceBridgeSha256:metrics.inMemoryBridgeSha256,environment:pen.environment,
  firstLoad:{inspector:[pen.firstLoad.width,pen.firstLoad.height],outlineTag:[137,19],clip:'first-load.png'}};
const cases=baseline.cases.map(c=>({id:c.id,w:c.request,
  ...(c.phase?{phase:c.phase}:{}),...(c.widthSource?{widthSource:c.widthSource}:{}),
  measure:c.measured,lines:c.rows.map(r=>r.text),shot:c.screenshot,
  trusted:c.trusted.filter(e=>e.type==='beforeinput').map(e=>e.data)}));
const head=JSON.stringify(header,null,2).slice(0,-2);
const lines=(rows,space)=>rows.map(r=>space+JSON.stringify(r)).join(',\n');
const rows=samples.map(({fixed,...s})=>{
  const start=JSON.stringify(s).slice(0,-1);
  return fixed.length?`    ${start},"fixed":[\n${lines(fixed,'      ')}\n    ]}`:`    ${start},"fixed":[]}`;
}).join(',\n');
const saved=baseline.saved?`,\n    "saved":[\n${lines(baseline.saved,'      ')}\n    ]`:'';
console.log(`${head},\n  "samples":[\n${rows}\n  ],\n  "baseline":{\n    "finalWasmSha256":"${finalWasmSha256}"${saved},\n    "cases":[\n${lines(cases,'      ')}\n    ]\n  }\n}`);
