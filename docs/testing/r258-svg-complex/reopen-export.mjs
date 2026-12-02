// Independent browser verification of the vector emitted by the native File exporter.
import assert from 'node:assert/strict';
import {readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const out = process.argv[2];
const svg = await readFile(join(out,'vector-roundtrip.svg'),'utf8');
const {pen} = JSON.parse(await readFile(new URL('reference.json',import.meta.url),'utf8'));
const locations = {radialCenter:[56,50],radialLeft:[20,50],radialTop:[56,20],radialFar:[91,50],
  focusNear:[130,46],focusCenter:[156,52],rotateA:[234,34],rotateB:[260,57]};
const difference = (a,b) => Math.max(...b.map((v,i)=>Math.abs(v-a[i])));
assert.equal(svg.match(/gradientUnits="objectBoundingBox"/g).length,3);
assert(!svg.includes('<image'));
const pixels = [], dpr = 2;

function collect(image) {
  const anchor = (color) => {
    for (let y=0;y<image.height;y++) for (let x=0;x<image.width;x++) {
      if (difference(image.pixel(x,y),color) <= 1) return [x,y];
    }
    throw Error('missing marker '+color);
  };
  const a = anchor([7,147,127]), b = anchor([111,51,188]);
  assert.deepEqual(b.map((v,i)=>v-a[i]),[612,380]);
  return Object.fromEntries(Object.entries(locations).map(([name,[x,y]])=>[
    name,[...image.pixel(a[0]+(x-2)*dpr,a[1]+(y-2)*dpr)],
  ]));
}

await withChrome(async b=>{
  await b.size(380,260,dpr);
  await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
  const html = '<!doctype html><meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+svg;
  await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
  await until(()=>b.js("document.querySelectorAll('radialGradient').length===3"),'exported SVG loaded');
  await b.stable();
  const shot = await b.shot();
  await writeFile(join(out,'export-reopened-chrome-2x.png'),Buffer.from(shot,'base64'));
  pixels.push({renderer:'Chromium SVG', actual:collect(screenPng(shot))});
});
for (const stem of ['initial','roundtrip']) {
  const png = (await readFile(join(out,`native-${stem}-2x.png`))).toString('base64');
  pixels.push({renderer:'Skia '+stem,actual:collect(screenPng(png))});
}
for (const row of pixels) {
  row.deltas = Object.fromEntries(Object.entries(row.actual)
    .map(([name,rgb])=>[name,difference(rgb,pen.frames[0].pixels[name])]));
  assert(Math.max(...Object.values(row.deltas)) <= 6, JSON.stringify(row));
}
await writeFile(join(out,'native-and-vector.json'),JSON.stringify({dpr,pixels},null,2)+'\n');
