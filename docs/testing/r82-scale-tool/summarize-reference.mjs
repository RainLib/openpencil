#!/usr/bin/env node
// Reduce the temporary Pen trace to inspector values and measured pixels.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {copyFile, mkdir, readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [input,output] = process.argv.slice(2);
assert(input && output,'Usage: node summarize-reference.mjs /pen-output /evidence-output');
await mkdir(output,{recursive:true});
const captures = ['wide-stroke-added','wide-move-corner','wide-scale-before','wide-scale-corner-inspector',
  'narrow-scale-side','narrow-frame-scaled','narrow-frame-text-after'];
const evidence = {origin:'https://app.pen.dev/',scope:'Blank anonymous Chrome profiles, offline after startup',lanes:{},captures:{}};
const pick = (image,x,y) => [...image.pixel(Math.round(x*2),Math.round(y*2))];
for (const [lane,dx] of [['wide',0],['narrow',-145]]) {
  const data = async name => JSON.parse(await readFile(join(input,`${lane}-${name}.json`),'utf8'));
  const values = snap => snap.controls.filter(n=>n.tag==='input'&&n.box[0]>0).map(n=>n.value);
  const optional = name => data(name).catch(error=>{if(error.code==='ENOENT')return undefined;throw error;});
  const image = async name => screenPng(await readFile(join(input,`${lane}-${name}.png`)));
  const rect = snap => {
    const fields = values(snap);
    return {name:fields[0], xy:fields.slice(1,3).map(Number), wh:fields.slice(4,6).map(Number),
      cornerRadius:Number(fields[7]), strokeWidth:Number(fields[12])};
  };
  const scale = snap => {
    const fields = values(snap);
    return {name:fields[0], wh:fields.slice(1,3).map(Number), factor:fields[3],
      input:snap.events.filter(e=>e.type==='pointerdown'||e.type==='pointerup')};
  };
  const simple = snap => ({name:values(snap)[0],xy:values(snap).slice(1,3).map(Number),wh:values(snap).slice(4,6).map(Number)});
  const text = snap => ({...simple(snap),fontSize:Number(values(snap)[10]),growth:values(snap)[11]});
  function boxOfFill(img) {
    const bounds = [Infinity,Infinity,-1,-1];
    const visible = (x,y) => y>=305*2&&y<477*2&&x>=(442+dx)*2&&x<(660+dx)*2;
    const pending = [[(520+dx)*2,380*2]], visited = new Set();
    for(let i=0;i<pending.length;i++) {
      const [x,y] = pending[i];
      const id=y*img.width+x;
      if(!visible(x,y)||visited.has(id)) continue;
      visited.add(id);
      if(!img.pixel(x,y).every(c=>c===204)) continue;
      bounds[0]=Math.min(bounds[0],x); bounds[1]=Math.min(bounds[1],y);
      bounds[2]=Math.max(bounds[2],x+1); bounds[3]=Math.max(bounds[3],y+1);
      pending.push([x-1,y],[x+1,y],[x,y-1],[x,y+1]);
    }
    assert(bounds.every(Number.isFinite));
    return bounds.map(v=>v/2);
  }
  const base = await data('stroke-added');
  const before = await data('scale-before');
  const ink = await image('scale-before');
  const picked = before.controls.find(n=>n.label==='Scale');
  const nestedBefore = await optional('frame-rect'), nestedAfter = await optional('frame-rect-after');
  assert.equal(values(before)[0],'Rectangle');
  evidence.lanes[lane] = {
    viewport:base.size,
    original:rect(base),
    moveSameDrag:rect(await data('move-corner')),
    scaleAfterBlankCanvasPick:scale(before),
    scaleToolGlyph:picked.icon,
    paintedGripPixels:{topLeft:pick(ink,460+dx,340),topRight:pick(ink,580+dx,340),
      bottomLeft:pick(ink,460+dx,420),bottomRight:pick(ink,580+dx,420),topMid:pick(ink,520+dx,340)},
    scaleSameDrag:scale(await data('scale-corner')),
    scaleRegularInspector:rect(await data('scale-corner-inspector')),
    oneUndo:rect(await data('scale-undone')),
    cornerInward:scale(await data('scale-smaller')),
    cornerHeightWins:scale(await data('scale-height')),
    cornerMixedDirections:scale(await data('scale-mixed')),
    sideAwayFromMidpoint:scale(await data('scale-side')),
    unchangedFillDimensionsDuringBodyMove:scale(await data('scale-body')),
    measuredFillEdges:{original:boxOfFill(ink),corner:boxOfFill(await image('scale-corner')),
      edge:boxOfFill(await image('scale-side')),body:boxOfFill(await image('scale-body'))},
    frame:{before:simple(await data('frame-picked')),after:scale(await data('frame-scaled')),
      rectangle:nestedBefore&&nestedAfter?{before:simple(nestedBefore),after:simple(nestedAfter)}:undefined,
      text:{before:text(await data('frame-text')),after:text(await data('frame-text-after'))}},
  };
}
for(const name of captures) {
  const file = `${name}.png`;
  const bytes = await readFile(join(input,file));
  evidence.captures[file] = createHash('sha256').update(bytes).digest('hex');
  await copyFile(join(input,file),join(output,file));
}
await writeFile(join(output,'reference.json'),JSON.stringify(evidence,null,2)+'\n');
