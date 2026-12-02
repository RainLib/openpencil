import assert from 'node:assert/strict';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const nearly=(actual,expected)=>Math.abs(Number(actual)-expected)<0.00001;
const baselineRows=68.08;

// The actual text box covers only the readout. Derive the rest of the hit
// band from the same anchored card measured in Pen.
export async function probeProductRange({b,find,effects,check,mode,mod,artifact}) {
  const input=name=>find(e=>e.role==='textbox'&&e.label===name,'Shader range '+name);
  const card=await find(mode,'populated Shader card');
  const track=async name=>{
    const el=await input(name);
    const y=(el.box[1]+el.box[3])/2;
    return [card.box[0]+13,y,238];
  };
  const [x,y,w]=await track('Rows');
  const stop=fraction=>[x+w*fraction,y];
  const reads=[];
  const baseline=await effects();
  assert(nearly(baseline[1].uniforms.u_rows,baselineRows));
  const displayed=async expected=>until(async()=>{
    const el=await input('Rows');
    return nearly(el.value,expected)?Number(el.value):false;
  },'live preview before pointer release '+expected);
  const checkRows=async(name,value)=>{
    const effect=await check(name,e=>nearly(e[1]?.uniforms?.u_rows,value));
    const onlyRowsChanged=structuredClone(effect);
    onlyRowsChanged.uniforms.u_rows=baseline[1].uniforms.u_rows;
    assert.deepEqual(onlyRowsChanged,baseline[1]);
  };

  await b.move(stop(.25));
  await b.down(stop(.25),{button:'left',buttons:1});
  reads.push(await displayed(44.52));
  assert.deepEqual(await effects(),baseline,'held-down preview has no authored edit');
  await b.move(stop(.65),{button:'left',buttons:1});
  reads.push(await displayed(97.84));
  await b.move(stop(.75),{button:'left',buttons:1});
  reads.push(await displayed(111.48));
  assert.deepEqual(await effects(),baseline,'held moves still have no authored edit');
  await artifact('rows-held');
  await b.up(stop(.75),{button:'left'});
  await checkRows('release commits the final absolute Rows value',111.48);

  // Another click at the exact same mapped stop must not claim history.
  await b.click(stop(.75));
  await b.key('z','KeyZ',mod);
  await checkRows('one Undo restores the entire held gesture',baselineRows);
  await b.key('z','KeyZ',mod|8);
  await checkRows('one Redo restores only the held gesture',111.48);
  const num=await input('Rows');
  const number=[(num.box[0]+num.box[2])/2,(num.box[1]+num.box[3])/2];
  await b.click(number,{clicks:1});
  await b.stable();
  await b.click(number,{clicks:2});
  const active=()=>b.js('({id:document.activeElement?.id,value:document.activeElement?.value})');
  await until(async()=>((await active()).id==='op-ime-input'),'double click focuses the live IME input');
  await b.key('a','KeyA',mod);
  await b.cdp('Input.insertText',{text:'42.75125'});
  await until(async()=>((await active()).value==='42.75125'),'the browser has received the exact draft');
  await displayed(42.75125);
  await b.key('Tab','Tab');
  await checkRows('numeric double click and Tab commit the precise draft',42.75125);
  await artifact('rows-precise-tab');
  await b.key('z','KeyZ',mod);
  await checkRows('precision edit undo restores the prior range value',111.48);
  await b.key('z','KeyZ',mod);
  await checkRows('two independent interactions have two undo edges',baselineRows);

  const midpoints=[];
  for(const [display,name,value] of [['Gain','u_gain',2],['Source colour','u_sourceColour',.5]]) {
    const [left,midY,width]=await track(display);
    await b.click([left+width/2,midY]);
    await check('midpoint goes to the Shader '+display+' track',e=>nearly(e[1]?.uniforms?.[name],value));
    await b.key('z','KeyZ',mod);
    await check('one Undo resets '+display,e=>nearly(e[1]?.uniforms?.u_rows,baselineRows)
      && JSON.stringify(e[1]?.uniforms)===JSON.stringify(baseline[1].uniforms));
    midpoints.push({name:display,value,point:[left+width/2,midY]});
  }
  return {track:[x,y,w],previewReads:reads,released:111.48,typed:42.75125,midpoints};
}
