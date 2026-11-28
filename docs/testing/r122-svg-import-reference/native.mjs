#!/usr/bin/env node
// Reopen the actual saved file and rasterize only its imported frame in Skia.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [desktop, saved, output] = process.argv.slice(2);
assert(desktop && saved && output, 'Usage: node native.mjs DESKTOP BROWSER_SAVED_OP OUT');
const out = resolve(output);
await mkdir(out,{recursive:true});
const bytes = await readFile(saved);
const doc = JSON.parse(bytes);
const roots = doc.pages?.[0]?.children ?? doc.children;
const frame = roots.find(n=>n.type==='frame'&&n.name==='r122-editable-import.svg');
assert(frame && frame.children.every(n=>n.type==='path'));
// Remove the hidden browser-adoption witness, preserving the exact art tree.
roots.splice(0,roots.length,frame);
const nativeDoc = join(out,'svg-frame.op');
await writeFile(nativeDoc,JSON.stringify(doc));
execFileSync(resolve(desktop),['--render-shots',nativeDoc,out,'2'],{
  stdio:['ignore','ignore','inherit'],env:{...process.env,OPENPENCIL_RENDER_MARGIN:'0'},
});
const png = await readFile(join(out,`${frame.id}.png`));
const {width,height,pixel} = screenPng(png.toString('base64'));
assert.deepEqual([width,height],[520,300]);
const reference = JSON.parse(await readFile(new URL('./receipts.json',import.meta.url)));
const samples = Object.values(reference.cases).flatMap(c=>Object.entries(c.pixels));
const receipt = {size:[width,height],savedSha256:createHash('sha256').update(bytes).digest('hex'),samples:{}};
for(const [key,sample] of samples){
  const actual = Array.from(pixel(2*sample.at[0],2*sample.at[1]));
  assert(actual.every((v,i)=>Math.abs(v-sample.pen[i])<=2),`${key}: ${actual} != Pen ${sample.pen}`);
  receipt.samples[key] = actual;
}
await writeFile(join(out,'native.json'),JSON.stringify(receipt,null,2)+'\n');
console.log(JSON.stringify(receipt));
