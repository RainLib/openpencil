#!/usr/bin/env node
// Sample actual composited screenshot PNGs separately from the no-film sweep.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const read=async p=>JSON.parse(await readFile(p));
const round=x=>Math.round(x*10)/10;

export function blueBoard(bytes,[w,h],railRight) {
  const {width,height,pixel}=screenPng(bytes);
  const sx=width/w,sy=height/h;
  const left=Math.ceil(railRight*sx),top=Math.ceil(52*sy);
  const map=new Uint8Array(width*height);
  for(let y=top;y<height;y++)for(let x=left;x<width;x++) {
    const [r,g,b]=pixel(x,y);
    map[y*width+x]=Number(r===112&&g===169&&b===248);
  }
  // Keep the main canvas plate, not the smaller Inspector fill swatch or
  // distant selection artifacts. The left rail is masked independently.
  const queue=new Uint32Array(map.length);
  let best=null;
  for(let start=0;start<map.length;start++) {
    if(!map[start])continue;
    let n=1,head=0,l=width,t=height,r=0,b=0;
    queue[0]=start;map[start]=0;
    const add=index=>{if(map[index]){queue[n++]=index;map[index]=0;}};
    while(head<n) {
      const at=queue[head++],x=at%width,y=Math.floor(at/width);
      l=Math.min(x,l);t=Math.min(y,t);r=Math.max(x+1,r);b=Math.max(y+1,b);
      if(x>left)add(at-1);
      if(x+1<width)add(at+1);
      if(y>top)add(at-width);
      if(y+1<height)add(at+width);
    }
    if(!best||n>best.pixels)best={pixels:n,bounds:[l/sx,t/sy,r/sx,b/sy].map(round)};
  }
  return best?.pixels>=36?best:null;
}

if(import.meta.url===pathToFileURL(resolve(process.argv[1]??'.')).href) {
  const [dir]=process.argv.slice(2);
  assert(dir,'Usage: film-optics.mjs /replay-root');
  const root=resolve(dir),output=[];
  for(const size of ['wide','narrow'])for(const mode of ['interrupted','settled']) {
    const probe=join(root,'sweep-original-'+size);
    const meta=await read(join(probe,'complete.json'));
    const rail=meta.phases['open-0-settled'].panel.rail;
    const film=join(probe,mode);
    const trace=await read(join(film,'trace.json'));
    const up=trace.events.find(e=>e.type==='mouseup'&&e.trusted);
    const esc=trace.events.find(e=>e.type==='keydown'&&e.trusted&&e.key==='Escape');
    assert(up&&esc&&esc.at>=up.at);
    const frames=[];
    for(const f of trace.screencast)frames.push({
      file:f.path,afterReleaseMs:round(f.timestamp*1000-trace.origin-up.at),
      c:blueBoard(await readFile(join(film,f.path)),meta.view,rail[0]+rail[2]+1),
    });
    output.push({size,mode,escapeAfterMs:round(esc.at-up.at),frames});
  }
  console.log('[\n'+output.map(o=>'  '+JSON.stringify(o)).join(',\n')+'\n]');
}
