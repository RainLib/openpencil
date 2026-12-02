// Produce a compact receipt without the downloaded programs or examples.
import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';

const [root,output]=process.argv.slice(2);
assert(root&&output,'AUDIT_ROOT OUTPUT_JSONL');
const read=async path=>JSON.parse(await readFile(join(root,path),'utf8'));
const assets=await read('assets-receipt.json');
const before=await read('baseline/native.json');
const after=await read('content/native.json');
const ckBefore=await read('baseline/canvaskit.json');
const ckAfter=await read('content/canvaskit.json');
assert(assets.rows.every(a=>a.status===200&&a.sha256));
assert.equal(assets.rows.length,177);
assert.equal(ckBefore.js,ckAfter.js);
assert.equal(ckBefore.wasm,ckAfter.wasm);
const paths=['fill','effect','editable'];
function counts(raw,ck){
  return {
    compilersAgree:Object.entries(raw.programs).every(([key,p])=>
      (p.stage==='skia accepted')===(ck.programs[key].stage==='CanvasKit accepted')),
    accepted:Object.values(raw.programs).filter(p=>p.stage==='skia accepted').length,
    cards:Object.fromEntries(paths.map(key=>[key,raw.cards.filter(c=>c[key].stage==='authored').length])),
  };
}
const initial=counts(before,ckBefore),candidate=counts(after,ckAfter);
assert(initial.compilersAgree&&candidate.compilersAgree);
assert.deepEqual(initial.cards,{fill:138,effect:138,editable:113});
assert.deepEqual(candidate.cards,{fill:167,effect:167,editable:139});
const gate=await readFile(join(root,'final-wasm.log'),'utf8');
assert(gate.includes('0 env.* imports')&&gate.includes('All Step 1b'));
const wasm=gate.match(/^([\da-f]{64}) {2}.*op_host_web_bg\.wasm$/m)?.[1];
assert(wasm);
let rows=[{kind:'audit',manifestHash:assets.manifestHash,sourceFiles:102,exampleFiles:75,tiles:375,
  before:initial,after:candidate,canvaskit:{js:ckAfter.js,wasm:ckAfter.wasm}}];
for(const [name,p] of Object.entries(after.programs)){
  rows.push({kind:'program',name,bytes:assets.rows.find(r=>r.name===name)?.bytes,
    sha256:assets.rows.find(r=>r.name===name)?.sha256,
    baseline:before.programs[name],current:p,canvasKit:ckAfter.programs[name]});
}
assert.equal(before.cards.length,375);
assert.equal(after.cards.length,375);
for(const c of after.cards){
  const prev=before.cards[c.index];
  assert.equal(prev.index,c.index);
  assert.equal(prev.source,c.source);
  const differences=Object.fromEntries(paths.filter(key=>prev[key].stage!==c[key].stage)
    .map(key=>[key,prev[key]]));
  rows.push({kind:'card',...c,...(Object.keys(differences).length?{previous:differences}:{})});
}
rows.push({kind:'release',wasm,gzipBytes:+gate.match(/gzip size (\d+) bytes/)[1],envImports:0});
const reference=await read('reference/wide-reference.json');
assert(!reference.failure&&reference.network.serviceOrProviderResponses===0);
rows.push({kind:'actualPen',...reference});
for(const lane of ['wide','compact']){
  const local=await read(`product/${lane}-receipt.json`);
  const cold=await read(`product/${lane}-cold/${lane}-receipt.json`);
  assert(!local.failure&&!cold.failure&&local.wasm===wasm&&cold.wasm===wasm);
  assert.equal(local.content.program,reference.source);
  assert.deepEqual(local.content.fill,[30,0]);
  assert.deepEqual(local.content.effect,[30,28]);
  assert(cold.cold.painted&&cold.cold.sourceRequests===0);
  rows.push({kind:'actualOpenPencil',lane,wasm,view:local.view,chrome:local.chrome,
    content:local.content,example:local.example,saveStatus:200,cold:cold.cold});
}
const native=await read('native-render/receipt.json');
assert.deepEqual(native.changed,[30,28]);
assert.equal(native.document,(await read('product/wide-receipt.json')).content.saved);
rows.push({kind:'nativeSkia',...native});
const regression=await read('regression-ascii/wide-receipt.json');
assert(regression.wasm===wasm&&!regression.failure);
rows.push({kind:'asciiRegression',wasm,checks:regression.checks});
const live=await read('live/preview.json');
assert(live.wasm===wasm&&live.unchangedDocument&&live.liveGallery&&live.heroStatus===206);
rows.push({kind:'preview',...live});
await writeFile(output,rows.map(row=>JSON.stringify(row)).join('\n')+'\n');
