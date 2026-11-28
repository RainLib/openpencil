#!/usr/bin/env node
// Public, anonymous editor evidence. No login, file or message is submitted.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [dir,size='wide']=process.argv.slice(2);
const view={wide:[1298,1029,2],narrow:[820,900,2]}[size];
assert(dir && view,'Usage: node pen-reference.mjs /new-output wide|narrow');
const [w,h,dpr]=view, out=resolve(dir);
const center=([x,y,a,b])=>[x+a/2,y+b/2];
await mkdir(out,{recursive:true});

await withChrome(async b=>{
  await b.size(...view);
  const nav=await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
  assert(!nav.errorText,nav.errorText);
  await until(()=>b.js(`location.origin==='https://app.pen.dev' && /Sign In/.test(document.body.innerText)
    && /untitled\.pen/i.test(document.body.innerText) && document.querySelector('[aria-label="Move"]') &&
    !document.querySelector('[role="treeitem"]') ? true : false`).catch(()=>false),'fresh anonymous editor',25000);
  const identifier=()=>performance.getEntriesByType('resource').map(e=>new URL(e.name).pathname)
    .find(p=>/\/page-[a-z0-9]+\.js$/i.test(p))?.split('/').at(-1) ?? null;
  const asset=await b.js(`(${identifier})()`);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  await b.js(`window.r94Events=[];
    for(const type of ['pointerdown','pointerup','keydown','beforeinput','focusin'])
      addEventListener(type,e=>window.r94Events.push({type,key:e.key??null,trusted:e.isTrusted}),true);`);

  function inspect() {
    const round=v=>Math.round(v*100)/100;
    const box=e=>{const {x,y,width,height}=e.getBoundingClientRect();return [x,y,width,height].map(round);};
    const label=e=>e?.getAttribute('aria-label');
    const control=e=>{
      const a=box(e), at=document.elementFromPoint(a[0]+a[2]*.5,a[1]+a[3]*.5);
      let opacity=1;
      for(let n=e;n&&n!==document.body;n=n.parentElement) opacity*=Number(getComputedStyle(n).opacity);
      return {box:a,label:label(e),opacity:round(opacity),hit:e.contains(at)};
    };
    const edit=[...document.querySelectorAll('[contenteditable="true"]')].find(e=>{
      const a=box(e);return a[2]>0 && a[0]>=-1 && a[1]>innerHeight*.5;
    });
    let dock=null;
    for(let n=edit;n&&n!==document.body;n=n.parentElement){
      const style=getComputedStyle(n), a=box(n);
      if(a[2]>=110 && a[3]>=36 && parseFloat(style.borderRadius)>=10 && /^rgb\(/.test(style.backgroundColor)){
        dock={box:a,radius:style.borderRadius,bg:style.backgroundColor};break;
      }
    }
    const buttons=[...document.querySelectorAll('button')];
    const by=name=>{const e=buttons.find(e=>label(e)===name);return e?control(e):null;};
    const ahead=buttons.filter(e=>{const a=box(e);return a[0]>innerWidth-59&&a[1]>=56&&a[1]<85&&a[2]>18;});
    const context=edit?.innerText?.trim().replace(/\s+/g,' ').slice(0,180) ?? null;
    return {view:[innerWidth,innerHeight,devicePixelRatio],dock,editor:edit?box(edit):null,
      context,focused:edit===document.activeElement,add:by('Add to context'),send:by('Send message'),
      zoom:['Zoom Out','Zoom level','Zoom In'].map(by),sidebar:by('Sidebar'),inspector:ahead.map(control),
      openLayerList:!!document.querySelector('[role="treeitem"]')};
  }
  const measure=()=>b.js(`(${inspect})()`);
  const captures={};
  const take=async (tag,save=true)=>{
    await delay(300);await b.stable();
    const v=await measure();assert(v.dock?.box[2]>0,tag+' visible Pen input bar');
    captures[tag]=v;
    if(save) await writeFile(join(out,tag+'.png'),Buffer.from(await b.shot(),'base64'));
    return v;
  };
  const tap=async name=>{
    const node=(await measure())[name];assert(node?.box,name+' exists');await b.click(center(node.box));
  };
  const panel=async()=>{
    const node=(await measure()).inspector.find(e=>e.hit);
    assert(node,'right Inspector disclosure exists');await b.click(center(node.box));
  };
  const write=async error=>writeFile(join(out,'pen.json'),JSON.stringify({size,view,asset,captures,
    input:(await b.js('window.r94Events ?? []')).length,error},null,2)+'\n');
  try {
    await take('blank');
    if(size==='wide') {
      for(const sw of [560,650,720,800,880,960,1024]) {
        await b.size(sw,h,dpr);
        await take(`blank-${sw}`,false);
      }
      await b.size(...view);await b.stable();
    }
    const from=[Math.round(w*.43),Math.round(h*.36)], to=[from[0]+100,from[1]+60];
    await b.click(from);await b.key('r','KeyR');await b.drag(from,to);
    const selected=await take('move');
    assert(selected.context?.includes('Rectangle'));
    await panel();await take('move-inspector-closed');
    await panel();await take('move-inspector-open');
    if(size==='wide') {
      await b.size(w,1360,dpr);await take('move-tall-window',false);
      await b.size(...view);await b.stable();
    }
    await b.key('k','KeyK');await take('scale');
    await tap('sidebar');await take('scale-sidebar-open');
    await tap('sidebar');await take('scale-sidebar-closed');
    const editor=(await measure()).editor;
    assert(editor,'text box visible');await b.click(center(editor));
    const focus=await take('focused');assert(focus.focused);
    await b.cdp('Input.insertText',{text:'R94 local draft'});
    const typed=await take('draft');assert(typed.context?.includes('R94 local draft'));
    for(const count of [2,3,4]) {
      await b.key('Enter','Enter',8);
      await b.cdp('Input.insertText',{text:`Line ${count}`});
      const lines=await take(`draft-${count}-lines`,count===2);
      assert(lines.context?.includes(`Line ${count}`));
    }
    await b.click([w*.48,h*.7]);
    const blurred=await take('draft-blurred');assert(!blurred.focused);
    await write(null);
  } catch (error) {
    await write(String(error));throw error;
  }
});
