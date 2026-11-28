#!/usr/bin/env node
// Additional R109 Pen evidence. No edits until the disposable browser is offline.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';

const here=dirname(fileURLToPath(import.meta.url));
const r107=process.env.R109_R107_DIR??resolve(here,'../r107-move-selection');
const {browser,fixture,out} = {browser:'https://app.pen.dev/', fixture:process.argv[3], out:process.argv[2]};
const viewport=({wide:[1298,1029,2],narrow:[820,900,2]})[process.argv[4]??'wide'];
assert(out && viewport && ['rectangles','mixed'].includes(fixture),'Usage: node reference.mjs OUT rectangles|mixed [wide|narrow]');
const dir=resolve(out,`${fixture}-${viewport[0]}`);
const {withChrome,until,button,mid,tap,ui,stable,screenPng,canvasInk,selectedTextBox,cachePenFont,setPenField,installAudit,cursorAt,assetRefs,cursorSprites}=await import(pathToFileURL(join(r107,'browser-lib.mjs')));
const [w,h,d]=viewport;
const mixed=fixture==='mixed';
await mkdir(dir,{recursive:true});

await withChrome(async b=>{
  await b.size(w,h,d);
  assert(!(await b.cdp('Page.navigate',{url:browser})).errorText);
  await until(()=>b.js(String.raw`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText) && /untitled\.pen/i.test(document.body.innerText) && !!document.querySelector('[aria-label="Move"]')`).catch(()=>false),'anonymous blank Pen',45000);
  const font=await cachePenFont(b);
  assert.equal(await b.js('navigator.onLine'),false);
  await installAudit(b);
  const mod=await b.js('navigator.platform.includes("Mac")')?4:2;
  const key=(name,code=name,m=0)=>b.key(name,code,m);
  const shift=on=>b.cdp('Input.dispatchKeyEvent',{type:on?'rawKeyDown':'keyUp',key:'Shift',code:'ShiftLeft',windowsVirtualKeyCode:16,modifiers:on?8:0});
  const blankOutside=[100,173];
  const sorted=ns=>[...ns].sort((a,b)=>a.id.localeCompare(b.id));
  const count=async()=>{
    const u=await ui(b);
    return u.status?Number(u.status[0]):u.fields.some(e=>e.near==='X')?1:0;
  };
  const image=async tag=>{
    await stable(b,50);
    const png=await b.shot();
    if(tag)await writeFile(join(dir,tag+'.png'),Buffer.from(png,'base64'));
    return screenPng(png);
  };
  const rectPoint=bb=>[(bb[0]+bb[2])/2,(bb[1]+bb[3])/2];
  const first=pc=>rectPoint(pc.rectangles[0]);
  const second=pc=>rectPoint(mixed?pc.textInk.box:pc.rectangles[1]);
  async function pair(pc){
    await b.click(blankOutside); await b.click(first(pc));
    await b.click(second(pc),{modifiers:8});
    await until(async()=>await count()===2,'two selected');
  }
  async function author(pc){
    if(await count()!==2)await pair(pc);
    const index=await b.js('r107.copies.length');
    await b.click(first(pc),{button:'right'});
    await b.move(mid((await button(b,'Copy as','menuitem')).box));
    await button(b,'Copy as JSON','menuitem');
    await stable(b,130);
    await tap(b,'Copy as JSON','menuitem');
    const receipt=await until(()=>b.js(`r107.copies[${index}]`),'trusted Copy as JSON');
    assert(receipt.activation);
    await until(async()=>!(await ui(b)).buttons.some(e=>e.role==='menuitem'),'copy menu closed');
    await stable(b,90);
    const nodes=JSON.parse(receipt.items[0].data);
    assert.equal(nodes.length,2);
    return sorted(nodes);
  }
  const draw=async(p,q)=>{await key('r','KeyR');await b.drag(p,q,{steps:6});};
  if((await ui(b)).rows.length)await tap(b,'Sidebar');
  const xy=async(x,y)=>{await setPenField(b,'X',String(x),mod);await setPenField(b,'Y',String(y),mod);};
  const a=[Math.round(w/2)-170,Math.round(h/2)-132];
  await draw(a,[a[0]+100,a[1]+60]);
  await xy(-196,-132);await key('v','KeyV');await b.click(blankOutside);
  const aa=canvasInk(await image(),viewport).rectangles[0];
  const p=[aa[0]+131,aa[1]+80];
  if(mixed){
    await key('t','KeyT');await b.click(p);
    await b.cdp('Input.insertText',{text:'R107 auto'});
    await key('Escape');await key('v','KeyV');await b.click([p[0]+10,p[1]+8]);
    await xy(-65,-52);
    await setPenField(b,f=>/^(?:FFFFFF|000000)$/i.test(f.value)&&f.near==='','F27D98',mod);
  } else {await draw(p,[p[0]+58,p[1]+40]);await xy(-65,-52);}
  await key('v','KeyV');await b.click(blankOutside);
  const ink=canvasInk(await image('original'),viewport);
  await b.click(second(ink));
  const secondBox=mixed?selectedTextBox(await image(),p,d,'pen'):ink.rectangles[1];
  const [l,t]=ink.rectangles[0], [,,r,z]=secondBox;
  const union=[l,t,r,z];
  const points={tl:[l,t],tr:[r,t],br:[r,z],bl:[l,z],top:[(l+r)/2,t],right:[r,(t+z)/2],bottom:[(l+r)/2,z],left:[l,(t+z)/2],blank:[l+112,t+66]};
  await pair(ink);
  const original=await author(ink);
  const report={fixture,viewport,font,union,points,original,threshold:[],resize:[],hit:{},cancel:[]};
  async function drag(from,delta,withShift,tag,escape=false){
    await pair(ink);
    const start=await b.js('r107.events.length');
    if(withShift)await shift(true);
    let held;
    await b.drag(from,[from[0]+delta[0],from[1]+delta[1]],{modifiers:withShift?8:0,steps:delta[0]===0&&delta[1]===0?1:6,mid:async()=>{
      held={selection:await count(),ink:canvasInk(await image(tag && tag+'-held'),viewport)};
      if(escape){await key('Escape');await stable(b,100);}
    }});
    if(withShift)await shift(false);
    const released={selection:await count(),ink:canvasInk(await image(tag && tag+'-released'),viewport)};
    const end=await b.js('r107.events.length');
    const nodes=await author(released.ink);
    const changed=JSON.stringify(nodes)!==JSON.stringify(original);
    if(changed){
      await key('z','KeyZ',mod);await stable(b,100);
      assert.deepEqual(await author(canvasInk(await image(),viewport)),original,'one Undo restored exact author nodes');
    }
    return {from,delta,shift:withShift,held,released,nodes,changed,events:[start,end]};
  }

  if (!mixed) {
    for(const withShift of [false,true])for(const delta of [[0,0],[1,0],[2,0],[3,0],[4,0],[5,0],[6,0],[7,0],[1,1],[2,2],[3,3],[4,4]]) {
      const record=await drag(points.blank,delta,withShift,false);
      report.threshold.push(record);
      console.log('threshold',withShift,delta,record.changed,record.released.selection);
    }
    await pair(ink);
    const axes={tl:[1,1],tr:[-1,1],br:[-1,-1],bl:[1,-1],top:[0,1],right:[-1,0],bottom:[0,-1],left:[1,0]};
    for(const [name,[dx,dy]] of Object.entries(axes)){
      const [x,y]=points[name];
      const samples=[];
      for(const v of [-13,-11,-9,-8,-7,-6,-5,-4,-3,-2,-1,0,1,2,3,4,5,6,7,8,9,11,13]){
        const hit=await cursorAt(b,[x+v*dx,y+v*dy]);
        samples.push({along:v,cursor:hit.canvas});
      }
      report.hit[name]=samples;
    }
    const [x,y]=points.br;
    for(const [label,axis] of [['br-x',[1,0]],['br-y',[0,1]]]){
      report.hit[label]=[];
      for(const v of [-12,-9,-7,-6,-5,-4,-3,-2,0,2,3,4,5,6,7,9,12]){
        const hit=await cursorAt(b,[x+v*axis[0],y+v*axis[1]]);
        report.hit[label].push({along:v,cursor:hit.canvas});
      }
    }
  }
  const scenarios=[['tl',[38,24],false],['tl',[-32,-22],false],['br',[20,54],true],['br',[-52,-29],true],
    ['left',[31,12],false],['right',[42,11],true],['bottom',[13,31],false],['top',[12,-24],true]];
  for(const [i,[side,delta,withShift]] of scenarios.entries()){
    const record={side,...await drag(points[side],delta,withShift,`${i}-${side}`)};
    report.resize.push(record);
    console.log(side,delta,withShift,record.nodes.map(n=>[n.x,n.y,n.width,n.height,n.textGrowth]));
  }
  if(!mixed)for(const side of ['blank','br'])report.cancel.push({side,...await drag(points[side],[35,22],false,'escape-'+side,true)});
  report.events=await b.js('r107.events');
  assert(report.events.every(e=>e.trusted&&!e.online));
  report.assets=assetRefs(b.events);
  for(const item of report.assets.filter(a=>a.url.includes('/page-')||a.url.endsWith('.wasm'))){
    const body=await b.cdp('Network.getResponseBody',{requestId:item.requestId});
    const {createHash}=await import('node:crypto');
    item.bodySha256=createHash('sha256').update(Buffer.from(body.body,body.base64Encoded?'base64':'utf8')).digest('hex');
  }
  await mkdir(join(dir,'cursors'),{recursive:true});
  for(const [hash,bytes] of cursorSprites)await writeFile(join(dir,'cursors',hash+'.png'),bytes);
  await writeFile(join(dir,'reference.json'),JSON.stringify(report,null,2)+'\n');
});
