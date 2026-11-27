// R41 extension of the executable R38 CanvasKit replay. File actions are real.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {isDeepStrictEqual} from 'node:util';

export async function replayMixedStrokePaint({mode,width,work,file,ids,pane,orig,trace,node,save,
  range,select,top,active,ime,blur,click,key,stable,change,undo,canUndo,waiting,document,hitWidth,
  strokeX,fontX,lineX,saveBound,open,download}){
  const [T,A,B,P,U]=ids;
  const [x,y]=pane, pair=[T,A], both=[T,A,B], partial=[...both,P];
  const {focus,checks}=trace;
  const solid=(doc,id)=>node(doc,id).stroke?.fill?.[0];
  const sculpted=doc=>ids.map(id=>({id,width:node(doc,id).stroke?.thickness??null,
    hex:solid(doc,id)?.color??null,paintOpacity:solid(doc,id)?.opacity??null,
    layerOpacity:node(doc,id).opacity??1}));
  const rgbPoint=[x+60,y+575], alphaPoint=[x+121,y+575];
  const rgb=f=>Math.abs(f.bounds[0]-(x+40))<=.6&&f.bounds[1]===y+587;
  const alpha=f=>Math.abs(f.bounds[0]-(x+114))<=.6&&f.bounds[1]===y+587;
  const hit=async (kind,point)=>{
    await top();await click(point);
    return ime(kind).catch(async error=>{
      await save('paint-hit-miss');
      throw Error(error.message+' '+JSON.stringify({point,actual:await active(),pane}));
    });
  };
  const noPaint=async()=>{
    for(const at of [rgbPoint,alphaPoint]){
      await click(at);await stable();
      assert.notEqual((await active()).id,'op-ime-input','this selection exposes no paint inputs');
    }
  };
  const compare=async(tag,base,targets,field,value)=>{
    const match=a=>field==='opacity'?Math.abs(a-value)<1e-6:a===value;
    const actual=await waiting(tag,d=>targets.every(id=>match(solid(d,id)?.[field])));
    const expected=structuredClone(base);
    for(const id of targets)solid(expected,id)[field]=solid(actual,id)[field];
    assert.deepEqual(actual.pages,expected.pages,'one paint channel and only its targets changed');
    checks[tag]=sculpted(actual);
    return actual;
  };
  const pageUndo=async(tag,expected=orig,last=true)=>{
    assert.equal(await canUndo(),true);
    await undo();
    await waiting(tag,d=>isDeepStrictEqual(d.pages,expected.pages));
    assert.equal(await canUndo(),!last,'one Undo for the edit');
    checks[tag]=sculpted(expected);
  };
  const release=async()=>{await key('Escape');return blur();};

  checks.initial=sculpted(orig);
  if(mode==='paint-observe'){
    await noPaint();
    await hitWidth();await release();
    await range(both,'baselineTwo');await top();await save('two-strokes');await noPaint();
    console.log(width,'R38 reference build has width hit and no paint hits');return;
  }

  assert.equal(await canUndo(),false);
  focus.hexEscFrom=await hit(rgb,rgbPoint);
  await change('AB9842');focus.hexEscTo=await release();
  assert.deepEqual((await document()).pages,orig.pages);
  await select(pair,'cancelKeepsPair');
  await save('hex-cancelled');
  assert.equal(await canUndo(),false);

  focus.oneHex=await hit(rgb,rgbPoint);
  await change('B53B6A');await key('Tab');
  focus.oneHexTab=await ime(alpha);
  await compare('oneHex',orig,[A],'color','#B53B6A');
  await save('one-hex-tab');await release();
  await pageUndo('oneHexUndone');

  focus.oneOpacity=await hit(alpha,alphaPoint);
  await change('40');await key('Tab');
  focus.oneOpacityTab=await ime(strokeX);
  await compare('oneOpacity',orig,[A],'opacity',.4);
  await save('one-opacity-tab');await release();
  await pageUndo('oneOpacityUndone');

  await range(both,'twoStrokes');await top();await save('two-strokes');
  await hit(rgb,rgbPoint);await change('3466D4');await key('Enter');focus.twoHexEnter=await blur();
  await compare('twoHex',orig,[A,B],'color','#3466D4');
  await select(both,'twoColorTargets');await save('two-hex-enter');
  await pageUndo('twoHexUndone');
  await hit(alpha,alphaPoint);await change('65');await key('Enter');focus.twoOpacityEnter=await blur();
  await compare('twoOpacity',orig,[A,B],'opacity',.65);
  await select(both,'twoOpacityTargets');await save('two-opacity-enter');
  await pageUndo('twoOpacityUndone');

  await range(partial,'partlyStyled');await top();await save('partial-strokes');
  await noPaint();focus.partialWidth=await hitWidth(true);await release();
  assert.equal(await canUndo(),false);

  await range(pair,'zeroScope');await hitWidth();await change('0');await key('Enter');await blur();
  const zero=await waiting('zero keeps existing stroke',d=>node(d,A).stroke?.thickness===0);
  const zeroExpected=structuredClone(orig);node(zeroExpected,A).stroke.thickness=0;
  assert.deepEqual(zero.pages,zeroExpected.pages);
  focus.zeroHex=await hit(rgb,rgbPoint);await change('CD4423');await key('Enter');await blur();
  await compare('zeroHex',zero,[A],'color','#CD4423');
  await save('zero-hex-enter');
  await pageUndo('zeroHexUndone',zero,false);
  await pageUndo('zeroWidthUndone');

  await range(both,'beforeFile');
  await hit(rgb,rgbPoint);await change('3466D4');await key('Tab');await ime(alpha);
  await change('65');await key('Tab');await ime(strokeX);
  await key('Tab');focus.retainedFont=await ime(fontX);
  await change('24');await key('Tab');focus.retainedLeading=await ime(lineX);
  await change('150%');await key('Enter');await blur();
  const final=await waiting('both paint channels and R34 typography',d=>[A,B].every(id=>
    solid(d,id).color==='#3466D4'&&Math.abs(solid(d,id).opacity-.65)<1e-6)&&
      node(d,T).fontSize===24&&node(d,T).lineHeight===1.5);
  const expected=structuredClone(orig);
  for(const id of [A,B])Object.assign(solid(expected,id),{color:'#3466D4',opacity:solid(final,id).opacity});
  Object.assign(node(expected,T),{fontSize:24,lineHeight:1.5});
  delete node(expected,T).width;delete node(expected,T).height;
  assert.deepEqual(final.pages,expected.pages);
  const disk=await saveBound(final);
  checks.saved={response:200,values:sculpted(disk),font:node(disk,T).fontSize,leading:node(disk,T).lineHeight};
  await open(file);await select([],'reopenedClean',{bound:false,withPanel:false});
  assert.equal(await canUndo(),false);
  await range(both,'reopenedPaint',{bound:false});
  focus.reopenedHex=await hit(rgb,rgbPoint);await key('Tab');focus.reopenedOpacity=await ime(alpha);
  await release();await save('reopened');
  const loaded=await download(disk);
  checks.reopened={values:sculpted(loaded),cleanUndo:true};

  for(const [tag,mutate,canWidth] of [
    ['different-colors',d=>{solid(d,B).color='#197252';},true],
    ['different-opacities',d=>{solid(d,B).opacity=.47;},true],
    ['locked-target',d=>{node(d,B).locked=true;},false],
  ]){
    const variant=structuredClone(orig);mutate(variant);
    const sample=join(work,tag+'.op');await writeFile(sample,JSON.stringify(variant));
    await open(sample);await select([],tag+'Loaded',{bound:false,withPanel:false});
    await range(both,tag,{bound:false});await top();await save(tag);await noPaint();
    if(canWidth){focus[tag]=await hitWidth(true);await release();}
    else{
      await click([x+133,y+621]);await stable();
      assert.notEqual((await active()).id,'op-ime-input','locked target blocks width too');
    }
    assert.equal(await canUndo(),false);
  }
  console.log(width,'R41 real hex and opacity, Undo/cancel/Tab, width, text and Save/reopen PASS');
}
