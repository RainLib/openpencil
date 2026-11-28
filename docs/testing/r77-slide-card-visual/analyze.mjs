#!/usr/bin/env node
// Re-read the product pixels, not token strings from source or a CSS mock.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [dir,...args]=process.argv.slice(2);
assert(dir,'Usage: analyze.mjs /receipt-root [--reference-only | --strict-hover-exit] [--match-canvas-wheel] [--projected-reorder] [lanes...]');
const referenceOnly=args.includes('--reference-only');
const strictHoverExit=args.includes('--strict-hover-exit');
const matchCanvasWheel=args.includes('--match-canvas-wheel');
const projectedReorder=args.includes('--projected-reorder');
const only=args.filter(a=>!a.startsWith('--'));
const root=resolve(dir);
const lanes=['original-wide','original-narrow','portrait-holdout','long-narrow','light-narrow'];
const read=async(name,file)=>JSON.parse(await readFile(join(root,name,file)));
const png=async(name,tag)=>screenPng(await readFile(join(root,name,tag+'.png')));
const samples={
  'initial-away':['A:idle','C:idle','B:idle'],'hover-c':['C:hover'],'held-c':['C:hover'],
  'selected-c-over':['C:selected'],'selected-c-away':['C:selected'],
  'selected-c-hover-b':['C:selected','B:hover'],'selected-c-camera-a':['A:idle','C:selected'],
  'unselected-camera-a':['A:idle','C:idle','B:idle'],
  'hover-return-c':['C:hover'],'held-c-outside':['C:idle'],'cancel-c-away':['A:idle','C:idle','B:idle'],
  'row-focus-only':['A:idle','C:idle','B:idle'],'row-focus-selected':['A:selected','C:idle','B:idle'],
  'motion-esc-hover-c':['C:hover'],'motion-esc-hover-a':['A:hover','C:idle'],
  'motion-esc-gutter':['A:idle','C:idle','B:idle'],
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
  const point=[l+1,(t+b)/2].map(v=>Math.round(v*dpr));
  return {row:focused.label,pixels,css:point.map(v=>v/dpr),rgb:rgb(pixel,...point)};
}
async function dragMarks(folder,run,projected=false) {
  const [,h,dpr]=run.view, {pixel}=await png(folder,'drag-held-a');
  let longest=0;
  const line=[59,130,246];
  for(let y=148*dpr;y<Math.min(h-90,670)*dpr;y++) {
    let start=0; for(let x=18*dpr;x<377*dpr;x++) {
      start=colorAt(pixel,x,y,line)?start+1:0;
      longest=Math.max(start,longest);
    }
  }
  return {longestInsertStroke:longest/dpr,railGhostSample:rgb(pixel,197*dpr,(projected?399:235)*dpr)};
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
    let [id,state]=entry.split(':');
    // The CSS boxes in this held phase still come from canonical A/C/B.
    // R90 intentionally paints selected C in the first slot, formerly A.
    if(projectedReorder&&tag==='drag-held-a'&&id==='C')id='A';
    assert.deepEqual(rowTone(a[tag],id),colors[state],`${lane} ${tag} ${id}`);
  }
  const hoverExit={};
  for(const [tag,id] of [['selected-c-camera-a','B'],['motion-esc-away','C']]) {
    // A core hover state can clear without a paint when the pointer's next
    // target is outside the rail. Preserve the observation rather than
    // classifying a stale neutral hover as a false selected fill.
    const tone=rowTone(a[tag],id);
    const stale=edge(tone,colors.hover)===0;
    assert(stale||edge(tone,colors.idle)===0,`${lane} ${tag} remains neutral`);
    if(strictHoverExit)assert(!stale,`${lane} ${tag} repaints on the first move off the rail`);
    const move=a[tag].pointer.find(e=>e.kind==='mousemove'&&e.trusted&&e.target==='op');
    assert(move&&move.x>400,`${lane} ${tag} a real mouse move reached the canvas`);
    hoverExit[tag]={row:id,css:[move.x,move.y],tone,stale};
  }
  for(const tag of ['initial-away','hover-c','held-c','unselected-camera-a','held-c-outside',
    'motion-esc-hover-c','motion-esc-away','motion-esc-hover-a','motion-esc-gutter','row-focus-only']) {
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
  const launch={pen:largest(p['unselected-stage']),before:largest(b['unselected-stage']),after:largest(a['unselected-stage'])};
  // R81 intentionally changes the pre-launch wheel pose, not the deck rule.
  // Retain R77's original launch control when recomputing historical proof.
  assert(launch.after&&launch.after===(matchCanvasWheel?launch.pen:launch.before),
    matchCanvasWheel?'actual launch at the matched wheel response':'the actual no-selection launch did not change');
  assert.deepEqual(a['unselected-return'].selected,(matchCanvasWheel?p:b)['unselected-return'].selected);
  assert.equal(a['motion-esc-away'].version,a['initial-away'].version,'visual interactions did not write');
  assert.equal(a['motion-esc-away'].digest,a['initial-away'].digest);
  assert.deepEqual(a['motion-esc-hover-c'].rgb.point360x432,colors.hover);
  assert.deepEqual(a['motion-esc-gutter'].rgb.point360x432,colors.idle);
  // Reference release colours are stable to one channel at the sampled
  // dark holdouts. Initialization or press is not a controlled dwell.
  const reference=[];
  for(const [tag,tone] of [['hover-c','hover'],['selected-c-away','selected'],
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
    const penSample=tag==='row-focus-only'||lane==='original-narrow'
      ?await witnessOutline(folders[0],tag,p[tag],after.view,ring):null;
    outlines.push({tag,...specimen,pen:penSample,channelDelta:penSample?edge(specimen.rgb,penSample.rgb):null});
  }
  const drag=await Promise.all(runs.map((run,i)=>dragMarks(folders[i],run,projectedReorder&&i===2)));
  assert(drag[2].longestInsertStroke===drag[1].longestInsertStroke&&drag[2].longestInsertStroke>240,
    'real drag still paints the same insertion marker');
  assert.deepEqual(drag[2].railGhostSample,drag[1].railGhostSample);
  assert.notDeepEqual(drag[2].railGhostSample,[242,114,100],'ghost is drawn above real thumbnail');
  if(a['drag-actor'])assert.deepEqual(a['drag-actor'].order.slice(0,3),['r48-c','r48-a','r48-b']);
  if(a['drag-undo'])assert.equal(a['drag-undo'].digest,a['drag-seed'].digest,'one Undo restores actor order');
  if(lane==='long-narrow') {
    assert.deepEqual(rowTone(a['long-away'],'K'),colors.selected);
    assert.deepEqual(rowTone(a['long-hover'],'K'),colors.hover);
    assert(a['drag-undo']&&a['drag-actor'].order[0]==='r48-c','real long-list reorder');
  }
  const comparisons=Object.fromEntries([...Object.keys(samples),'motion-esc-away','unselected-stage','unselected-return','drag-drop',
    'long-bottom','long-away','long-hover','long-top'].filter(k=>a[k]&&b[k]&&p[k])
    .map(k=>[k,runs.map(name(k)).map(compact)]));
  reports.push({lane,view:after.view,colors,reference,geometric,outlines,hoverExit,launch,drag,
    reorder:{ui:a['drag-drop'].allRows.slice(0,3),atDrop:a['drag-drop'].order.slice(0,3),
      atActor:a['drag-actor']?.order?.slice(0,3)??null,undoRestored:a['drag-undo']?.digest===a['drag-seed'].digest},
    contrast:{ringOnSelection:contrast(ring,colors.selected),numberChip:contrast([199,199,199],[24,24,27])},comparisons});
}
console.log('[\n'+reports.map(r=>JSON.stringify(r)).join(',\n')+'\n]');
