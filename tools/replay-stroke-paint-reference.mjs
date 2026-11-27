// R41 through visible Inspector fields of the disposable R38 Pen scene.
import assert from 'node:assert/strict';

export async function probeMixedStrokePaint({width,height,names,pane,heading,strokeFields,widthField,
  range,rowClick,add,editWidth,emit,capture,focus,show,input,click,key,stable,wheel,undo}){
  const [T,A,B,P,U]=names;
  const pair=[T,A], both=[T,A,B], partly=[T,A,B,P];
  const hex=s=>strokeFields(s).find(e=>e.tag==='INPUT'&&e.box[2]===90);
  const opacity=s=>{
    const rgb=hex(s);
    return rgb&&strokeFields(s).find(e=>e.tag==='INPUT'&&e.box[1]===rgb.box[1]&&e.box[0]>rgb.box[0]);
  };
  const nodeOpacity=s=>{
    const a=heading(s,'Appearance'), end=heading(s,'Fill');
    return a&&s.controls.find(e=>e.tag==='INPUT'&&e.box[0]<width-180&&e.box[1]>a.box[1]&&(!end||e.box[1]<end.box[1]));
  };
  const snapshot=s=>({width:widthField(s)?.value??null,hex:hex(s)?.value??null,
    opacity:opacity(s)?.value??null,overallOpacity:nodeOpacity(s)?.value??null});
  const controls=s=>({strokeWidth:widthField(s)??null,hex:hex(s)??null,opacity:opacity(s)??null});
  const edit=async(field,value,exit='Enter')=>{
    const query=field==='hex'?hex:field==='opacity'?opacity:nodeOpacity;
    const e=await show(query);
    assert.ok(e&&!e.disabled&&!e.readOnly,'visible '+field);
    const [x,y,w,h]=e.box;
    assert.ok(y>=65&&y+h<height-5,'onscreen '+field);
    await click([x+w*(field==='hex'?.63:.28),y+h*.5]);await stable();
    assert.deepEqual((await focus())?.box,e.box,'trusted click reaches '+field);
    await input(value);
    const inside=await focus();
    await key(exit);await stable();
    return {field,value,exit,original:e.value,box:e.box,draft:inside,after:await focus()};
  };
  const inspect=async stage=>{
    const values={};
    for(const name of names){await rowClick(name);values[name]=snapshot(await pane());}
    await emit(stage,{values});
    return values;
  };
  const verify=async(stage,previous,field,expected)=>{
    const after=await inspect(stage);
    const next=structuredClone(previous);
    for(const [name,value] of Object.entries(expected))next[name][field]=value;
    assert.deepEqual(after,next,stage);
  };
  const undoVerify=async(stage,previous)=>{await undo();assert.deepEqual(await inspect(stage),previous);};
  const mixed=async(stage,ids=pair)=>{
    await range(ids);await wheel(-1600);
    const s=await capture(stage,true);
    await emit(stage+'-fields',controls(s.panel));
    return s.panel;
  };

  const empty=await mixed('no-paint');
  assert.ok(!hex(empty)&&!opacity(empty)&&!widthField(empty));
  await add(U);await editWidth('4','Enter');
  await edit('hex','285641');await edit('opacity','55');
  await add(A);
  await edit('overallOpacity','65');
  const one=await inspect('one-stroke-original');
  await mixed('one-stroke');
  await emit('hex-esc-focus',await edit('hex','AB9842','Escape'));
  await capture('hex-cancelled',true);
  assert.deepEqual(await inspect('hex-esc-individual'),one);
  await mixed('one-stroke-reselected');
  await emit('hex-tab-focus',await edit('hex','B53B6A','Tab'));
  await capture('one-hex-tab',true);
  await verify('one-hex-individual',one,'hex',{[A]:'B53B6A'});
  await undoVerify('one-hex-undo',one);
  await mixed('one-opacity-start');
  await emit('opacity-tab-focus',await edit('opacity','40','Tab'));
  await capture('one-opacity-tab',true);
  await verify('one-opacity-individual',one,'opacity',{[A]:'40'});
  await undoVerify('one-opacity-undo',one);

  await add(B);await editWidth('3','Enter');
  const two=await inspect('two-strokes-original');
  await mixed('two-strokes',both);
  await emit('two-hex-focus',await edit('hex','3466D4'));
  await capture('two-hex-enter',true);
  await verify('two-hex-individual',two,'hex',{[A]:'3466D4',[B]:'3466D4'});
  await undoVerify('two-hex-undo',two);
  await mixed('two-opacity-start',both);
  await emit('two-opacity-focus',await edit('opacity','65'));
  await capture('two-opacity-enter',true);
  await verify('two-opacity-individual',two,'opacity',{[A]:'65',[B]:'65'});
  await undoVerify('two-opacity-undo',two);

  await rowClick(B);await edit('hex','197252');
  const differing=await inspect('different-colors-original');
  const variant=await mixed('different-colors',both);
  if(hex(variant)&&!hex(variant).disabled&&!hex(variant).readOnly){
    await emit('different-colors-focus',await edit('hex','3E52A3'));
    await verify('different-colors-individual',differing,'hex',{[A]:'3E52A3',[B]:'3E52A3'});
    await undoVerify('different-colors-edit-undo',differing);
  }
  await undoVerify('different-colors-reset',two);

  await rowClick(B);await edit('opacity','47');
  const differentOpacity=await inspect('different-opacities-original');
  const alphaVariant=await mixed('different-opacities',both);
  if(opacity(alphaVariant)&&!opacity(alphaVariant).disabled&&!opacity(alphaVariant).readOnly){
    await emit('different-opacities-focus',await edit('opacity','71'));
    await verify('different-opacities-individual',differentOpacity,'opacity',{[A]:'71',[B]:'71'});
    await undoVerify('different-opacities-edit-undo',differentOpacity);
  }
  await undoVerify('different-opacities-reset',two);

  const partial=await mixed('partial-strokes',partly);
  assert.ok(widthField(partial)&&!hex(partial)&&!opacity(partial));
  await wheel(280);await capture('partial-scrolled',true);

  await rowClick(A);await range(pair);await editWidth('0','Enter');
  const zero=await inspect('zero-original');
  assert.deepEqual(zero[A],{...two[A],width:'0'});
  await mixed('zero-stroke');
  await emit('zero-hex-focus',await edit('hex','CD4423'));
  await capture('zero-hex-enter',true);
  await verify('zero-hex-individual',zero,'hex',{[A]:'CD4423'});
  await undoVerify('zero-hex-undo',zero);
  console.log(width,'Pen paint probe passed. Different color fields',!!hex(variant),!!opacity(variant),
    'different opacity fields',!!hex(alphaVariant),!!opacity(alphaVariant));
}
