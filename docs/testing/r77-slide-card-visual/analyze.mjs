#!/usr/bin/env node
// Re-read the product pixels, not token strings from source or a CSS mock.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [dir,...args]=process.argv.slice(2);
assert(dir,'Usage: analyze.mjs /receipt-root [--reference-only] [lanes...]');
const referenceOnly=args.includes('--reference-only');
const only=args.filter(a=>a!=='--reference-only');
const root=resolve(dir);
const lanes=['original-wide','original-narrow','portrait-holdout','long-narrow','light-narrow'];
const read=async(name,file)=>JSON.parse(await readFile(join(root,name,file)));
const png=async(name,tag)=>screenPng(await readFile(join(root,name,tag+'.png')));
const samples={
  'initial-away':['A:idle','C:idle','B:idle'],'hover-c':['C:hover'],'held-c':['C:hover'],
  'selected-c-over':['C:selected'],'selected-c-away':['C:selected'],
  'selected-c-hover-b':['C:selected','B:hover'],'selected-c-camera-a':['A:idle','C:selected','B:idle'],
  'unselected-camera-a':['A:idle','C:idle','B:idle'],
  'hover-return-c':['C:hover'],'held-c-outside':['C:idle'],'cancel-c-away':['A:idle','C:idle','B:idle'],
  'row-focus-only':['A:idle','C:idle','B:idle'],'row-focus-selected':['A:selected','C:idle','B:idle'],
  'motion-esc-hover-c':['C:hover'],'motion-esc-away':['C:idle'],
  'drag-pressed-a':['C:selected','A:hover'],'drag-held-a':['C:selected','B:idle'],
};
const rowTone=(p,id)=>p.rgb.covers[id]?.background;
const name=tag=>run=>run.phases[tag];
const largest=phase=>Object.entries(phase.plates).sort((a,b)=>b[1].area-a[1].area)[0]?.[0];
const edge=(a,b)=>a&&b?Math.max(...a.map((v,i)=>Math.abs(v-b[i]))):Infinity;
const contrast=(a,b)=>{
  const brightness=rgb=>rgb.map(v=>v/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4)
    .reduce((s,x,i)=>s+x*[.2126,.7152,.0722][i],0);
  const [dark,light]=[brightness(a),brightness(b)].sort((x,y)=>x-y);
  return Math.round(100*(light+.05)/(dark+.05))/100;
};
function rgb(pixel,x,y) {return [...pixel(x,y).subarray(0,3)];}
function colorAt(pixel,x,y,[r,g,b]) {const q=pixel(x,y);return q[0]===r&&q[1]===g&&q[2]===b;}
async function witnessOutline(folder,tag,phase,[,h,dpr],color) {
  const focused=phase.rows.find(r=>r.label===phase.focus?.label);
  assert(focused,tag+' actual DOM/accessibility focus is on a visible row');
  const {pixel}=await png(folder,tag), [l,t,r,b]=focused.rect;
  let pixels=0;
  for(let y=Math.ceil(Math.max(t+17,166)*dpr);y<=Math.min(b-17,h-40)*dpr;y++) {
    for(const x of [l,l+.5,l+1,l+1.5,r-2,r-1.5,r-1,r-.5]) {
      if(colorAt(pixel,Math.round(x*dpr),y,color))pixels++;
    }
  }
  return {row:focused.label,pixels};
}
async function dragMarks(folder,run) {
  const [,h,dpr]=run.view, {pixel}=await png(folder,'drag-held-a');
  let longest=0;
  const line=[59,130,246];
  for(let y=148*dpr;y<Math.min(h-90,670)*dpr;y++) {
    let start=0; for(let x=18*dpr;x<377*dpr;x++) {
      start=colorAt(pixel,x,y,line)?start+1:0;
      longest=Math.max(start,longest);
    }
  }
  return {longestInsertStroke:longest/dpr,railGhostSample:rgb(pixel,197*dpr,235*dpr)};
}
function compact(phase) {
  return {selected:phase.selected,focus:phase.focus?.label??phase.focus?.tag??null,
    board:largest(phase)??null,zoom:phase.zoom,version:phase.version,mirror:phase.mirror,
    tones:Object.fromEntries(Object.entries(phase.rgb.covers).map(([id,v])=>[id,v.background]))};
}

const reports=[];
for(const lane of (only.length?only:lanes)) {
  const folders=['pen','before','after'].map(side=>side+'-'+lane);
  if(referenceOnly) {
    const raw=await Promise.all(folders.slice(0,2).map(f=>read(f,'states.json')));
    const tags=Object.keys(raw[0].phases).filter(tag=>raw[1].phases[tag]);
    reports.push({lane,view:raw[0].view,theme:raw[0].theme,
      states:Object.fromEntries(tags.map(tag=>[tag,raw.map(r=>compact(r.phases[tag]))])),
      css360x432:raw.map(r=>Object.fromEntries(tags.map(tag=>[tag,r.phases[tag].rgb.point360x432])))});
    continue;
  }
  const runs=await Promise.all(folders.map(f=>read(f,'states.json')));
  const [pen,before,after]=runs, [p,b,a]=runs.map(run=>run.phases);
  assert.deepEqual(pen.view,after.view);assert.deepEqual(before.view,after.view);
  assert.equal(pen.theme,after.theme);assert.equal(before.theme,after.theme);
  const dark=after.theme==='dark';
  const colors=dark?{idle:[35,34,37],hover:[49,49,51],selected:[40,55,81]}:
    {idle:[250,250,250],hover:[235,235,235],selected:[213,228,252]};
  const verify=await read(folders[2],'complete.json');
  assert(verify.contexts.some(v=>v.canvas==='op'&&v.kind==='webgl2'&&v.ok));
  assert(verify.wasm.some(v=>v.includes('canvaskit.wasm')));
  assert.deepEqual(a['initial-away'].rgb.root,b['initial-away'].rgb.root,'rail surface unchanged');
  for(const [tag,expected] of Object.entries(samples))for(const entry of expected) {
    const [id,state]=entry.split(':');
    assert.deepEqual(rowTone(a[tag],id),colors[state],`${lane} ${tag} ${id}`);
  }
  for(const tag of ['initial-away','hover-c','held-c','unselected-camera-a','held-c-outside',
    'motion-esc-hover-c','motion-esc-away','row-focus-only']) {
    assert.deepEqual(a[tag].selected,[],tag+' has no real document selection');
    assert.deepEqual(a[tag].mirror,[]);
  }
  for(const tag of ['selected-c-over','selected-c-away','selected-c-hover-b','selected-c-camera-a']) {
    assert.deepEqual(a[tag].selected,['R48 C']);
    assert.deepEqual(a[tag].mirror,['r48-c']);
  }
  assert.deepEqual(a['row-focus-selected'].mirror,['r48-a']);
  const geometric={};
  for(const tag of ['selected-c-away','motion-esc-hover-c','motion-esc-away']) {
    const target=a[tag].plates.C?.bounds;
    assert(edge(b[tag].plates.C?.bounds,target)<=1,tag+' original CanvasKit framing');
    geometric[tag]={before:b[tag].plates.C.bounds,after:target,pen:p[tag].plates.C?.bounds??null};
  }
  assert.equal(largest(a['unselected-stage']),largest(b['unselected-stage']),'the actual no-selection launch did not change');
  assert.equal(a['motion-esc-away'].version,a['initial-away'].version,'visual interactions did not write');
  assert.equal(a['motion-esc-away'].digest,a['initial-away'].digest);
  assert.deepEqual(a['motion-esc-hover-c'].rgb.point360x432,colors.hover);
  assert.deepEqual(a['motion-esc-away'].rgb.point360x432,colors.idle);
  // Reference release colours are stable to one channel at the sampled
  // dark holdouts. The initial held state is recorded, not forced to match.
  const reference=[];
  for(const [tag,tone] of [['initial-away','idle'],['hover-c','hover'],['selected-c-away','selected'],
    ['motion-esc-hover-c','hover'],['motion-esc-away','idle']]) {
    const observed=rowTone(p[tag],'C');
    const delta=edge(observed,colors[tone]);
    assert(delta<=1,lane+' confirmed reference tone '+tag);
    reference.push({tag,observed,delta});
  }
  const ring=dark?[59,130,246]:[49,115,229];
  const outlines=[];
  for(const tag of ['row-focus-only','row-focus-selected']) {
    const specimen=await witnessOutline(folders[2],tag,a[tag],after.view,ring);
    assert(specimen.pixels>250,tag+' focus indicator is actually painted');
    outlines.push({tag,...specimen});
  }
  const drag=await Promise.all(runs.map((run,i)=>dragMarks(folders[i],run)));
  assert(drag[2].longestInsertStroke>240,'real drag still paints its insertion marker');
  assert.notDeepEqual(drag[2].railGhostSample,[242,114,100],'ghost is drawn above real thumbnail');
  if(lane==='long-narrow') {
    assert.deepEqual(rowTone(a['long-away'],'K'),colors.selected);
    assert.deepEqual(rowTone(a['long-hover'],'K'),colors.hover);
    assert(a['drag-undo']&&a['drag-drop'].order[0]==='r48-c','real long-list reorder');
    assert.equal(a['drag-undo'].digest,a['drag-seed'].digest,'one Undo restores scratch order');
  }
  const comparisons=Object.fromEntries([...Object.keys(samples),'unselected-stage','unselected-return','drag-drop',
    'long-bottom','long-away','long-hover','long-top'].filter(k=>a[k]&&b[k]&&p[k])
    .map(k=>[k,runs.map(name(k)).map(compact)]));
  reports.push({lane,view:after.view,colors,reference,geometric,outlines,drag,
    contrast:{ringOnSelection:contrast(ring,colors.selected),numberChip:contrast([199,199,199],[24,24,27])},comparisons});
}
console.log('[\n'+reports.map(r=>JSON.stringify(r)).join(',\n')+'\n]');
