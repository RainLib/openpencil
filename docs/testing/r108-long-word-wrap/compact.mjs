#!/usr/bin/env node
// Reduce the browser receipts without keeping Chrome profiles, TTFs or PNGs
// in git. Pen line text is transcribed from the matching cropped screenshots.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {dirname,join} from 'node:path';
import {penLines} from './expectations.mjs';
import {inkToRight} from './raster.mjs';

const [penPath,opPath]=process.argv.slice(2);
assert(penPath&&opPath,'Usage: node compact.mjs PEN_JSON OPENPENCIL_JSON');
const read=async path=>JSON.parse(await readFile(path,'utf8'));
const [pen,op]=await Promise.all([read(penPath),read(opPath)]);
assert.equal(op.font.sha256,pen.font.sha256);
assert(op.saved&&pen.environment.offline,'completed disposable runs');
const op68=op.cases.find(r=>r.id==='sentence'&&r.request===68);
const clip=await readFile(join(dirname(opPath),op68.screenshot));
const result={
  wasmSha256:op.wasmSha256, bridgeSha256:op.bridgeSha256, font:pen.font,
  diagnostics:{canvasKit:op.font.advance,canvasKitSubpixel:op.font.subpixel,
    chromeCanvas2D:op.font.css},
  pen:pen.cases.map(r=>({id:r.id,width:r.request,inspector:[r.width,r.height],
    outline:[r.pixels.outline.width,r.pixels.outline.height],heightReadOnly:r.heightReadOnly,
    widthReadOnly:r.widthReadOnly,lines:penLines(r.id,r.request),
    guides:r.pixels.guides.filter(y=>y>=10&&y%1===0),
    trusted:r.trusted.filter(e=>e.type==='beforeinput'||(e.type==='keydown'&&e.key==='Enter'))
      .map(e=>e.type==='beforeinput'?{insert:e.data}:{key:e.key}),
  })),
  openpencil:op.cases.map(r=>({id:r.id,width:r.request,dimensions:[r.measured.width,r.measured.height],
    authored:r.measured.authored,lines:r.rows.map(l=>l.text),advances:r.rows.map(l=>l.advance),
    baselines:r.rows.map(l=>16+l.y-r.rows[0].y),
    trusted:r.trusted.filter(e=>e.type==='beforeinput'||(e.type==='keydown'&&e.key==='Enter'))
      .map(e=>e.type==='beforeinput'?{insert:e.data,target:e.target}:{key:e.key}),
  })),
  clipping:{
    penW68:pen.cases.find(r=>r.id==='sentence'&&r.request===68).pixels.bands,
    openpencilW68:inkToRight(clip.toString('base64'),68,op68.rows.length),
  },
  saved:op.saved,
};
// Keep one compact JSON line per row. The complete receipts and captures are
// still emitted by the two replay scripts into the chosen scratch directory.
const {pen:penRows,openpencil:opRows,...rest}=result;
const top=JSON.stringify(rest,null,2).slice(0,-2);
const lines=rows=>rows.map(r=>'    '+JSON.stringify(r)).join(',\n');
console.log(`${top},\n  "pen": [\n${lines(penRows)}\n  ],\n  "openpencil": [\n${lines(opRows)}\n  ]\n}`);
