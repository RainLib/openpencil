// Run the exact vendored browser compiler on the native audit's translated
// candidates. This checks compilation only; the editor replay paints pixels.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';

const [out]=process.argv.slice(2);
assert(out,'AUDIT_OUTPUT');
const home=dirname(fileURLToPath(new URL('../../../crates/op-host-web/assets/canvaskit/canvaskit.js',import.meta.url)));
const js=join(home,'canvaskit.js');
const binary=join(home,'canvaskit.wasm');
const native=JSON.parse(await readFile(join(out,'native.json'),'utf8'));
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const CK=await createRequire(import.meta.url)(js)({locateFile:name=>join(home,name)});
const programs={};
for(const [name,value] of Object.entries(native.programs)){
  assert(/^[A-Za-z0-9][A-Za-z0-9_-]{0,95}\.glsl$/.test(name));
  if(value.stage==='lowering'){
    programs[name]={stage:'lowering'};
    continue;
  }
  const bytes=await readFile(join(out,'translated',name+'.sksl'));
  let reason;
  const effect=CK.RuntimeEffect.Make(bytes.toString('utf8'),message=>{
    reason=message.split('\n').find(line=>line.trimStart().startsWith('error:'))?.slice(0,240);
  });
  programs[name]={stage:effect?'CanvasKit accepted':'CanvasKit',sha256:hash(bytes),...(effect?{}:{reason})};
  effect?.delete();
}
const report={js:hash(await readFile(js)),wasm:hash(await readFile(binary)),programs};
await writeFile(join(out,'canvaskit.json'),JSON.stringify(report,null,2)+'\n');
console.log(Object.groupBy(Object.values(programs),p=>p.stage)['CanvasKit accepted']?.length??0,
  'translated programs accepted by CanvasKit');
