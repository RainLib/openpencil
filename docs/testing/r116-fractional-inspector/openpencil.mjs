#!/usr/bin/env node
// Drive only trusted pointer/keyboard input against a private document daemon.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {withPaintProbe} from './paint-probe.mjs';

const [pkg,output,mode='verify',widthArg='1298',fontPath]=process.argv.slice(2);
assert(pkg&&output&&['baseline','verify'].includes(mode)&&['1298','931'].includes(widthArg),
  'Usage: node openpencil.mjs PACKAGE OUTPUT [verify|baseline] [1298|931] [PEN_INTER_TTF]');
const out=resolve(output), viewport=[Number(widthArg),1029,2];
const original=fileURLToPath(new URL('fixture.op',import.meta.url));
const wasm=join(pkg,'op_host_web_bg.wasm');
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const wasmSha256=hash(await readFile(wasm));
const result={wasmSha256,mode,viewport,steps:[]};
await mkdir(out,{recursive:true});

const needle='/api/mcp/document';
const node=doc=>doc.pages[0].children.find(n=>n.id==='geometry');
const current=async base=>node((await get(base,needle)).document);
const assertScratch=base=>assert(!['4310','4311'].includes(new URL(base).port));
const when=(base,predicate,name)=>until(async()=>{
  const n=await current(base);return predicate(n)&&n;
},name,8500).catch(async error=>{throw Error(error.message+' '+JSON.stringify(await current(base)),{cause:error});});
const mid=({box:[l,t,r,d]})=>[(l+r)/2,(t+d)/2];
const store=()=>writeFile(join(out,'openpencil.json'),JSON.stringify(result,null,2)+'\n');
const copy=join(out,'saved.op');

await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  const run=async paint=>{
  assertScratch(base);
  await b.size(...viewport);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(()=>{
    window.r116Inputs=[];
    for(const type of ['pointerdown','keydown','beforeinput'])document.addEventListener(type,e=>{
      if(e.isTrusted)window.r116Inputs.push({type,key:e.key??null,data:e.data??null,target:e.target.id});
    },true);
  })()`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const ui=()=>b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'),box:e.dataset.opBounds.split(',').map(Number)}))`);
  const lookup=(f,label)=>until(async()=> (await ui()).find(f),label,16000);
  const row=e=>e.role==='treeitem'&&e.label==='Fractional geometry';
  await b.click(mid(await lookup(row,'real copied layer')));
  await lookup(e=>row(e)&&e.selected==='true','layer selected by pointer');
  const fields={W:[67,326,'width'],H:[166,326,'height'],X:[67,204,'x'],Y:[166,204,'y']};
  const pane=()=>lookup(e=>e.id==='2000','live inspector');
  if(paint)result.paint={interSha256:await paint.font(),bridgeSha256:paint.bridgeSha256,frames:[]};
  if(paint)assert.equal(result.paint.interSha256,paint.expectedFont);
  const expectPaint=async (field,label,lines)=>{
    if(!paint)return;
    const {box:[l,t]}=await pane();
    const [dx,dy]=fields[field];
    const d=await current(base);
    const inspect=async()=>{
      const frame=await paint.frame();
      const labels=frame.filter(([, ,x,y,size])=>Math.abs(l+dx-x)<36&&Math.abs(t+dy-y)<13&&size<=14);
      const runs=frame.filter(([text,f,x,y,size])=>f==='Inter'&&size===16&&Math.abs(x-d.x)<0.02&&
        y>d.y&&y<d.y+68&&'alignment'.includes(text));
      return {labels,lines:[...new Map(runs.map(r=>[r[3],r[0]])).values()]};
    };
    const seen=await until(async()=>{
      const observed=await inspect();
      return observed.labels.some(r=>r[0]===label)&&(!lines||JSON.stringify(lines)===JSON.stringify(observed.lines))&&observed;
    },field+' painted '+label,6000).catch(async error=>{
      throw Error(error.message+' '+JSON.stringify(await inspect()),{cause:error});
    });
    result.paint.frames.push({field,label,width:d.width,runs:lines?seen.lines:null});
    await store();
  };
  const focus=async f=>{
    const {box:[l,t]}=await pane();
    const [dx,dy]=fields[f];
    await b.click([l+dx,t+dy]);
    return until(()=>b.js(`(()=>{
      const e=document.activeElement,r=e.getBoundingClientRect();
      return e.id==='op-ime-input'&&{dom:e.id,anchor:[r.x,r.y]};
    })()`),'real '+f+' input');
  };
  const blur=()=>until(()=>b.js('document.activeElement.id!=="op-ime-input"'),'property input returns focus');
  const edit=async (f,token,next,finish='Enter')=>{
    const start=await b.js('window.r116Inputs.length');
    const owner=await focus(f);
    await b.key('a','KeyA',2);
    await b.cdp('Input.insertText',{text:token});
    await b.key(finish);await blur();
    const key=fields[f][2];
    const doc=await when(base,n=>n[key]===next,f+' exact '+next);
    const trusted=await b.js(`window.r116Inputs.slice(${start})`);
    assert(trusted.some(e=>e.type==='beforeinput'&&e.data===token&&e.target==='op-ime-input'));
    assert(trusted.some(e=>e.type==='keydown'&&e.key===finish));
    result.steps.push({field:f,token,finish,owner,value:doc[key],width:doc.width,height:doc.height??null,trusted});
    await store();
    return doc;
  };
  const unchanged=async (f,previous)=>{
    await focus(f);await b.key('Enter');await blur();await b.stable();
    assert.deepEqual(await current(base),previous,'focus without typing must not write the rounded label');
  };
  const undo=async previous=>{
    await b.key('z','KeyZ',2);
    return when(base,n=>Object.keys(previous).every(k=>JSON.stringify(previous[k])===JSON.stringify(n[k]))&&
      Object.keys(previous).length===Object.keys(n).length,'one real Undo');
  };
  const fixed=async()=>{
    const {box:[l,t]}=await pane();
    await b.click([l+16+2.5*191/3,t+394]);
    return when(base,n=>n.textGrowth==='fixed-width-height'&&typeof n.height==='number','fixed size by pointer');
  };
  if(mode==='baseline'){
    await edit('W','67.99',6799);
    await fixed();
    await edit('H','42.25',4225);
    await edit('X','130.25',13025);
    await edit('Y','-12.75',-1275);
    return;
  }

  const initial=await current(base);
  const hasAutoHeight=n=>assert(n.textGrowth==='fixed-width'&&!Object.hasOwn(n,'height'));
  hasAutoHeight(await edit('W','67.99',67.99));
  await expectPaint('W','67.99',['alignme','nt']);
  await undo(initial);
  await expectPaint('W','68',['alignme','nt']);
  const precise=await edit('W','68.000001',68.000001);
  hasAutoHeight(precise);
  await expectPaint('W','68',['alignmen','t']);
  await unchanged('W',precise);
  await edit('W','73.75',68.000001,'Escape');
  assert.deepEqual(await current(base),precise);
  hasAutoHeight(await edit('W','68',68.000001));
  await expectPaint('W','68',['alignmen','t']);
  hasAutoHeight(await edit('W','69',69));
  await undo(precise);
  hasAutoHeight(await edit('W','68.01',68.01));
  await expectPaint('W','68.01',['alignmen','t']);
  hasAutoHeight(await edit('W','68.125',68.125));
  await expectPaint('W','68.13',['alignmen','t']);
  const last=await edit('W','68.123456',68.123456);
  hasAutoHeight(last);
  await expectPaint('W','68.12',['alignmen','t']);
  await unchanged('W',last);

  const box=await fixed();
  assert.equal(box.width,68.123456);
  await edit('H','42.125',42.125);
  await expectPaint('H','42.13');
  await undo(box);
  await edit('H','42.25',42.25);
  await edit('X','130.25',130.25);
  await expectPaint('X','130.25');
  const positioned=await edit('Y','-12.75',-12.75);
  await expectPaint('Y','-12.75');
  await unchanged('Y',positioned);
  const since=b.events.length;
  await b.click(mid(await lookup(e=>e.id==='43540','File menu')));
  await b.click(mid(await lookup(e=>e.role==='menuitem'&&e.label==='Save','Save')));
  const response=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
    new URL(e.params.response.url).pathname==='/api/file/save'),'Save response');
  assert.equal(response.params.response.status,200);
  const bytes=await readFile(file);
  assert.deepEqual(node(JSON.parse(bytes)),positioned);
  await writeFile(copy,bytes);
  result.saved={status:200,sha256:hash(bytes),node:positioned};
  await store();
  };
  if(!fontPath)await run(null);
  else await withPaintProbe(b,base,pkg,fontPath,run);
}),original);

if(mode==='verify')await withDaemon(pkg,false,async base=>{
  assertScratch(base);
  const reopened=await current(base);
  assert.deepEqual(reopened,result.saved.node,'cold daemon reopened the exact saved decimal values');
  result.reopened=reopened;
},copy);
assert.equal(hash(await readFile(wasm)),wasmSha256);
await store();
console.log(JSON.stringify({mode,viewport,wasmSha256,fields:result.steps.map(s=>[s.field,s.token,s.value]),
  saved:result.saved?.sha256}));
