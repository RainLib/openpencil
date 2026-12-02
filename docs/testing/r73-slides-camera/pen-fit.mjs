#!/usr/bin/env node
// Recover visible progress from real composited C fill, not DOM zoom text.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {blueBoard} from '../r72-slides-escape/film-optics.mjs';

const [dir,mode]=process.argv.slice(2);
assert(dir&&(!mode||mode==='--retained'),'Usage: pen-fit.mjs /replay-root [--retained]');
const root=resolve(dir);
const read=async path=>JSON.parse(await readFile(path));
const round=n=>Math.round(n*1000)/1000;
const exp=(ms,onset,duration,power)=>1-Math.pow(1-Math.max(0,Math.min(1,(ms-onset)/duration)),power);
function fit(samples) {
  let best=null;
  for(const power of [2,3,4])for(let onset=0;onset<=60;onset+=2)for(let duration=130;duration<=290;duration+=2) {
    const rms=Math.sqrt(samples.reduce((sum,p)=>sum+(p.progress-exp(p.ms,onset,duration,power))**2,0)/samples.length);
    if(!best||rms<best.rms)best={power,onset,duration,rms};
  }
  return {...best,rms:round(best.rms)};
}
const output=[];
const retained={
  'original-wide':['same-1','same-escape','pan-interrupt','reduced-same'],
  'original-narrow':['same-2','zoom-interrupt','collapsed-escape'],
  'portrait-holdout':['same-1'],
};
for(const lane of ['original-wide','original-narrow','portrait-holdout']) {
  const path=join(root,'pen-'+lane);
  const t=await read(join(path,'complete.json'));
  for(const {tag} of t.measures.results) {
    if(mode==='--retained'&&!retained[lane].includes(tag))continue;
    const film=join(path,tag);
    const trace=await read(join(film,'trace.json'));
    const release=trace.events.find(e=>e.type==='mouseup'&&e.trusted);
    assert(release);
    const initial=t.phases[tag+'-before'],end=t.phases[tag+'-after'];
    const rail=initial.panel.rail,left=rail[0]+rail[2]+1;
    const frames=[];
    for(const f of trace.screencast) {
      const actual=blueBoard(await readFile(join(film,f.path)),t.view,left);
      frames.push({ms:round(f.timestamp*1000-trace.origin-release.at),file:f.path,pos:actual?.bounds??null});
    }
    const start=frames.find(p=>p.ms<0&&p.pos)?.pos;
    const finish=frames.filter(p=>p.ms>420&&p.pos).at(-1)?.pos;
    // Do not fit clips or switch paths on C. Y height is the scale
    // witness; it tolerates either side being covered by a floating rail.
    const vertical=!!(start&&finish&&Math.min(start[1],finish[1])>58&&
      Math.max(start[3],finish[3])<t.view[1]-6&&Math.abs(start[3]-start[1]-finish[3]+finish[1])>=7);
    const cleanFit=['same-1','same-2','collapsed-same','reduced-same'].includes(tag);
    const progress=vertical?frames.filter(p=>p.pos&&p.ms>=0&&p.ms<290).map(p=>({
      ms:p.ms,progress:round((p.pos[3]-p.pos[1]-start[3]+start[1])/(finish[3]-finish[1]-start[3]+start[1]))
    })):[];
    // A >=3 CSS px visible edge change separates movement from selection
    // ink and the roughly two-pixel screencast sampling quantum.
    const first=start&&frames.find(p=>p.pos&&p.ms>=0&&
      Math.max(...p.pos.map((v,i)=>Math.abs(v-start[i])))>=3)?.ms;
    const nearEnd=finish&&frames.find(p=>p.pos&&p.ms>=0&&
      Math.max(...p.pos.map((v,i)=>Math.abs(v-finish[i])))<=3)?.ms;
    output.push({lane,tag,first,nearEnd,selected:end.selected,zoom:[initial.zoom,end.zoom],
      progress,curve:cleanFit&&progress.length>=6?fit(progress):null,frames});
  }
}
console.log('[\n'+output.map(o=>'  '+JSON.stringify(o)).join(',\n')+'\n]');
