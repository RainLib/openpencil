// R64 observations in the R56 anonymous scratch, after the measured shape edits.
import assert from 'node:assert/strict';
import {until} from './replay-layer-tree-browser.mjs';

export async function probeOpenCapInspector({log,save,rows,controls,headers,stroke,widthField,edge,
  guard,click,key,stable,cdp,js,size}){
  const at=({box:[x,y,w,h]})=>[x+w/2,y+h/2];
  await js(`(()=>{
    const read=e=>{const r=e.getBoundingClientRect();return {role:e.getAttribute('role'),
      label:e.getAttribute('aria-label')||e.title||null,text:e.textContent.trim().slice(0,32),
      selected:e.getAttribute('aria-selected'),expanded:e.getAttribute('aria-expanded'),
      box:[r.x,r.y,r.width,r.height]};};
    window.r64Read={
      focus:()=>document.activeElement===document.body?null:read(document.activeElement),
      popup:()=>{
        const trigger=[...document.querySelectorAll('[role=combobox][aria-expanded=true]')]
          .find(e=>document.getElementById(e.getAttribute('aria-controls'))?.getAttribute('role')==='listbox');
        const list=trigger&&document.getElementById(trigger.getAttribute('aria-controls'));
        return list&&{...read(list),options:[...list.querySelectorAll('[role=option]')].map(read)};
      },
      toolNames:()=>[...document.querySelectorAll('button[aria-label]')]
        .filter(e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&r.x<innerWidth-231;})
        .map(e=>({label:e.getAttribute('aria-label'),expanded:e.getAttribute('aria-expanded')})),
    };
  })()`);
  const focus=()=>js('r64Read.focus()');
  const popup=()=>js('r64Read.popup()||null');
  const selection=()=>rows().then(list=>list.filter(e=>e.selected==='true'));
  const pick=async(n,modifiers=0)=>{
    await guard();
    const row=(await rows()).filter(e=>e.level===2)[n];
    assert.ok(row);
    await click([row.box[0]+135,row.box[1]+row.box[3]/2],{modifiers});
    await stable();
  };
  const settle=async()=>{await new Promise(r=>setTimeout(r,220));await stable();};
  const show=async (read,w,h)=>{
    let control=await until(read,'Inspector row');
    for(let i=0;i<3&&(control.box[1]<70||control.box[1]+control.box[3]>h-8);i++){
      await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:w-80,y:h-80,
        deltaX:0,deltaY:control.box[1]-h*0.66});
      await settle();
      control=await until(read,'scrolled Inspector row');
    }
    assert.ok(control.box[1]>=70&&control.box[1]+control.box[3]<=h-8,JSON.stringify(control));
    return control;
  };
  const read=async (stage,data={})=>log(stage,{selection:await selection(),
    headers:await headers(),stroke:await stroke(),focus:await focus(),...data});
  for(const [w,h] of [[1298,1029],[820,700]]){
    await size(w,h);await settle();
    await pick(0);
    const cap=()=>edge('cap');
    const trigger=await show(cap,w,h);
    await save(`r64-${w}-single`);
    await click(at(trigger));await settle();
    const opened=await until(popup,'pointer Cap list');
    assert.deepEqual(opened.options.map(e=>e.text),['None','Round','Square']);
    const before=opened.options.find(e=>e.selected==='true')?.text;
    await read(`r64-${w}-pointer`,{trigger,opened,toolNames:await js('r64Read.toolNames()')});
    await save(`r64-${w}-menu`);
    await key('Escape');await settle();
    assert.equal(await popup(),null);
    const restored=await focus();
    const width=await show(widthField,w,h);
    await click(at(width));await stable();
    const from=await focus();
    await key('Tab');await stable();
    const first=await focus();
    await key('Tab');await stable();
    const second=await focus();
    const keyTrigger=await cap();
    assert.deepEqual(second?.box,keyTrigger?.box);
    await key(' ','Space');await settle();
    const space=await popup();
    if(!space){await key('Enter');await settle();}
    const keyboard=await until(popup,'keyboard Cap list');
    await key('Home');await stable();
    if(before!=='Round'){await key('ArrowDown');await stable();}
    const chosen=await focus();
    await key('Enter');await settle();
    assert.equal(await popup(),null);
    await click(at(await show(cap,w,h)));await settle();
    const after=await until(popup,'chosen Cap confirmation');
    assert.notEqual(after.options.find(e=>e.selected==='true')?.text,before);
    await key('Tab');await settle();
    assert.equal(await popup(),null);
    await read(`r64-${w}-key`,{restored,from,first,second,keyTrigger,space:!!space,
      keyboard,chosen,after,afterOpenTab:await focus()});

    await pick(1);await pick(0,8);
    assert.equal((await selection()).length,2);
    const mixedPaths=await cap();
    await read(`r64-${w}-two-paths`,{cap:mixedPaths??null});
    if(mixedPaths)await show(cap,w,h);
    await save(`r64-${w}-two-paths`);
    await pick(2);await pick(1,8);
    assert.equal((await selection()).length,2);
    const mixedShape=await cap();
    await read(`r64-${w}-path-rectangle`,{cap:mixedShape??null});
    if(mixedShape)await show(cap,w,h);
    await save(`r64-${w}-path-rectangle`);
    await key('Escape');await settle();
    assert.deepEqual(await selection(),[]);
    await read(`r64-${w}-unselected`);
    await save(`r64-${w}-unselected`);
  }
  await size(1298,1029);await settle();
  const primitives=(await controls()).find(e=>e.label==='Primitives');
  assert.ok(primitives,'visible primitives flyout');
  await click(at(primitives));await settle();
  const [px,py,pw]=primitives.box;
  const flyout=(await controls()).filter(e=>{
    const [x,y]=e.box;
    return x>=px+pw&&x<px+pw+220&&y>=py-25&&y<py+210&&!!(e.text||e.label);
  });
  await save('r64-pen-primitives');
  await log('r64-pen-primitives',{flyout});
  const line=flyout.find(e=>e.label==='Line'||e.text==='Line');
  if(line){
    const count=(await rows()).length;
    await click(at(line));await settle();
    const a=[560,540], b=[725,565];
    for(const [type,point] of [['mousePressed',a],['mouseMoved',b],['mouseReleased',b]]){
      await cdp('Input.dispatchMouseEvent',{type,x:point[0],y:point[1],button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1});
      await stable();
    }
    await until(async()=> (await rows()).length===count+1,'one new primitive line');
    const trigger=await show(()=>edge('cap'),1298,1029);
    await click(at(trigger));await settle();
    await read('r64-pen-line-tool',{trigger,opened:await until(popup,'Line Cap menu')});
    await save('r64-pen-line-tool');
    await key('Escape');await settle();
  }else{
    await key('Escape');await settle();
  }
  await pick(0);
  const heading=(await headers()).find(e=>e.text==='Stroke');
  assert.ok(heading);
  const color=(await stroke()).find(e=>e.tag==='INPUT'&&/^[\dA-F]{6}$/i.test(e.value??''));
  const remove=(await stroke()).find(e=>e.tag==='BUTTON'&&e.box[1]===color?.box[1]&&e.box[0]===1252);
  assert.ok(remove,'the visible stroke row minus button');
  await click(at(remove));await settle();
  assert.equal(await widthField(),undefined);
  assert.equal(await edge('cap'),undefined);
  await read('r64-pen-no-stroke',{heading,remove});
  await save('r64-pen-no-stroke');
}
