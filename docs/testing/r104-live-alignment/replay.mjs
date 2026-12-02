#!/usr/bin/env node
// Observe canonical edits through the running editor, not a mutation endpoint.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual as equal} from 'node:util';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [bundle,outArg,mode='verify']=process.argv.slice(2);
assert(bundle&&outArg&&['baseline','verify'].includes(mode),'Usage: node replay.mjs PACKAGE OUT [baseline|verify]');
const out=resolve(outArg), hash=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
const names=['Align left','Align center','Align right','Align top','Align middle','Align bottom'];
const labels={r:'R104 Rectangle',t:'R104 Text',u:'R104 Unselected'};
const point=([x,y,r,t])=>[(x+r)/2,(y+t)/2];
const axes=(i)=>[i<3?0:1,(i%3)/2];
const expected=(boxes, i)=>{
  const [axis,f]=axes(i);
  const lo=Math.min(...boxes.map(b=>b[axis])), hi=Math.max(...boxes.map(b=>b[axis]+b[axis+2]));
  return boxes.map(b=>b.slice(0,2).map((v,k)=>k===axis?lo+(hi-lo-b[k+2])*f:v));
};
const close=(a,b)=>a.length===b.length&&a.every((v,i)=>v.every((value,k)=>Math.abs(value-b[i][k])<0.015));
await mkdir(out,{recursive:true});

for(const [lane,w,h,rx,ry] of [['wide',1298,1029,-117,-216],['narrow',820,900,-83,-189]]) {
  for(const variant of ['auto-width','auto-height']){
    const stem=lane+'-'+variant;
    if(process.env.OPENPENCIL_R104_CASE&&stem!==process.env.OPENPENCIL_R104_CASE)continue;
    const file=join(out,stem+'.op');
    await writeFile(file,JSON.stringify({version:'1.0.0',pages:[{id:'r104-page',name:'Layout probes',children:[
      {type:'rectangle',id:'r',name:labels.r,x:rx,y:ry,width:107,height:62,fill:[{type:'solid',color:'#CCCCCC'}]},
      {type:'text',id:'t',name:labels.t,x:rx+140,y:ry+140,content:'Text for alignment',fontSize:16,
        textGrowth:variant==='auto-width'?'auto':'fixed-width',...(variant==='auto-height'?{width:68}:{}),
        fill:[{type:'solid',color:'#FFFFFF'}]},
      {type:'ellipse',id:'u',name:labels.u,x:rx-92,y:ry+184,width:28,height:30,fill:[{type:'solid',color:'#FF8767'}]},
    ]}]}));
    await withDaemon(bundle,false,(base,scratch)=>withChrome(b=>run(b,{base,scratch,stem,w,h,variant})),file);
  }
}

async function run(b,{base,scratch,stem,w,h,variant}){
  assert.notEqual(new URL(base).port,'4310');
  await b.size(w,h,2);
  assert(!(await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'})).errorText);
  const settle=async(ms=120)=>{await delay(ms);await b.stable();};
  const controls=()=>b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({id:Number(e.dataset.opA11yId),
    label:e.getAttribute('aria-label'),role:e.getAttribute('role'),bounds:e.dataset.opBounds.split(',').map(Number),
    disabled:e.getAttribute('aria-disabled'),focus:e===document.activeElement}))`);
  const find=async (key,role)=> (await controls()).find(c=>(c.id===key||c.label===key)&&(!role||c.role===role));
  const by=(key,role)=>until(()=>find(key,role),String(key),12000);
  const tap=async(key,role)=>b.click(point((await by(key,role)).bounds));
  const doc=async()=> (await get(base,'/api/mcp/document')).document;
  const nodes=d=>d.pages[0].children;
  const getNode=(d,id)=>nodes(d).find(n=>n.id===id);
  const pose=d=>['r','t'].map(k=>{const n=getNode(d,k);return [n.x,n.y];});
  const checkPose=(want,label)=>until(async()=>{
    const current=await doc();return close(pose(current),want)&&current;
  },label,8500);
  const select=ids=>until(async()=>equal((await get(base,'/api/mcp/selection')).selectedIds,ids),'selection '+ids);
  const shot=async suffix=>{
    await b.move([w*.74,115]);await settle();
    const png=await b.shot();
    await writeFile(join(out,stem+'-'+suffix+'.png'),Buffer.from(png,'base64'));
    return screenPng(png);
  };
  const sidebar=async open=>{
    if(Boolean(await find(labels.r,'treeitem'))!==open)await tap('Sidebar');
    await until(async()=>Boolean(await find(labels.r,'treeitem'))===open,'sidebar '+open);
    await settle(370);
  };
  const multiKey=await b.js('navigator.platform.includes("Mac")')?4:2;
  const pick=async(...ids)=>{
    await sidebar(true);
    for(const [i,id] of ids.entries()){
      await b.click(point((await by(labels[id],'treeitem')).bounds),{modifiers:i?multiKey:0});
      await select(ids.slice(0,i+1));
    }
    await sidebar(false);await settle();
  };
  const undo=async original=>{
    await b.key('z','KeyZ',2);
    await until(async()=>equal(await doc(),original),'one Undo restores original document',8500);
    await settle();
  };
  const freeze=async original=>{
    await pick('t');
    const [left,top]= (await by(2000)).bounds;
    // R21's live Inspector resize strip. This commits the layout size and
    // is immediately undone, keeping both automatic axes authored as absent.
    await b.click([left+16+2.5*191/3,top+394]);
    const resolved=await until(async()=>{
      const n=getNode(await doc(),'t');
      return n.textGrowth==='fixed-width-height'&&Number.isFinite(n.width)&&Number.isFinite(n.height)&&n;
    },'live dimensions frozen by actual Fixed size control',8500);
    await undo(original);
    return [resolved.width,resolved.height];
  };
  await by(labels.r,'treeitem');
  await b.js(`window.r104=[];for(const t of ['pointerdown','pointerup','keydown','beforeinput','focusin'])
    addEventListener(t,e=>r104.push({t,key:e.key??null,trusted:e.isTrusted}),true)`);
  await sidebar(false);await b.key('1','Digit1',8);await settle(230);await b.key('0','Digit0',2);await settle();
  const original=await doc();
  const [width,height]=await freeze(original);
  assert(width>20&&height>10&&Number.isFinite(width)&&Number.isFinite(height));
  assert((variant==='auto-height')===(width===68));
  assert(!Object.hasOwn(getNode(original,'t'),'height'));
  const bounds=()=>[['r',107,62],['t',width,height]].map(([id,ww,hh])=>{
    const n=getNode(original,id);return [n.x,n.y,ww,hh];
  });
  // At the same 100% camera a single selection never paints a floating
  // alignment rail. The test shapes also stay outside this top band.
  const seed=await shot('single');
  await pick('r','t');
  const pair=await shot('pair');
  const rail=[(w-229-268)/2,68,268,36];
  let oldPixels=0;
  for(let y=rail[1]*2;y<(rail[1]+rail[3])*2;y++)for(let x=rail[0]*2;x<(rail[0]+rail[2])*2;x++)
    if(!seed.pixel(x,y).equals(pair.pixel(x,y)))oldPixels++;
  const results=[];
  let trustedEvents;
  const verifyEvents=async minimum=>{
    const events=await b.js(`r104.filter(e=>['pointerdown','pointerup','keydown','beforeinput'].includes(e.t))`);
    assert(events.length>=minimum&&events.every(e=>e.trusted),`trusted input evidence ${JSON.stringify(events)}`);
    return events.length;
  };
  if(mode==='baseline'){
    assert(oldPixels>3000,'legacy rail remains visible');
    assert.deepEqual((await controls()).filter(c=>names.includes(c.label)),[]);
    for(const [i,slot] of [[2,80],[5,178]]){
      await b.click([rail[0]+slot,86]);
      const actual=await until(async()=>{const d=await doc();return !equal(d,original)&&d;},`legacy ${names[i]}`);
      assert.equal(close(pose(actual),expected(bounds(),i)),variant==='auto-height'&&i===2,
        'legacy only reads the authored axes');
      results.push({name:names[i],actual:pose(actual),expected:expected(bounds(),i)});
      await undo(original);
    }
    trustedEvents=await verifyEvents(20);
  }else{
    assert.equal(oldPixels,0,'former rail must stay empty');
    const buttons=await Promise.all(names.map(n=>by(n,'button')));
    assert.deepEqual(buttons.map(c=>[c.bounds[1],c.bounds[3]-c.bounds[1],c.disabled]),names.map(()=>[129,24,null]));
    const check=async(i,start=original,startBounds=bounds())=>{
      const want=expected(startBounds,i);
      const actual=await checkPose(want,names[i]);
      const restoredCoordinates=structuredClone(actual);
      for(const id of ['r','t'])Object.assign(getNode(restoredCoordinates,id),{x:getNode(start,id).x,y:getNode(start,id).y});
      assert.deepEqual(restoredCoordinates,start,'only the two root positions changed');
      return {name:names[i],actual:pose(actual),expected:want,doc:actual};
    };
    for(const [i,label] of names.entries()){
      await select(['r','t']);await tap(label,'button');
      const {doc:edited,...receipt}=await check(i);results.push(receipt);
      if(i===0){
        // A repeated already-aligned action may take focus, not history.
        await tap(label,'button');await settle(180);assert.deepEqual(await doc(),edited);
        await b.key('Tab','Tab');await until(async()=> (await by(names[1])).focus,'Tab to centre');
        await b.key('Enter','Enter');
        const centred=bounds().map((box,j)=>[...pose(edited)[j],...box.slice(2)]);
        const {doc:_,...second}=await check(1,edited,centred);results.push({...second,keyboard:true});
        await undo(edited);
      }
      if(i===2||i===5)await shot('result-'+i);
      await undo(original);
    }
    await b.click([w-34,72]);
    await until(async()=>!await find(names[2],'button'),'collapsed Inspector');
    await settle(400);
    await b.click([(w-268)/2+80,86]);
    const {doc:_,...fallback}=await check(2);
    results.push({...fallback,collapsed:true});
    await undo(original);
    await b.click([w-22,72]);await by(names[2],'button');

    for(const [axis,label] of ['Distribute horizontally','Distribute vertically'].entries()){
      await pick('r','t','u');await sidebar(true);
      await select(['r','t','u']);
      const unaffected=getNode(original,'u');
      const boxes=[...bounds(),[unaffected.x,unaffected.y,28,30]];
      const centers=boxes.map((rect,index)=>({index,center:rect[axis]+rect[axis+2]/2})).sort((a,b)=>a.center-b.center);
      const middle=centers[1],target=(centers[0].center+centers[2].center)/2;
      const want=structuredClone(original),node=nodes(want)[middle.index];
      node[axis===0?'x':'y']+=target-middle.center;
      await b.click(point((await by(labels.r,'treeitem')).bounds),{button:'right'});
      await settle(200);
      await tap(label,'menuitem');
      const positions=d=>nodes(d).map(n=>[n.x,n.y]);
      const actual=await until(async()=>{const d=await doc();return close(positions(d),positions(want))&&d;},
        label+' uses live centres',8500);
      assert.deepEqual(actual,want,label+' preserves other authored fields');
      results.push({name:label,node:node.id,position:[node.x,node.y],context:true});
      await undo(original);
    }
    if(variant==='auto-height'){
      await pick('t');
      const [left,top]=(await by(2000)).bounds;
      await b.click([left+67,top+326]);
      await until(()=>b.js(`document.activeElement.id==='op-ime-input'`),'active text Width');
      await b.key('a','KeyA',2);await b.cdp('Input.insertText',{text:'180'});await b.key('Enter','Enter');
      const changed=await until(async()=>{const d=await doc();return getNode(d,'t').width===180&&d;},'live width reflow');
      const [wide,short]=await freeze(changed);assert(wide===180&&short<height,'text reflow changes height');
      await pick('r','t');await tap(names[5],'button');
      const {doc:_,...reflow}=await check(5,changed,[bounds()[0],[...pose(changed)[1],wide,short]]);
      results.push({...reflow,reflow:[wide,short]});
      await undo(changed);await undo(original);
    }
    await pick('r','t');await tap(names[5],'button');
    const {doc:edited}=await check(5);
    const since=b.events.length;
    await tap(43540);await tap('Save','menuitem');
    const save=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
      new URL(e.params.response.url).pathname==='/api/file/save'),'real bound Save');
    assert.equal(save.params.response.status,200);
    const persisted=JSON.parse(await readFile(scratch,'utf8'));
    assert.deepEqual(nodes(persisted),nodes(edited),'disk retains automatic axes');
    trustedEvents=await verifyEvents(40);
    await b.cdp('Page.reload',{ignoreCache:true});
    await by(labels.r,'treeitem');
    assert.deepEqual(nodes(await doc()),nodes(edited),'saved nodes survive a cold editor mount');
  }
  const result={hash,mode,stem,bounds:bounds(),oldPixels,results,trustedEvents,saved:mode==='verify'};
  await writeFile(join(out,stem+'.json'),JSON.stringify(result,null,2)+'\n');
  console.log(JSON.stringify({stem,mode,boxes:bounds(),oldPixels,moves:results.length,right:results.find(r=>r.name===names[2])}));
}
