#!/usr/bin/env node
// Real pointer, Inspector and keyboard input in a disposable warmed Pen tab.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {inWarmedGuest} from './pen-browser.mjs';
import {probes} from './probes.mjs';

const [out,filter]=process.argv.slice(2);
assert(out,'Usage: node pen.mjs OUTPUT [ID_PATTERN]');
const cases=probes.filter(s=>!filter||new RegExp(filter).test(s.id));
assert(cases.length);
await mkdir(out,{recursive:true});

function raster(png,dpr) {
  const im=screenPng(png), origin=8*dpr;
  // Only the deselected clip is scanned. No caret, stroke or handles can
  // contribute to this white-ink hull. Pixel bounds are not glyph advances.
  let x0=Infinity,y0=Infinity,x1=-Infinity,y1=-Infinity,pixels=0;
  for(let y=0;y<im.height;y++)for(let x=0;x<im.width;x++){
    const p=im.pixel(x,y);
    if(Math.min(...p)<128||Math.max(...p)-Math.min(...p)>13)continue;
    pixels++;x0=Math.min(x,x0);y0=Math.min(y,y0);x1=Math.max(x,x1);y1=Math.max(y,y1);
  }
  assert(pixels,'visible isolated text ink');
  return {bounds:[x0,y0,x1+1,y1+1].map(v=>(v-origin)/dpr),width:(x1+1-x0)/dpr,pixels};
}

await inWarmedGuest(out,2,async pen=>{
  const {b,guard,create,fields,set,key,capture,settle,warmAnchor}=pen;
  const {dpr}=pen.environment;
  const result={font:pen.font,environment:pen.environment,firstLoad:null,cases:[]};
  const write=()=>writeFile(join(out,'pen.json'),JSON.stringify(result,null,2)+'\n');
  const summary=f=>({width:Number(f.w?.value),height:Number(f.h?.value),widthReadOnly:f.w?.disabled,
    heightReadOnly:f.h?.disabled,size:Number(f.fontSize?.value),tracking:f.tracking?.value,
    leading:f.line?.value,style:f.styles});
  result.firstLoad=summary(await fields());
  await capture('first-load',warmAnchor,{width:196,height:64});
  await write();

  let anchor;
  const blank=[1042,320];
  const options={width:238,height:104};
  const current=(w,h)=>[anchor[0]+Math.max(2,Math.min(w/2,14)),anchor[1]+Math.min(h/2,9)];
  const select=async(w,h)=>{
    await guard();await b.click(current(w,h));await settle();
    await until(async()=> (await fields()).h,'the scratch text is visibly selected');
  };
  const visibleSelection=()=>b.js(`(()=>{
    const e=document.activeElement,s=getSelection();
    if(!e.isContentEditable||!s.rangeCount||!e.contains(s.focusNode))return null;
    const r=e.getBoundingClientRect(),g=s.getRangeAt(0),c=g.getBoundingClientRect();
    const before=document.createRange();before.selectNodeContents(e);before.setEnd(s.focusNode,s.focusOffset);
    const leaf=s.focusNode.nodeType===3?s.focusNode.parentElement:s.focusNode;
    const css=getComputedStyle(leaf);
    return {text:e.textContent,selected:s.toString(),collapsed:s.isCollapsed,offset:before.toString().length,
      caret:[c.x-r.x,c.y-r.y],rect:[r.x,r.y,r.width,r.height],style:{
        family:css.fontFamily,size:css.fontSize,weight:css.fontWeight,opticalSizing:css.fontOpticalSizing,
        variations:css.fontVariationSettings,kerning:css.fontKerning,tracking:css.letterSpacing,
        whiteSpace:css.whiteSpace,wordBreak:css.wordBreak,overflowWrap:css.overflowWrap,
      }};
  })()`);
  const caretStops=async(spec,box,tag)=>{
    await guard();
    const point=current(box.width,box.height);
    await b.click(point);await b.click(point,{clicks:2});await b.stable();
    await until(visibleSelection,'visible inline editor for '+spec.id);
    await b.key('a','KeyA',4);await b.stable();
    const focus=await visibleSelection();
    assert.equal(focus.selected,spec.text,'Select All targeted the visible inline content');
    assert(Math.abs(focus.rect[0]-anchor[0])<1&&Math.abs(focus.rect[1]-anchor[1])<5,
      'the contenteditable sits on the painted node, not an offscreen proxy');
    const stops=[];
    for(let i=spec.text.length;i>=0;i--){
      await key(i===spec.text.length?'ArrowRight':'ArrowLeft',i===spec.text.length?39:37);
      await b.stable();
      const s=await visibleSelection();
      assert(s?.collapsed&&s.offset===i,`${spec.id} caret at ${i}: ${JSON.stringify(s)}`);
      stops.unshift({offset:s.offset,x:s.caret[0],y:s.caret[1]});
      if(i===0||i===spec.text.length)await capture(`${spec.id}-${tag}-caret-${i}`,anchor,options);
    }
    await key('Escape',27);await settle();
    await select(box.width,box.height);
    return {stops,style:focus.style,inlineRect:focus.rect};
  };

  for(const [i,spec] of cases.entries()){
    anchor=[300+(i%3)*250,122+Math.floor(i/3)*108];
    const start=await b.js('window.r112Inputs.length');
    await create(spec.text,anchor);
    if(spec.size!==16)assert.equal(Number(await set('fontSize',spec.size)),spec.size);
    if(spec.tracking!==undefined)await set('tracking',spec.tracking+'px');
    const auto=summary(await fields());
    assert(auto.widthReadOnly&&auto.heightReadOnly&&auto.size===spec.size);
    assert(spec.tracking===undefined?/^0(%|px)?$/.test(auto.tracking):parseFloat(auto.tracking)!==0);
    assert(auto.style.includes('Inter')&&auto.style.includes('Regular'));
    await capture(spec.id+'-auto',anchor,options);
    await b.click(blank);await settle();
    const clean=await capture(spec.id+'-ink',anchor,options);
    const ink=raster(clean,dpr);
    await select(auto.width,auto.height);
    const row={...spec,auto,ink,caret:null,fixed:[]};
    if(spec.caret)row.caret=await caretStops(spec,auto,'auto');
    if(spec.widths){
      await pen.pressMode('Auto height');
      for(const request of spec.widths){
        const actual=Number(await set('w',request));
        const box=summary(await fields());
        assert.equal(box.width,actual);
        assert(!box.widthReadOnly&&box.heightReadOnly,'only W is authored');
        const shot=spec.id+'-w-'+request;
        await capture(shot,anchor,options);
        const caret=spec.fixedCarets?.includes(request)?await caretStops(spec,box,'w-'+request):null;
        row.fixed.push({request,actual,height:box.height,widthReadOnly:box.widthReadOnly,
          heightReadOnly:box.heightReadOnly,shot:shot+'.png',...(caret?{caret}:{})});
      }
    }
    row.trusted=(await b.js(`window.r112Inputs.slice(${start})`)).filter(e=>
      e.type==='beforeinput'||(e.type==='keydown'&&['ArrowRight','ArrowLeft','Enter'].includes(e.key)));
    result.cases.push(row);await write();
    console.log(spec.id,JSON.stringify({auto:[auto.width,auto.height],ink:ink.bounds,caret:row.caret?.stops,
      widths:row.fixed.map(f=>[f.request,f.actual,f.height])}));
  }
});
