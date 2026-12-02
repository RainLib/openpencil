// R44: actual CanvasKit controls, canonical edge edits and local file reopen.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {isDeepStrictEqual} from 'node:util';
import {until} from './replay-layer-tree-browser.mjs';

export async function replayMixedStrokeEdges({mode,width,work,file,ids,pane,orig,trace,node,save,
  ui,named,range,select,top,active,ime,blur,click,key,stable,change,undo,canUndo,waiting,document,
  hitWidth,fontX,lineX,saveBound,open,download,edgeFocus,probeScroll}){
  const [T,A,B,P,U]=ids;
  const pair=[T,A], both=[...pair,B], partial=[...both,P];
  const {focus,checks}=trace;
  const center=({bounds:[x,y,r,b]})=>[(x+r)/2,(y+b)/2];
  const combo=async name=>until(()=>named(name,'combobox'),name+' visible combobox');
  const option=async name=>until(()=>named(name,'option'),name+' visible option');
  const read=d=>ids.map(id=>{
    const n=node(d,id);
    return {id,stroke:n.stroke??null,fontSize:n.fontSize??null,lineHeight:n.lineHeight??null};
  });
  const readControl=async (name,value,open=false)=>{
    const e=await combo(name);
    assert.equal(e.value,value);
    assert.equal(e.expanded,String(open));
    return e;
  };
  const expect=async(tag,base,targets,field,value)=>{
    const expected=structuredClone(base);
    for(const id of targets)node(expected,id).stroke[field]=value;
    const next=await waiting(tag,d=>isDeepStrictEqual(d.pages,expected.pages));
    checks[tag]=read(next);
    return next;
  };
  const restore=async(tag,prior=orig,depthStill=false)=>{
    assert.equal(await canUndo(),true);
    await undo();
    const doc=await waiting(tag,d=>isDeepStrictEqual(d.pages,prior.pages));
    assert.equal(await canUndo(),depthStill,'exactly one history entry for one choice');
    checks[tag]=read(doc);
  };
  const mouseChoice=async(edge,label)=>{
    await click(center(await combo(edge)));
    const row=await option(label);
    assert.equal((await combo(edge)).expanded,'true');
    await click(center(row));
    return edgeFocus(edge);
  };

  if(mode==='edges-observe'){
    await hitWidth();await key('Tab');focus.baselineNext=await ime(fontX);
    assert.equal(await named('Join','combobox'),undefined);
    assert.equal(await named('Cap','combobox'),undefined);
    await key('Escape');await blur();await save('summaries');
    console.log(width,'exact R44 base: no actionable Join or Cap, Weight skips both');
    return;
  }

  assert.equal(await canUndo(),false);
  focus.width=await hitWidth();
  await key('Tab');focus.weightJoin=await edgeFocus('Join');
  assert.equal((await active()).id,'op-accesskit-2020');
  await readControl('Join','Miter');await readControl('Cap','None');
  await save('weight-join');
  await key(' ','Space');focus.joinOpen=await edgeFocus('Miter','option');
  await key('ArrowDown');focus.joinHighlight=await edgeFocus('Round','option');
  assert.equal((await option('Round')).selected,'false','highlight does not write');
  await save('join-open');
  await key('Escape');focus.joinEscape=await edgeFocus('Join');
  await readControl('Join','Miter');
  assert.deepEqual((await document()).pages,orig.pages);
  await select(pair,'cancelSelection');
  await key(' ','Space');await edgeFocus('Miter','option');
  await key('Tab');focus.openJoinTab=await edgeFocus('Cap');
  await readControl('Join','Miter');
  await key('Tab','Tab',8);await edgeFocus('Join');
  await key('Tab');focus.joinCap=await edgeFocus('Cap');
  await key('Tab','Tab',8);focus.capJoin=await edgeFocus('Join');
  await key('Tab','Tab',8);focus.joinWidth=await ime(f=>Math.abs(f.bounds[0]-focus.width.bounds[0])<.6);
  await key('Tab');await edgeFocus('Join');
  await key(' ','Space');await key('ArrowDown');await edgeFocus('Round','option');
  await key('Enter');focus.joinCommit=await edgeFocus('Join');
  const single=await expect('oneRound',orig,[A],'join','round');
  await readControl('Join','Round');
  await key(' ','Space');await edgeFocus('Round','option');await key('Enter');await edgeFocus('Join');
  assert.deepEqual((await document()).pages,single.pages);
  await select(pair,'oneStyledTarget');await save('one-join');
  await restore('oneUndone');

  await range(both,'matching');await top();await hitWidth();
  await key('Tab');await edgeFocus('Join');await key('Tab');await edgeFocus('Cap');
  await click(center(await combo('Cap')));await edgeFocus('None','option');await save('cap-open');
  await click(center(await option('Square')));focus.capCommit=await edgeFocus('Cap');
  const bothSquare=await expect('matchingSquare',orig,[A,B],'cap','square');
  await select(both,'matchedTargets');await restore('matchingUndone');

  await range(pair,'prepareDifferingCap');await hitWidth();
  await key('Tab');await edgeFocus('Join');await key('Tab');await edgeFocus('Cap');
  await mouseChoice('Cap','Round');
  const divergent=await expect('divergentPrepared',orig,[A],'cap','round');
  await range(both,'differing');await hitWidth();
  await key('Tab');await edgeFocus('Join');await key('Tab');await edgeFocus('Cap');
  await readControl('Cap','Mixed');
  assert.equal((await readControl('Join','Miter')).expanded,'false');
  await mouseChoice('Cap','Square');
  assert.deepEqual((await expect('differingSquare',divergent,[A,B],'cap','square')).pages,bothSquare.pages);
  await restore('differingUndone',divergent,true);

  await range(partial,'partlyStyled');await top();await save('partial-top');
  await hitWidth(true);await key('Tab');await edgeFocus('Join');
  await readControl('Join','Mixed');await readControl('Cap','Mixed');
  await mouseChoice('Join','Bevel');
  await expect('partialBevel',divergent,[A,B],'join','bevel');
  await select(partial,'partialTargets');await save('partial-join');await restore('partialUndone',divergent,true);
  // Remove the preparatory width-independent Cap change as its own history step.
  await restore('preparedUndone');

  await range(pair,'zeroScope');await hitWidth();await change('0');await key('Tab');
  await edgeFocus('Join');
  const zero=await expect('zeroWidth',orig,[A],'thickness',0);
  await mouseChoice('Join','Round');
  const zeroRound=await expect('zeroJoin',zero,[A],'join','round');
  await key('Tab');await edgeFocus('Cap');await mouseChoice('Cap','Square');
  const edits=await expect('zeroCap',zeroRound,[A],'cap','square');
  await key('Tab');focus.retainedFont=await ime(fontX);
  await change('24');await key('Tab');focus.retainedLeading=await ime(lineX);
  await change('150%');await key('Enter');await blur();
  const expected=structuredClone(edits);
  Object.assign(node(expected,T),{fontSize:24,lineHeight:1.5});
  delete node(expected,T).width;delete node(expected,T).height;
  const final=await waiting('both edges, zero width and retained Typography',d=>isDeepStrictEqual(d.pages,expected.pages));
  const disk=await saveBound(final);
  checks.saved={status:200,values:read(disk)};
  await open(file);await select([],'reopenedClean',{bound:false,withPanel:false});
  assert.equal(await canUndo(),false);
  await range(pair,'reopenedRange',{bound:false});await hitWidth();
  await key('Tab');await edgeFocus('Join');await readControl('Join','Round');
  await key('Tab');await edgeFocus('Cap');await readControl('Cap','Square');
  await save('reopened');
  await key('Escape');
  await select([],'closedEscapeClearsSelection',{bound:false,withPanel:false});
  const roundTrip=await download(disk);
  checks.reopened={values:read(roundTrip),cleanUndo:true};

  for(const [tag,prepare,absent] of [
    ['no-stroke',d=>{delete node(d,A).stroke;},true],
    ['locked',d=>{node(d,A).locked=true;},false],
  ]){
    const variant=structuredClone(orig);prepare(variant);
    // The previous fixture has no selection too. Wait for a visible receipt
    // from this specific imported fixture before sending any layer clicks.
    const loadedLabel='Boundary '+tag;
    node(variant,U).name=loadedLabel;
    const path=join(work,'r44-'+tag+'.op');await writeFile(path,JSON.stringify(variant));
    await open(path);await until(()=>named(loadedLabel,'treeitem'),tag+' file mounted');
    await select([],tag+'Loaded',{bound:false,withPanel:false});
    await range(pair,tag,{bound:false});
    if(!absent){await probeScroll();await stable();}
    const controls=(await ui()).filter(e=>['Join','Cap'].includes(e.label)&&e.role==='combobox');
    if(absent)assert.deepEqual(controls,[]);
    else {assert.equal(controls.length,2);assert.ok(controls.every(e=>e.disabled==='true'));}
    assert.equal(await canUndo(),false);
    checks[tag]={present:controls.length,values:read(variant)};
  }
  console.log(width,'R44 actual keyboard/pointer Join and Cap, selected-only, Undo and Save/open PASS');
}
