// R44 public Pen probe through the visible stroke Inspector of the R38 scratch.
import assert from 'node:assert/strict';
import {until} from './replay-layer-tree-browser.mjs';

export async function probeMixedStrokeEdges({height,names,pane,strokeFields,widthField,
  range,rowClick,add,editWidth,emit,capture,focus,show,click,key,stable,wheel,undo,js,guard}){
  const [T,A,B,P,U]=names;
  const pair=[T,A], both=[T,A,B], partial=[T,A,B,P];
  const center=([x,y,w,h])=>[x+w/2,y+h/2];
  const control=(p,edge)=>{
    const weight=widthField(p);
    return weight&&strokeFields(p).find(e=>e.role==='combobox'&&Math.abs(e.box[1]-weight.box[1]-46)<2&&
      (edge==='join'?e.box[0]<weight.box[0]:e.box[0]===weight.box[0]));
  };
  const topology=(p)=>({strokeWidth:widthField(p)??null,join:control(p,'join')??null,cap:control(p,'cap')??null});
  const menu=()=>js(`(()=>{
    const read=e=>{const r=e.getBoundingClientRect();return {role:e.getAttribute('role'),
      text:e.textContent.trim(),selected:e.getAttribute('aria-selected'),highlighted:e.hasAttribute('data-highlighted'),
      box:[r.x,r.y,r.width,r.height]};};
    const trigger=[...document.querySelectorAll('[role=combobox][aria-expanded=true]')]
      .find(e=>document.getElementById(e.getAttribute('aria-controls'))?.getAttribute('role')==='listbox');
    const popup=trigger&&document.getElementById(trigger.getAttribute('aria-controls'));
    return popup?{box:read(popup).box,options:[...popup.querySelectorAll('[role=option]')].map(read)}:null;
  })()`);
  const pause=async()=>{await new Promise(r=>setTimeout(r,230)); await stable();};
  const open=async(edge,keyboard=false)=>{
    await guard();
    const trigger=await show(p=>control(p,edge));
    assert.ok(trigger&&!trigger.disabled,edge+' selector');
    assert.ok(trigger.box[1]>=55&&trigger.box[1]+trigger.box[3]<height-6,JSON.stringify(trigger));
    let gesture='pointer';
    if(keyboard){
      for(const k of ['Enter',' ','ArrowDown']){
        await key(k);await pause();
        if(await menu()){gesture=k;break;}
      }
    }
    if(gesture==='pointer'){await click(center(trigger.box));await pause();}
    const popup=await until(async()=>{const m=await menu();return m?.options.length===3&&m;},edge+' visible options');
    return {trigger,popup,gesture,focused:await focus()};
  };
  const close=async()=>{
    await key('Escape');await pause();
    assert.equal(await menu(),null);
    return await focus();
  };
  const choose=async(stage,edge,label,fromTab=false)=>{
    const opened=await open(edge,fromTab);
    if(['one-join','matching-cap','differing-cap'].includes(stage))await capture(stage+'-open',true);
    const option=opened.popup.options.find(e=>e.text===label);
    assert.ok(option,label);
    let keyOption=null;
    if(fromTab){
      await key('Home');await stable();
      for(let index=0;index<opened.popup.options.indexOf(option);index++){
        await key('ArrowDown');await stable();
      }
      keyOption=await focus();
    }
    if(keyOption?.role==='option'&&keyOption.text===label){
      await key('Enter');await pause();
    }else{
      await click(center(option.box));await pause();
    }
    assert.equal(await menu(),null);
    await emit(stage+'-edit',{opened,choice:label,keyOption,after:await focus()});
  };
  const state=async (stage,selection,png=true)=>{
    await range(selection);await wheel(-1600);
    const out=await capture(stage,png);await emit(stage+'-controls',topology(out.panel));
    return out.panel;
  };
  const read=async(stage,selected=names)=>{
    const values={};
    for(const name of selected){
      await rowClick(name);
      const p=await pane(), s=topology(p);
      const v=values[name]={width:s.strokeWidth?.value??null,join:null,cap:null};
      for(const edge of ['join','cap']){
        if(!s[edge]||s[edge].disabled)continue;
        const opened=await open(edge);
        v[edge]=opened.popup.options.find(e=>e.selected==='true')?.text??null;
        await close();
      }
    }
    await emit(stage,{values});
    return values;
  };

  const none=await state('no-stroke',pair);
  assert.equal(control(none,'join'),undefined);
  assert.equal(control(none,'cap'),undefined);
  await add(U);await editWidth('4','Enter');
  await add(A);
  const only=await read('one-initial');
  await state('one-stroke',pair);
  const weight=await show(widthField);
  await click(center(weight.box));await stable();
  const keyFrom=await focus();await key('Tab');await stable();
  const joinFocus=await focus();
  const join=control(await pane(),'join');
  await emit('weight-tab-focus',{from:keyFrom,to:joinFocus,expected:join});
  assert.deepEqual(joinFocus?.box,join.box);
  const opened=await open('join',true);
  await capture('join-cancel-open',true);
  const back=await close();
  await emit('join-escape-focus',{opened,after:back});
  assert.deepEqual(back?.box,join.box);
  await open('join',true);
  await key('Tab');await pause();
  const afterOpenTab=await focus();
  await emit('join-open-tab',{stillOpen:!!await menu(),focus:afterOpenTab});
  assert.equal(await menu(),null);
  assert.deepEqual(afterOpenTab?.box,control(await pane(),'cap')?.box);
  await key('Tab','Tab',8);await stable();
  await key('Tab');await stable();
  const cap=control(await pane(),'cap');
  await emit('join-tab-focus',{actual:await focus(),cap});
  assert.deepEqual((await focus())?.box,cap.box);
  await key('Tab','Tab',8);await stable();
  await choose('one-join','join','Round',true);
  const one=await read('one-join-read');
  assert.deepEqual(one,{...only,[A]:{...only[A],join:'Round'}});
  await undo();
  assert.deepEqual(await read('one-join-undo'),only);
  await state('closed-escape-pair',pair,false);
  const afterUndo=await show(widthField);
  await click(center(afterUndo.box));await key('Tab');await stable();
  const closedBefore=await focus();await key('Escape');await pause();
  const closedAfter=await capture('closed-escape',false);
  await emit('join-closed-escape',{before:closedBefore,after:closedAfter.panel.focus,
    selected:closedAfter.tree.filter(e=>e.selected).map(e=>e.name)});
  assert.deepEqual(closedAfter.tree.filter(e=>e.selected),[]);

  await add(B);await editWidth('3','Enter');
  const two=await read('two-initial');
  await state('matching-strokes',both);
  await choose('matching-cap','cap','Square');
  const matching={...two,[A]:{...two[A],cap:'Square'},[B]:{...two[B],cap:'Square'}};
  assert.deepEqual(await read('matching-cap-read'),matching);
  await undo();
  assert.deepEqual(await read('matching-cap-undo'),two);

  await rowClick(B);await choose('individual-cap','cap','Round');
  const differ={...two,[B]:{...two[B],cap:'Round'}};
  const different=await state('differing-strokes',both);
  assert.equal(control(different,'cap').text,'Mixed');
  await choose('differing-cap','cap','Square');
  assert.deepEqual(await read('differing-cap-read'),matching);
  await undo();
  assert.deepEqual(await read('differing-cap-undo'),differ);

  const part=await state('partial-strokes',partial);
  const partialSelectors=topology(part);
  for(const edge of ['join','cap']){
    const s=partialSelectors[edge];
    assert.ok(s&&!s.disabled&&s.text==='Mixed');
    const label=edge==='join'?'Bevel':'Square';
    await choose('partial-'+edge,edge,label);
    const after=await read('partial-'+edge+'-read');
    assert.deepEqual(after,{...differ,[A]:{...differ[A],[edge]:label},[B]:{...differ[B],[edge]:label}});
    await undo();
    assert.deepEqual(await read('partial-'+edge+'-undo'),differ);
    await state('partial-restore-'+edge,partial,false);
  }
}
