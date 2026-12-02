import assert from 'node:assert/strict';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

const expected={
  1298:{ink:[818,741,16,16],dialog:[713,439,226,298],plane:[726,452,200,178],hue:[726,636,200,16]},
  820:{ink:[340,603,16,16],dialog:[235,301,226,298],plane:[248,314,200,178],hue:[248,498,200,16]},
};
const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const extent=([x,y,r,b])=>[x,y,r-x,b-y];
const near=(a,b)=>a.length===b.length&&a.every((v,i)=>Math.abs(v-b[i])<=.1);
const match=(role,label)=>e=>e.role===role&&e.label===label;

export async function probeProductColor({b,find,lookup,effects,check,mode,mod,artifact,viewport}) {
  const lane=expected[viewport[0]];
  const rgb=['Red','Green','Blue'];
  const input=label=>find(match('textbox',label),'editable '+label+' channel');
  const dialog=match('dialog','RGBA');
  const closed=async()=>until(async()=>!await lookup(dialog)&&await lookup(mode),'only the color picker closes');
  const press=e=>b.click(center(e.box));
  const swatch=label=>find(match('button',label+' swatch'),label+' color swatch');
  const baseline=await effects();
  const sameExceptInk=after=>{
    const isolated=structuredClone(after);isolated.uniforms.u_ink=baseline[1].uniforms.u_ink;
    assert.deepEqual(isolated,baseline[1]);
  };
  const capture=async()=>{
    const fields=await Promise.all(rgb.map(input));
    return fields.map(e=>Number(e.value));
  };
  const open=async()=>{
    await press(await swatch('Ink'));
    return find(dialog,'foreground Shader color dialog');
  };
  assert(near(extent((await swatch('Ink')).box),lane.ink));
  const color=await open();
  assert(await lookup(mode),'the Shader card stays mounted behind the picker');
  assert(near(extent(color.box),lane.dialog));
  const plane=await find(e=>e.label==='Color plane','foreground pick area');
  const hue=await find(match('slider','Hue'),'foreground hue rail');
  assert(near(extent(plane.box),lane.plane));
  assert(near(extent(hue.box),lane.hue));
  assert.deepEqual(await capture(),[87,247,255]);
  await artifact('shader-color-open');

  await press(await find(match('combobox','RGBA'),'actual color format combobox'));
  const formats=['RGBA','HEX','CSS','HSL'];
  for(const name of formats)await find(e=>e.role==='option'&&e.label===name,'real '+name+' menu option');
  await artifact('shader-color-formats');
  await b.key('Escape','Escape');
  await closed();
  assert.deepEqual(await effects(),baseline);

  const type30=async()=>{
    await open();
    await press(await input('Red'));
    const active=()=>b.js('document.activeElement?.id');
    await until(async()=>await active()==='op-ime-input','real browser channel editing');
    await b.key('a','KeyA',mod);
    await b.cdp('Input.insertText',{text:'30'});
    await until(async()=>Number((await input('Red')).value)===30,'independent red draft');
    assert.deepEqual(await effects(),baseline,'typing is not yet an authored edit');
  };
  await type30();
  await b.key('Escape','Escape');
  await closed();
  assert.deepEqual(await effects(),baseline,'Escape discarded the draft');
  await type30();
  await b.key('Enter','Enter');
  sameExceptInk(await check('one channel commit changed only active Ink',e=>e[1]?.uniforms?.u_ink==='#1ff8ff'));
  const channels=await capture();
  assert.deepEqual(channels,[31,248,255]);
  await artifact('shader-color-committed');
  await b.key('Escape','Escape');
  await closed();
  await b.key('z','KeyZ',mod);
  await check('one Undo restored the previous Ink',e=>e[1]?.uniforms?.u_ink==='#57f7ffff');
  assert.deepEqual(await effects(),baseline);

  const drag=async(label,start,end)=>{
    await open();
    await b.move(start);
    await b.down(start,{button:'left',buttons:1});
    for(const t of [.25,.5,1])await b.move(start.map((x,i)=>x+(end[i]-x)*t),{button:'left',buttons:1});
    await b.stable();
    assert.deepEqual(await effects(),baseline,'intermediate '+label+' does not author');
    await b.up(end,{button:'left'});
    const applied=await check(label+' commits once on release',e=>e[1]?.uniforms?.u_ink!=='#57f7ffff');
    sameExceptInk(applied);
    await b.key('Escape','Escape');
    await closed();
    await b.key('z','KeyZ',mod);
    await check('one Undo restores the '+label+' gesture',e=>e[1]?.uniforms?.u_ink==='#57f7ffff');
    assert.deepEqual(await effects(),baseline);
    return applied.uniforms.u_ink;
  };
  const [px,py]=lane.plane;
  const planeValue=await drag('color plane',[px+151,py+88],[px+181,py+42]);
  const [hx,hy]=lane.hue;
  const hueValue=await drag('hue rail',[hx+15,hy+8],[hx+55,hy+8]);
  await press(await swatch('Paper'));
  await find(dialog,'Paper foreground picker');
  assert.deepEqual(await capture(),[0,74,37]);
  await b.key('Escape','Escape');
  await closed();
  assert.deepEqual(await effects(),baseline);
  return {ink:lane.ink,dialog:extent(color.box),plane:extent(plane.box),hue:extent(hue.box),
    ownerUnchanged:true,channels,formats,planeValue,hueValue};
}
