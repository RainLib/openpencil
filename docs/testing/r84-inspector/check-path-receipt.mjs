// Compare only the R75 open-Path semantic measurements, not other selections.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

const [, , file] = process.argv;
assert.ok(file, 'Usage: node docs/testing/r84-inspector/check-path-receipt.mjs CANVAS.NDJSON');
const {r75} = JSON.parse(await readFile(new URL('measurements.json', import.meta.url),'utf8'));
const rows = (await readFile(file, 'utf8')).trim().split('\n').map(line => JSON.parse(line));
const actual = rows.map(({width,height,dpr,appearanceLayout}) => ({width,height,dpr,appearanceLayout}))
  .sort((a,b) => b.width-a.width);
assert.deepEqual(actual, r75);
console.log('R75 root/frame Path bounds unchanged at both archived sizes');
