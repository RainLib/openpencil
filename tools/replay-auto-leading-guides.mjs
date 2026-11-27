#!/usr/bin/env node
// Read the actually painted blue line guides near each dark ink band.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {screenPng} from './replay-editor-pixels.mjs';

const [,,...dirs]=process.argv;
assert.ok(dirs.length,'Usage: node tools/replay-auto-leading-guides.mjs PEN_CAPTURE_DIR [DIR...]');
for(const dir of dirs){
  const cases=(await readFile(join(dir,'pen-leading.ndjson'),'utf8')).trim().split('\n').map(s=>JSON.parse(s));
  for(const spec of cases.filter(s=>s.screenshot)){
    const png=await readFile(join(dir,spec.screenshot)).catch(e=>{
      if(e.code!=='ENOENT')throw e;
      return null;
    });
    if(!png)continue;
    const img=screenPng(png.toString('base64'));
    const [x0,y0]=spec.pixels.physicalOrigin, dpr=spec.pixels.dpr;
    const left=x0+7*dpr, right=x0+Math.floor(2.9*spec.size*dpr);
    const stripes=spec.pixels.bands.map(band=>{
      const found=[];
      for(let y=y0+Math.floor((band.bottom-1)*dpr);y<y0+Math.ceil((band.bottom+2)*dpr);y++){
        let blue=0;
        for(let x=left;x<right;x++){
          const [r,g,b]=img.pixel(x,y);
          if(r<120&&g>100&&b>180&&b-r>100)blue++;
        }
        if(blue>10)found.push({offset:(y-y0)/dpr,physicalRow:y,bluePixels:blue});
      }
      return found;
    });
    console.log(JSON.stringify({id:spec.id,size:spec.size,screenshot:spec.screenshot,
      height:spec.observed.height,physicalOrigin:[x0,y0],dpr,columns:[left,right],stripes}));
  }
}
