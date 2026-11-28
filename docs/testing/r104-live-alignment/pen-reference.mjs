#!/usr/bin/env node
// Real alignment actions on authored scratch text in the anonymous Pen UI.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [out,lane='wide']=process.argv.slice(2);
assert(out&&['wide','narrow'].includes(lane),'Usage: node pen-reference.mjs OUT [wide|narrow]');
const [w,h]=lane==='wide'?[1298,1029]:[820,900];
const targets=['Rectangle','Text for alignment'];
const names=['Align left','Align center','Align right','Align top','Align middle','Align bottom'];
const center=([x,y,width,height])=>[x+width/2,y+height/2];
const readButton=(label)=>{
  const e=Array.from(document.querySelectorAll('button,[role=button]')).find(node=>{
    const r=node.getBoundingClientRect();
    return r.width>0&&r.height>0&&r.x>=0&&r.y>=0&&r.x<innerWidth&&r.y<innerHeight&&
      (node.getAttribute('aria-label')??(node.title||node.innerText.trim()))===label;
  });
  if(!e) return null;
  const r=e.getBoundingClientRect();
  return {label,box:[r.x,r.y,r.width,r.height],disabled:e.disabled||e.getAttribute('aria-disabled')==='true',tab:e.tabIndex};
};
await mkdir(out,{recursive:true});
await withChrome(async b=>{
  await b.size(w,h,2);
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await until(()=>b.js(`location.origin==='https://app.pen.dev'&&/Sign In/.test(document.body.innerText)&&
    /untitled\\.pen/i.test(document.body.innerText)&&Boolean(document.querySelector('[aria-label="Move"]'))&&
    !document.querySelector('[role=treeitem]')`).catch(()=>false),'empty anonymous Pen',30000);
  const modules=await b.js(`performance.getEntriesByType('resource').map(e=>e.name)
    .filter(x=>x.includes('/page-')&&x.endsWith('.js')).map(x=>new URL(x).pathname.split('/').at(-1))`);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  const mod=await b.js('navigator.platform.includes("Mac")')?4:2;
  await b.js(`window.r104=[];for(const t of ['pointerdown','pointerup','keydown','beforeinput','focusin'])
    addEventListener(t,e=>r104.push({t,key:e.key??null,trusted:e.isTrusted}),true);`);
  const settle=async(ms=160)=>{await delay(ms);await b.stable();};
  const btn=label=>b.js(`(${readButton})(${JSON.stringify(label)})`);
  const tap=async label=>{await b.click(center((await until(()=>btn(label),label)).box));await settle();};
  const shot=async name=>writeFile(join(out,`${lane}-${name}.png`),Buffer.from(await b.shot(),'base64'));
  const row=label=>b.js(`(() => {
    const e=Array.from(document.querySelectorAll('[role=treeitem]')).find(n=>
      n.getAttribute('aria-label')===${JSON.stringify(label)}||n.innerText.trim()===${JSON.stringify(label)});
    if(!e)return null;const r=e.getBoundingClientRect();return {box:[r.x,r.y,r.width,r.height],selected:e.getAttribute('aria-selected')==='true'};
  })()`);
  const pick=async(label,add=false)=>{
    const hit=await until(()=>row(label),label+' layer');
    await b.click(center(hit.box),{modifiers:add?mod:0});
    await settle();
  };
  const inputs=()=>b.js(`Array.from(document.querySelectorAll('input')).flatMap(e=>{
    const r=e.getBoundingClientRect(), nearby=e.parentElement.innerText.trim();
    if(r.x<innerWidth-234||r.y<60||r.width===0||r.height===0||r.y+r.height>innerHeight)return [];
    return [{nearby,aria:e.getAttribute('aria-label'),value:e.value,box:[r.x,r.y,r.width,r.height],disabled:e.disabled}];
  })`);
  const field=async name=>until(async()=>(await inputs()).find(i=>i.nearby===name||i.aria===name),`Inspector ${name}`);
  const numbers=async()=>Promise.all(['X','Y','W','H'].map(async key=>{
    const v=(await field(key)).value;
    const n=Number(v.replaceAll(',',''));
    assert(Number.isFinite(n)&&v.length>0,`${key}=${v}`);
    return n;
  }));
  const boxes=async()=>{
    const data=[];
    for(const label of targets){await pick(label);data.push(await numbers());}
    return data;
  };
  const pair=async()=>{
    await pick(targets[0]);await pick(targets[1],true);
    await until(async()=> (await row(targets[0])).selected&&(await row(targets[1])).selected,'both selected');
  };
  const width=async n=>{
    const input=await field('W');assert(!input.disabled);
    await b.click(center(input.box));await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text:String(n)});
    await b.key('Enter','Enter');await settle(250);
    assert.equal((await field('W')).value,String(n));
  };
  const dx=Math.round(w*.43),dy=Math.round(h*.29);
  await b.click([dx,dy]);
  await b.key('r','KeyR');await b.drag([dx,dy],[dx+107,dy+62]);
  await b.key('t','KeyT');await b.click([dx+140,dy+140]);await settle(220);
  const authorFocus=await b.js(`({tag:document.activeElement.tagName,edit:document.activeElement.isContentEditable})`);
  await b.cdp('Input.insertText',{text:targets[1]});
  await settle();await b.key('Escape','Escape');await b.key('v','KeyV');await settle();
  if(!await btn('Layers'))await tap('Sidebar');
  await settle(350);
  await tap('Layers');await settle(350);
  if(!await row(targets[1])&&await row('Text'))targets[1]='Text';
  await shot('authored');
  try { await until(()=>row(targets[1]),'authored Auto width text'); }
  catch(error) {
    const visible=await b.js(`Array.from(document.querySelectorAll('[role=treeitem]')).map(n=>({name:n.getAttribute('aria-label'),text:n.innerText}))`);
    throw Error(JSON.stringify({authorFocus,visible}),{cause:error});
  }
  assert.equal(await b.js('document.querySelectorAll("[role=treeitem]").length'),2);
  await pick(targets[1]);
  assert(await btn('Auto width'));
  const lanes=[];
  for(const variant of ['auto-width','auto-height']){
    if(variant==='auto-height'){
      await pick(targets[1]);await tap('Auto height');await width(68);
    }
    const start=await boxes();
    assert(start.every(b=>b[2]>0&&b[3]>0));
    const moves=[];
    for(const [i,label] of names.entries()){
      await pair();
      const controls=await Promise.all(names.map(btn));
      assert(controls.every(c=>c&&c.tab===0&&!c.disabled&&c.box[1]===129&&c.box[3]===24));
      if(i===0)await shot(variant+'-controls');
      await tap(label);
      const focus=await b.js(`document.activeElement.getAttribute('aria-label')`);
      assert.equal(focus,label);
      if(i===0){
        await b.key('Tab','Tab');
        assert.equal(await b.js(`document.activeElement.getAttribute('aria-label')`),names[1]);
      }
      const after=await boxes();
      if(i===2||i===5)await shot(variant+'-'+i);
      await b.key('z','KeyZ',mod);await settle(270);
      const undone=await boxes();
      assert.deepEqual(undone,start,'one actual Undo restored both boxes');
      const axis=i<3?0:1, factor=(i%3)/2;
      const a=Math.min(...start.map(v=>v[axis])), z=Math.max(...start.map(v=>v[axis]+v[axis+2]));
      const expected=a+(z-a)*factor;
      for(const [j,value] of after.entries()){
        assert(Math.abs(value[axis]+value[axis+2]*factor-expected)<=1,`${label} on ${variant}: ${JSON.stringify({expected,start,after})}`);
        assert.deepEqual([value[1-axis],value[2],value[3]],[start[j][1-axis],start[j][2],start[j][3]]);
      }
      moves.push({label,after,undone,focus,controls: i===0 ? controls : undefined});
    }
    lanes.push({variant,start,moves});
    await writeFile(join(out,lane+'.json'),JSON.stringify({size:[w,h,2],modules,lanes},null,2)+'\n');
    console.log(JSON.stringify({lane,variant,start,right:moves[2].after,bottom:moves[5].after}));
  }
  const events=await b.js('r104');
  assert(events.length>120&&events.every(e=>e.trusted));
  await writeFile(join(out,lane+'.json'),JSON.stringify({size:[w,h,2],modules,lanes,trustedEvents:events.length},null,2)+'\n');
});
