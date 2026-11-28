#!/usr/bin/env node
// Read visible fields and inline glyph positions in an offline guest scratch.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {inWarmedGuest} from '../r112-wrap-metric/pen-browser.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen.mjs OUTPUT');
await mkdir(out,{recursive:true});

await inWarmedGuest(out,2,async pen=>{
  const {b,create,guard,inspector,key,pressMode,settle}=pen;
  const anchor=[440,420], point=[452,429];
  const result={font:pen.font,environment:pen.environment,steps:[]};
  const record=async step=>{
    result.steps.push(step);
    await writeFile(join(out,'pen.json'),JSON.stringify(result,null,2)+'\n');
  };
  const control=async field=>(await inspector()).controls.find(e=>e.tag==='INPUT'&&e.parent===field);
  const focus=async field=>{
    await guard();
    const {box,disabled,value}=await control(field);
    assert(!disabled,field+' is editable');
    const [x,y,w,h]=box;
    await b.click([x+w/2,y+h/2]);await settle();
    assert.deepEqual((await inspector()).focus?.box,box);
    return value;
  };
  const selected=()=>b.js(`(()=>{
    const e=document.activeElement;
    return e instanceof HTMLInputElement&&e.selectionStart===0&&e.selectionEnd===e.value.length;
  })()`);
  const enter=async (field,token,finish='Enter')=>{
    const before=await focus(field);
    await b.key('a','KeyA',4);await b.stable();
    if(!(await selected())){
      // The guest shortcuts can own Cmd+A just after leaving the canvas
      // text editor. Real arrows also let the visible input select its text.
      for(let i=0;i<=before.length;i++)await key('ArrowRight',39);
      for(let i=0;i<before.length;i++)await key('ArrowLeft',37,8);
    }
    assert(await selected(),field+' select all at '+token+' '+JSON.stringify(await b.js(`(()=>{
      const e=document.activeElement;return [e.type,e.value,e.selectionStart,e.selectionEnd];
    })()`)));
    await b.cdp('Input.insertText',{text:token});
    const draft=(await inspector()).focus?.value;
    assert.equal(draft,token,field+' trusted input');
    await b.key(finish);await settle();
    const painted=(await control(field)).value;
    return {field,token,before,draft,finish,painted};
  };
  const lines=async()=>{
    await guard();
    await b.click(point);await b.click(point,{clicks:2});await b.stable();
    const snapshot=await until(()=>b.js(`(()=>{
      const e=document.activeElement;if(!e.isContentEditable)return null;
      const w=document.createTreeWalker(e,NodeFilter.SHOW_TEXT), rows=[];
      for(let n;n=w.nextNode();)for(let i=0;i<n.length;i++){
        const r=new Range();r.setStart(n,i);r.setEnd(n,i+1);
        rows.push({glyph:n.data[i],y:r.getBoundingClientRect().y});
      }
      return {text:e.textContent,cssWidth:e.getBoundingClientRect().width,
        lines:[...new Set(rows.map(g=>g.y))].map(y=>rows.filter(g=>g.y===y).map(g=>g.glyph).join(''))};
    })()`),'visible text editor glyph positions');
    assert.equal(snapshot.text,'alignment');
    await b.key('Escape');await settle();await b.click(point);await settle();
    return snapshot;
  };
  await create('alignment',anchor);
  assert((await control('W')).disabled&&(await control('H')).disabled,'both Auto width axes are measured');
  await pressMode('Auto height');
  assert(!(await control('W')).disabled&&(await control('H')).disabled,'only W is authored');
  for(const token of ['67.99','68','68.000001','68.01','68.125','68.123456']){
    const entry=await enter('W',token);
    const editing=Number(token)<=68.01?await lines():null;
    const reopened=await focus('W');
    assert.equal((await inspector()).focus?.value,reopened);
    await b.key('Enter');await settle();
    await record({...entry,reopened,editing,
      afterUnchangedEnter:token==='68.000001'?await lines():null});
  }
  await record({...await enter('W','73.75','Escape')});
  await record({...await enter('W','68.000001'),editing:await lines()});
  await record({...await enter('W','68'),editing:await lines()});
  await pressMode('Fixed size');
  for(const [field,token] of [['H','42.25'],['X','130.25'],['X','2.675'],['X','1.005'],['Y','-12.75'],['Y','-12.125'],['Y','-0.005']]){
    await record(await enter(field,token));
  }
  result.trusted=await b.js(`window.r112Inputs.filter(e=>e.type==='beforeinput'&&e.tag==='INPUT')`);
  await writeFile(join(out,'pen.json'),JSON.stringify(result,null,2)+'\n');
  console.log(JSON.stringify(result.steps.map(({field,token,painted,editing,afterUnchangedEnter})=>
    ({field,token,painted,lines:editing?.lines,afterUnchangedEnter:afterUnchangedEnter?.lines}))));
});
