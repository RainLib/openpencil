#!/usr/bin/env node
// Use a caller-supplied existing web package and daemon. Never builds or edits 4310.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
import {additional} from './save-and-cancel.mjs';

const here=dirname(fileURLToPath(import.meta.url));
const r107=process.env.R109_R107_DIR??resolve(here,'../r107-move-selection');
const [mode,path,bundleArg,daemonArg]=process.argv.slice(2);
assert(['baseline','candidate','recorded-baseline'].includes(mode)&&path&&(mode==='recorded-baseline'||(bundleArg&&daemonArg)),
  'Usage: node replay.mjs baseline|candidate OUT WEB_PACKAGE EXISTING_DAEMON, or recorded-baseline CAPTURE_OUT');
const {screenPng}=await import(pathToFileURL(join(r107,'browser-lib.mjs')));
const out=resolve(path), baseline='037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0';
const bundle=bundleArg?resolve(bundleArg):null;
const digest=bundle?createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex'):baseline;
if(mode==='baseline')assert.equal(digest,baseline,'expected the R103–R106 baseline');
if(mode==='candidate')assert.notEqual(digest,baseline,'supply a candidate package, not the measured negative control');
const reuse=mode==='candidate'&&process.env.R109_REUSE_CAPTURE==='1';
const env={...process.env,R107_EXPECT_WASM:digest,OPENPENCIL_REPLAY_DAEMON:daemonArg?resolve(daemonArg):undefined,
  R107_ARCHIVED_PACKAGE:mode==='candidate'||process.env.R109_ARCHIVED_BASELINE==='1'?'1':'0'};
await mkdir(out,{recursive:true});

function runCapture(lane,fixture){
  return new Promise((done,fail)=>{
    const process=spawn('node',[join(r107,'capture.mjs'),'op',out,lane,fixture,bundle],{stdio:'inherit',env});
    process.once('error',fail);process.once('exit',status=>status===0?done():fail(Error('capture: '+status)));
  });
}
const isBlue=p=>p[0]===61&&p[1]===153&&p[2]===255;
const white=p=>p[0]>=250&&p[1]>=250&&p[2]>=250;
const near=(value,wanted,tolerance=1e-4)=>assert(Math.abs(value-wanted)<=tolerance,`${value} ≠ ${wanted} ±${tolerance}`);
const nodes=outcome=>outcome.authorAfter.nodes.toSorted((a,b)=>a.id.localeCompare(b.id));
const box=([x,y,r,b])=>[x,y,r-x,b-y];
function pixels(img,bb,filter){
  const [x,y,r,b]=bb.map(a=>Math.round(a*2));
  let bounds=null,n=0;
  for(let j=y;j<b;j++)for(let i=x;i<r;i++)if(filter(img.pixel(i,j))){
    n++;
    bounds=bounds?[Math.min(i,bounds[0]),Math.min(j,bounds[1]),Math.max(i+1,bounds[2]),Math.max(j+1,bounds[3])]:[i,j,i+1,j+1];
  }
  return {n,box:bounds&&bounds.map(v=>v/2)};
}
function strokeCoverage(img,bb,vertical){
  const [x,y,r,b]=bb.map(a=>Math.round(a*2));
  const [start,end,across,limit]=vertical?[y,b,x,r]:[x,r,y,b];
  assert(end-start>=20,'a usable blank stroke sample');
  let projected=0;
  for(let p=start;p<end;p++) {
    for(let q=across;q<limit;q++) {
      if(isBlue(vertical?img.pixel(q,p):img.pixel(p,q))) {
        projected++;
        break;
      }
    }
  }
  return {projected,length:end-start,coverage:projected/(end-start)};
}
async function overlay(path,union,a,tag){
  const png=screenPng((await readFile(join(path,tag+'.png'))).toString('base64'));
  const [l,t,r,b]=union, center=(l+r)/2;
  const samples={
    top:strokeCoverage(png,[a[2]+12,t-1.5,r-11,t+1.5],false),
    left:strokeCoverage(png,[l-1.5,a[3]+11,l+1.5,b-11],true),
    right:strokeCoverage(png,[r-1.5,t+11,r+1.5,a[3]-4],true),
    bottom:strokeCoverage(png,[l+12,b-1.5,a[2]-12,b+1.5],false),
  };
  // A short or fractionally placed stroke can have only one opaque pixel per
  // DPR-2 cross-section. Test the continuity of its ink, not the total count.
  for(const [side,metrics] of Object.entries(samples))
    assert(metrics.coverage>=.95,`${tag} ${side} stroke coverage: ${JSON.stringify(metrics)}`);
  for(const [x,y] of [[l,t],[r,t],[r,b],[l,b]]){
    const c=pixels(png,[x-3.5,y-3.5,x+3.5,y+3.5],white);
    assert(c.n>91,`${tag} has a clearly painted white corner core`);
  }
  const middle=pixels(png,[center-4,t-3,center+4,t+3],white);
  assert.equal(middle.n,0,`${tag} is a line without a midpoint grip`);
  const chip=pixels(png,[center-53,b+3,center+53,b+32],isBlue);
  assert(chip.box,`${tag} size chip exists`);
  const [x,y,w,h]=box(chip.box);
  near(y-b,6,1);
  near(h,19,1);
  near(x+w/2,center,1);
  assert(w>52&&w<76);
  assert(chip.n>1850,`${tag} chip is filled, not only stroked`);
  assert(pixels(png,chip.box,white).n>100,`${tag} chip has white ink`);
  return {bounds:union,chip,cssHeight:h,cssGap:y-b,strokeCoverage:samples};
}

const summary=[];
for(const lane of ['narrow','wide'])for(const fixture of ['rectangles','mixed']){
  if(mode!=='recorded-baseline'&&!reuse)await runCapture(lane,fixture);
  const dir=join(out,'op',lane,fixture), record=JSON.parse(await readFile(join(dir,'observations.json'),'utf8'));
  assert(!record.error);
  assert.deepEqual(record.viewport,lane==='wide'?[1298,1029,2]:[820,900,2]);
  assert(record.eventsSummary.allTrusted);
  assert.equal(record.provenance.assetGETs['/pkg/op_host_web_bg.wasm'].private.sha256,digest);
  const g=record.gestures;
  const original=record.authorBaseline.nodes;
  const keys=['move-corner','move-corner-shift','move-blank','move-blank-shift','move-edge-right','move-node-interior','scale-corner'];
  const entry={lane,fixture,digest,cursors:record.cursorProbes.move,calibration:record.calibration,
    results:Object.fromEntries(keys.map(k=>[k,{changed:g[k].changed,author:nodes(g[k]),held:record.shot[g[k].held.replace(/\.png$/,'')].canvasInk,
      releaseSelection:g[k].outcomeSelection.released.count,undo:g[k].undo.restored??null}]))};
  if(mode==='candidate'){
    const mixed=fixture==='mixed';
    const {union,aBox,secondBox}=record.calibration;
    const uw=union[2]-union[0], uh=union[3]-union[1];
    const bWidth=secondBox[2]-secondBox[0], bHeight=secondBox[3]-secondBox[1];
    // Pen assertions are exact on shape A and on the policy, with B/T's
    // ratios using this candidate's measured layout box rather than font guesses.
    for(const key of keys){
      assert(g[key].changed&&g[key].undo.restored,`${key} produces one real undoable edit`);
      assert.equal(g[key].outcomeSelection.released.count,2);
      const held=record.shot[g[key].held.replace(/\.png$/,'')];
      assert.deepEqual(held.authorDuringPointer.nodes,original,`${key} draft is not an author write`);
    }
    for(const [key,shift] of [['move-corner',false],['move-corner-shift',true]]){
      const [a,b]=nodes(g[key]);
      const sx=(uw+60)/uw, sy=shift?Math.max(sx,(uh+26)/uh):(uh+26)/uh;
      assert.deepEqual([a.x,a.y,a.width,a.height],[-196,-132,mixed?129:132,mixed?(shift?78:76):(shift?79:73)]);
      near(b.x,-196+131*sx,.6);near(b.y,-132+80*sy,.6);
      near(b.width,Math.round(bWidth*sx),1);near(b.height,Math.round(bHeight*sy),1);
      if(mixed)assert.deepEqual([b.textGrowth,b.fontSize],['fixed-width-height',16]);
      const held=entry.results[key].held.rectangles[0];
      const [hx,hy,hw,hh]=box(held);
      near(hx,aBox[0],1.5);near(hy,aBox[1],1.5);near(hw,a.width,2);near(hh,a.height,2);
    }
    for(const key of ['move-blank','move-blank-shift','move-node-interior']){
      const [dx,dy]=g[key].delta;
      assert.deepEqual(nodes(g[key]),original.map(n=>({...n,x:n.x+dx,y:n.y+dy})));
    }
    const [a,b]=nodes(g['move-edge-right']);
    assert.deepEqual([a.x,a.y,a.width,a.height],[-196,-132,mixed?120:122,60]);
    assert.equal(b.y,-52);
    if(mixed)assert.deepEqual([b.width,b.height,b.textGrowth,b.fontSize],[89,undefined,'fixed-width',16]);
    else assert.deepEqual([b.width,b.height],[71,40]);
    const [scaleA,scaleB]=nodes(g['scale-corner']);
    near(scaleA.width,mixed?129.2683:131.746,.6);
    if(mixed){
      assert.deepEqual([scaleB.textGrowth,scaleB.width,scaleB.height],['auto',undefined,undefined]);
      near(scaleB.fontSize,20.68293,.10);
    }
    const cursors={tl:'nwse-resize',br:'nwse-resize',tr:'nesw-resize',bl:'nesw-resize',
      top:'ns-resize',bottom:'ns-resize',left:'ew-resize',right:'ew-resize'};
    for(const [key,css] of Object.entries(cursors))assert.equal(record.cursorProbes.move[key].canvas,css);
    entry.paint=await overlay(dir,union,aBox,'move-rest-100');
    if(lane==='wide'&&!mixed)assert(record.extraZoom,'wide 200% comparison');
    if(record.extraZoom){
      entry.paint200=await overlay(dir,record.extraZoom.union,record.extraZoom.aBox,'move-rest-200');
      near(entry.paint200.cssHeight,entry.paint.cssHeight,.5);
      near(entry.paint200.cssGap,entry.paint.cssGap,.5);
    }
  } else {
    assert.deepEqual(nodes(g['move-blank']),original,'current package does not translate the blank union');
    assert.deepEqual(nodes(g['move-blank-shift']),original,'current package does not translate the Shift blank union');
    assert.deepEqual(g['move-corner'].authorAfter.nodes.map(n=>n.width),original.map(n=>n.width),'current corner is not a resize');
    assert(g['scale-corner'].changed && g['scale-corner'].undo.restored,'Scale is a real separate interaction on the baseline');
  }
  summary.push(entry);
}
if(mode==='candidate'){
  process.env.OPENPENCIL_REPLAY_DAEMON=env.OPENPENCIL_REPLAY_DAEMON;
  await additional({out,bundle,r107});
}
await writeFile(join(out,'r109-checks.json'),JSON.stringify({mode,digest,reusedMainCaptures:reuse,summary},null,2)+'\n');
console.log(`${mode} ${digest}: ${summary.length} lanes verified`);
