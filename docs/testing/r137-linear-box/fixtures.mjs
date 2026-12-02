import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { canonical, hashFile, here, makeFixture, validateReference } from './model.mjs';

const options = process.argv.slice(2);
assert(options.length===0 || (options.length===1 && options[0]==='--write'),
  'Usage: node fixtures.mjs [--write]');
validateReference();
for(const [file,pen] of [['normalized-box.pen',true],['legacy-control.op',false]]) {
  const data=makeFixture(pen), bytes=JSON.stringify(data,null,2)+'\n';
  if(!pen) canonical(data,'legacy');
  if(options.length) await writeFile(here(file),bytes);
  assert.equal(await readFile(here(file),'utf8'),bytes,`${file} not reproduced exactly`);
  console.log(`${file} ${await hashFile(here(file))}`);
}
