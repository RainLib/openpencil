// Independent Chromium SVG, with no Skia project loader or app canvas involved.
import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {anchors, assertPaint, difference, readPaint} from './paint-assertions.mjs';

const out = process.argv[2];
assert(out, 'node reopen-export.mjs DIRECTORY_WITH_NATIVE_EXPORTS');
const referenceDir = new URL('../r258-svg-complex/', import.meta.url);
const references = JSON.parse(await readFile(new URL('reference.json', referenceDir), 'utf8'));
const png = data => screenPng(data.toString('base64'));
const pen = png(await readFile(new URL('pen-canvas.png', referenceDir)));
const penPaint = readPaint(pen, [0,0], [2,2]);
assertPaint(penPaint, references.pen.dashAt112, 0);

function firstMatch(image, color) {
  for (let y = 0; y < image.height; ++y) for (let x = 0; x < image.width; ++x) {
    if (difference(image.pixel(x,y),color) <= 1) return [x,y];
  }
  assert.fail('missing marker '+color.join(','));
}

function compare(image, mode, dpr) {
  const [a,b] = anchors.map(c=>firstMatch(image,c));
  assert.deepEqual(b.map((v,i)=>v-a[i]),[306*dpr,190*dpr]);
  const paint = readPaint(image,a.map(v=>v-2*dpr),[dpr,dpr]);
  assertPaint(paint, references[mode].dashAt112, 1/dpr);
  assert.deepEqual(paint.cssFill,penPaint.cssFill);
  assert.deepEqual(paint.cssStroke,penPaint.cssStroke);
  return paint;
}

const result = {penPaint, native: {}, reopened: {}};
for (const mode of ['pen','oracle']) {
  const svg = await readFile(join(out,`${mode}-dashes.svg`), 'utf8');
  assert(/<path\b[^>]+stroke-linecap="round"[^>]+stroke-linejoin="bevel"[^>]+stroke-dasharray="12 10"/.test(svg));
  assert.equal(svg.includes('stroke-dashoffset="3"'), mode==='oracle');
  assert(!/<(?:image|style|animate)\b/i.test(svg));
  result.native[mode] = {};
  for (const dpr of [1,2]) {
    const native = png(await readFile(join(out,`${mode}-native-${dpr}x.png`)));
    result.native[mode][dpr] = compare(native,mode,dpr);
  }
  await withChrome(async b=>{
    const dpr=2;
    await b.size(380,260,dpr);
    await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
    const html='<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+svg;
    await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
    const dash = 'document.querySelector("[stroke-dasharray]")';
    await until(()=>b.js(`Boolean(${dash})`),'exported dashed vector opened');
    assert.equal(await b.js(`getComputedStyle(${dash}).strokeDashoffset`), mode==='oracle'?'3px':'0px');
    await b.stable();
    const capture = await b.shot();
    result.reopened[mode] = compare(screenPng(capture),mode,dpr);
    await writeFile(join(out,`${mode}-export-reopened-chrome-2x.png`),Buffer.from(capture,'base64'));
  });
}
await writeFile(join(out,'native-and-vector.json'),JSON.stringify(result,null,2)+'\n');
