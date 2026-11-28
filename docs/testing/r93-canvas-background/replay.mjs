#!/usr/bin/env node
// Check the same 32,768 CSS pixels as the anonymous Pen comparison, using
// real CanvasKit frames and trusted menu, keyboard and drag input.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,dir,mode='verify']=process.argv.slice(2);
assert(bundle && dir && ['baseline','verify'].includes(mode),'Usage: node replay.mjs PACKAGE OUT [baseline|verify]');
const out=resolve(dir), crop=[96,112,352,240];
const digest=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out,{recursive:true});
const doc=(background)=>({version:'1.0.0',pages:[{id:'r93-page',name:'R93 Surface',children:[],
  ...(background ? {backgroundColor:background} : {})}]});
const empty=join(out,'replay-empty.op'), authored=join(out,'replay-authored.op');
await writeFile(empty,JSON.stringify(doc(null)));
await writeFile(authored,JSON.stringify(doc('#244A79')));

function countColors(img) {
  const counts=new Map();
  for(let y=crop[1];y<crop[3];y++) for(let x=crop[0];x<crop[2];x++) {
    const color='#'+img.pixel(x,y).toString('hex').toUpperCase();
    counts.set(color,(counts.get(color)??0)+1);
  }
  const [[color,classic],...outliers]=[...counts].sort((a,b)=>b[1]-a[1]);
  return {color,classic,outliers};
}

const cases=[[1440,900,'dark',empty],[1440,900,'light',empty],
  [1024,768,'dark',empty],[1024,768,'light',empty],[1024,768,'dark',authored]];
const all=[];
for(const [w,h,theme,fixture] of cases) {
  await withDaemon(bundle,false,base=>withChrome(async b=>{
    await b.size(w,h,1);
    await b.cdp('Page.navigate',{url:`${base}/?theme=${theme}&locale=en-US`});
    const nodes=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=e.dataset.opBounds.split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),point:[(x+r)/2,(y+b)/2]};
    })`);
    const by=id=>until(async()=> (await nodes()).find(n=>n.id===id||n.label===id),String(id),12000);
    const tap=async id=>b.click((await by(id)).point);
    const label=async()=> (await by(43510)).label;
    const zoom=async scale=>{
      if(await label()===`${scale}%`) return;
      await tap(43510);await tap(`Zoom to ${scale}%`);
      await until(async()=>await label()===`${scale}%`,`Zoom ${scale}%`);
      await delay(450);await b.stable();
    };
    const sample=async (state,scale)=>{
      await b.move([75,85]);await delay(280);await b.stable();
      const png=await b.shot(), img=screenPng(png);
      assert.deepEqual([img.width,img.height],[w,h]);
      const tag=`op-${w}-${theme}-${state}-${scale}`;
      await writeFile(join(out,tag+'.png'),Buffer.from(png,'base64'));
      const measure=countColors(img);
      all.push({tag,theme,state,zoom:await label(),...measure});
      const expected=fixture===authored?'#244A79':(theme==='dark'?'#18181B':'#F6F6F6');
      if(mode==='verify' || fixture===authored) {
        assert.equal(measure.color,expected,tag);
        assert.deepEqual(measure.outliers,[],tag+' no decorative dots');
      } else {
        assert.equal(measure.color,theme==='dark'?'#18181B':'#F3F3F3',tag);
        assert.equal(measure.outliers.reduce((a,[,n])=>a+n,0),{50:512,100:128,200:96}[scale],tag);
      }
      return img;
    };
    if((await by(3010)).point[0]>100) await tap(3010);
    await until(async()=> (await by(3010)).point[0]<40,'sidebar collapsed');
    if(fixture===authored) {
      await zoom(100);await sample('authored',100);
      return;
    }
    for(const n of [50,100,200]) {
      await zoom(n);await sample('empty',n);
    }
    await zoom(100);
    await b.click([w/2-60,h/2-40]);
    await b.key('r','KeyR');
    await b.drag([w/2-60,h/2-40],[w/2+60,h/2+40]);
    const children=await until(async()=>{
      const {document}=await get(base,'/api/mcp/document');
      return document.pages[0].children.length && document.pages[0].children;
    },'saved shape data');
    assert.equal(children.length,1);
    assert.equal(children[0].type,'rectangle');
    assert.deepEqual([children[0].width,children[0].height],[120,80]);
    await b.key('Escape');
    await b.click([160,450]);
    await until(async()=> !(await nodes()).some(n=>n.id===2010),'shape deselected');
    await delay(300);
    for(const n of [50,100,200]) {
      await zoom(n);
      const img=await sample('shaped',n);
      if(n===100) assert.equal('#'+img.pixel(w/2,h/2).toString('hex').toUpperCase(),children[0].fill[0].color.toUpperCase());
    }
  }),fixture);
}
await writeFile(join(out,'pixels.json'),JSON.stringify({mode,digest,crop,all},null,2)+'\n');
