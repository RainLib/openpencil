import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {evaluate} from '../r27-presentation/capture.mjs';
import {dispatchKey,observe} from './observe.mjs';

const primary=process.platform==='darwin'?4:2;
const labels=s=>s.filter(e=>e.selected==='true').map(e=>e.label);
const hash=d=>createHash('sha256').update(JSON.stringify(d)).digest('hex');
const centered=([x,y,w,h])=>[x+w/2,y+h/2];
const rowFocused=ui=>ui.focus?.role==='treeitem'&&/^R48 [A-K]$/.test(ui.focus.label??'');

export async function exercise({b,out,view,shape,record,select,hit,control,wheel,
  apiState,mirror,fields,point,selectedPdf,downloadSelected}) {
  const fileBacked=!!apiState;
  const evalDOM=fileBacked?b.js:(expr)=>evaluate(b,expr);
  const call=fileBacked?b.cdp:b.call.bind(b);
  const click=fileBacked?b.click:point;
  const trigger=fileBacked?hit:control;
  const press=(name,mods)=>dispatchKey(call,name,mods);
  const peek=()=>evalDOM('r76(false)');
  const phases={}, setup={}, edits=[];
  await evalDOM(`(${observe})()`);
  const persist=()=>writeFile(join(out,'keyboard.json'),JSON.stringify({view,shape,fileBacked,setup,phases},null,2)+'\n');

  async function take(tag,{shot=false,stage=false,wait=365}={}) {
    const geom=await record(tag,undefined,{shot,stage,wait});
    const ui=await evalDOM('r76()');
    const f=fileBacked?await apiState():null;
    const d=fileBacked?{version:f.version,hash:hash(f.document),selection:await mirror(),
      frames:(f.document.pages?.[0]?.children??[]).map(n=>[n.id,n.x,n.y,n.width,n.height])}:null;
    assert(ui.events.every(e=>e.trusted),tag+' must use engine-delivered trusted browser events');
    const fields=geom.fields?.map(e=>e.value)??null;
    phases[tag]={focus:ui.focus,activeDescendant:ui.activeDescendant,visibleRows:ui.rows.filter(e=>e.visible)
      .map(({label,rect,pos,focusVisible,selected})=>({label,rect,pos,focusVisible,selected})),
      selected:labels(ui.rows),scroll:ui.scroll,menus:ui.menus,events:ui.events,
      zoom:geom.zoom,plates:geom.plates,mask:geom.mask,fields,doc:d,stage};
    await persist();
    return phases[tag];
  }
  async function real(tag,key,mods=0,opts={}) {
    await press(key,mods);
    const observed=await take(tag,opts);
    for(const name of ['keydown','keyup']) {
      const event=observed.events.findLast(e=>e.name===name&&e.key===key);
      assert(event?.trusted,`${tag} key delivery ${name}`);
      assert.deepEqual([event.alt,event.ctrl,event.meta,event.shift],[1,2,4,8].map(m=>!!(mods&m)),tag+' modifiers');
    }
    return observed;
  }
  async function ready(id,tag,shot=false) {
    await select(id);
    const r=await take(tag,{shot});
    assert.deepEqual(r.selected,['R48 '+id],tag+' actual selected row');
    return r;
  }
  async function enter(direction,tag) {
    await trigger('Slides','button');
    setup[tag]=[];
    async function tabTo(pred, reverse=false) {
      for(let i=0;i<24;i++) {
        const u=await peek();
        setup[tag].push(u.focus);
        if(pred(u))return true;
        await press('Tab',reverse?8:0);await sleep(85);
      }
      return false;
    }
    const forward=await tabTo(rowFocused);
    if(forward&&direction==='reverse'&&await tabTo(u=>u.focus?.label==='Export PDF'))await tabTo(rowFocused,true);
    return take(tag,{shot:true});
  }
  async function undoObservedEdit(tag,before,after) {
    const publicChanged=before.fields?.[0]&&before.fields?.[0]===after.fields?.[0]&&
      JSON.stringify(before.fields)!==JSON.stringify(after.fields);
    const changed=fileBacked?before.doc.hash!==after.doc.hash:publicChanged;
    if(!changed)return;
    const undone=await real(tag+'-undo','z',primary,{wait:705});
    const restored=fileBacked?undone.doc.hash===before.doc.hash:
      JSON.stringify(undone.fields)===JSON.stringify(before.fields);
    edits.push({tag,restored});
  }

  await press('Escape');await take('initial-none');
  if(shape==='long') {
    await ready('A','long-mouse-a');
    await enter('reverse','long-entry');
    for(let i=1;i<=11;i++)await real('long-down-'+i,'ArrowDown',0,{shot:[1,4,9,10,11].includes(i),wait:320});
    for(let i=1;i<=5;i++)await real('long-up-'+i,'ArrowUp',0,{shot:[1,5].includes(i),wait:320});
    await call('Input.dispatchMouseEvent',{type:'mouseWheel',x:172,y:view[1]*.47,deltaX:0,deltaY:5000,modifiers:0});
    await take('long-wheel-bottom',{shot:true});
    await call('Input.dispatchMouseEvent',{type:'mouseWheel',x:172,y:view[1]*.47,deltaX:0,deltaY:-5000,modifiers:0});
    await take('long-wheel-top',{shot:true});
    return {setup,keyboardPhases:Object.keys(phases),pdf:null,edits};
  }
  const source=await ready('C','geometry-source');
  await enter('reverse','geometry-focus');
  await real('geometry-up','ArrowUp',0,{shot:true});
  const origin=await ready('C','geometry-source-reread');
  await undoObservedEdit('geometry',source,origin);
  for(const direction of ['forward','reverse']) {
    await press('Escape');await take('clear-'+direction);
    const none=await enter(direction,'none-'+direction);
    if(none.focus?.role==='treeitem')await real('none-'+direction+'-down','ArrowDown',0,{shot:true});
    await ready('C','chosen-'+direction);
    const chosen=await enter(direction,'entry-'+direction);
    if(chosen.focus?.role==='treeitem')await real('entry-'+direction+'-up','ArrowUp',0,{shot:true});
  }
  await press('Escape');await take('clear-before-none-up');
  const noneUp=await enter('reverse','none-up-focus');
  if(noneUp.focus?.role==='treeitem')await real('none-up','ArrowUp',0,{shot:true});
  for(const [tag,key] of [['none-left','ArrowLeft'],['none-right','ArrowRight']]) {
    await press('Escape');await take(tag+'-clear');
    if(rowFocused(await enter('reverse',tag+'-focus')))await real(tag,key);
  }

  await ready('C','mouse-c',{shot:true});
  await wheel(41,-27);await take('mouse-c-panned',{shot:true});
  await real('mouse-c-up','ArrowUp',0,{shot:true});
  await real('mouse-after-up-down','ArrowDown',0,{shot:true});
  await real('mouse-after-down-down','ArrowDown',0,{shot:true});
  await real('mouse-tail-down','ArrowDown',0,{shot:true});
  await ready('A','first-click');await real('first-up','ArrowUp',0,{shot:true});
  await ready('B','last-click');await real('last-down','ArrowDown',0,{shot:true});

  for(const [tag,key,mods] of [['enter','Enter',0],['space',' ',0],['home','Home',0],['end','End',0],
    ['left','ArrowLeft',0],['right','ArrowRight',0],['shift-up','ArrowUp',8],['alt-down','ArrowDown',1],
    ['primary-up','ArrowUp',primary],...(primary===4?[['control-down','ArrowDown',2]]:[])]) {
    await ready('C',tag+'-click');
    if(!rowFocused(await enter('reverse',tag+'-focus')))continue;
    if(tag==='enter'||tag==='space') {
      await wheel(43,19);await take(tag+'-panned');
    }
    const before=phases[tag+'-panned']??phases[tag+'-focus'];
    const after=await real(tag,key,mods,{shot:['enter','space','home','end','shift-up'].includes(tag)});
    await undoObservedEdit(tag,before,after);
  }

  await ready('C','before-pdf');await trigger('Export PDF','button');await take('pdf-open');
  await real('pdf-down','ArrowDown',0,{shot:true});
  await real('pdf-up','ArrowUp');await real('pdf-escape','Escape');
  const pdf=shape==='original'?await (fileBacked?downloadSelected():selectedPdf()):null;
  await ready('C','before-name');
  if(fileBacked)await click([view[0]-143,74]);
  else await click(centered((await fields())[0].rect));
  const name=await take('name-focus');
  assert.equal(name.focus?.tag,'INPUT','real name editor receives input');
  await real('name-left','ArrowLeft');await real('name-up','ArrowUp');await real('name-escape','Escape');

  await ready('C','before-play',{shot:true});
  await trigger('Present','button');await take('stage-c',{stage:true,shot:true,wait:760});
  await real('stage-down','ArrowDown',0,{stage:true,wait:550});
  await real('stage-up','ArrowUp',0,{stage:true,wait:550});
  await real('stage-right','ArrowRight',0,{stage:true,shot:true,wait:550});
  await real('stage-left','ArrowLeft',0,{stage:true,wait:550});
  await real('stage-escape','Escape',0,{shot:true,wait:820});
  return {setup,keyboardPhases:Object.keys(phases),pdf,edits};
}
