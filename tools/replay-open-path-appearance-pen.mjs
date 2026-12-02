// Only trusted events on the caller's freshly drawn, offline guest scratch.
import assert from 'node:assert/strict';
import {screenPng} from './replay-editor-pixels.mjs';

const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));

export async function probePathAppearanceReference({log,save,rows,guard,click,cdp,js,size,key,move,
  root,nested,rectangle,settle,at,select,inspect,sections,disclose}){
  const inRegion=(control,region)=>control.box[1]>=region.top&&control.box[1]<region.bottom;
  const appearance=async()=>{
    const pane=await inspect(), region=pane&&sections(pane).Appearance;
    const controls=region?pane.controls.filter(c=>inRegion(c,region)):[];
    const eye=controls.find(c=>c.tag==='BUTTON'&&c.tabIndex===0&&c.box[1]<region.y+35);
    const [opacity,radius]=controls.filter(c=>c.tag==='INPUT');
    return {pane,region,eye,opacity,radius,controls};
  };
  let sizeNow;
  const wheel=async dy=>{
    await guard();
    await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:sizeNow[0]-90,y:sizeNow[1]-76,deltaX:0,deltaY:dy});
    await settle();
  };
  const capture=async(name,details={})=>{
    await guard();
    const focus=await js(`(()=>{const e=document.activeElement,r=e?.getBoundingClientRect();return e&&r?{
      tag:e.tagName,label:e.getAttribute('aria-label')||e.title||e.textContent.trim().slice(0,40),
      value:e.matches('input')?e.value:null,box:[r.x,r.y,r.width,r.height]}:null})()`);
    const app=await appearance();
    await log('r75-'+name,{viewport:[...sizeNow,2],selected:(await rows()).filter(r=>r.selected==='true'),focus,...app,...details});
    return screenPng(await save('r75-'+name));
  };
  const tooltip=async control=>{
    await guard();await move(at(control));await pause(650);
    return js(`Array.from(document.querySelectorAll('[role=tooltip],[data-state=delayed-open]'),e=>e.textContent.trim()).filter(Boolean)`);
  };
  const replace=async(field,value)=>{
    await guard();await click(at(field));
    await cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'a',code:'KeyA',modifiers:4,commands:['selectAll']});
    await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:4});
    await cdp('Input.insertText',{text:value});await key('Enter');await settle();
  };
  for(const [w,h] of [[1298,1029],[820,700]]){
    sizeNow=[w,h];await size(w,h,2);await settle();
    for(const [which,target] of [['root',root],['frame',nested]]){
      const prefix=w+'-'+which;
      await select(target);await wheel(-1500);
      for(const expanded of [false,true]){
        await disclose(expanded);
        const stage=prefix+(expanded?'-open':'-closed');
        const {region,eye,opacity,radius}=await appearance();
        assert.ok(region&&eye&&opacity&&radius);
        assert.equal(opacity.value,'100');assert.equal(opacity.disabled,false);
        assert.equal(radius.disabled,true);assert.equal(radius.value,'0');
        await capture(stage);
        await capture(stage+'-eye-hover',{tooltip:await tooltip(eye)});
        const prefixControl=(await appearance()).controls.find(c=>c.tag==='BUTTON'&&c.box[0]===opacity.box[0]&&c.box[1]===opacity.box[1]);
        await capture(stage+'-opacity-hover',{tooltip:prefixControl?await tooltip(prefixControl):[]});
        await wheel(128);await capture(stage+'-scrolled');await wheel(-1500);
      }
      await disclose(false);
      const initial=await appearance();
      await click(at(initial.opacity));await key('Tab','Tab',8);await settle();
      await capture(prefix+'-shift-tab-from-opacity');
      const before=await capture(prefix+'-before-values');
      await replace((await appearance()).opacity,'43');
      assert.equal((await appearance()).opacity.value,'43');
      const edited=await capture(prefix+'-opacity-43');
      await key('z','KeyZ',4);await settle();
      assert.equal((await appearance()).opacity.value,'100');
      await capture(prefix+'-opacity-undo');
      await click(at((await appearance()).eye));await settle();
      const hidden=await capture(prefix+'-hidden');
      await key('z','KeyZ',4);await settle();
      const shown=await capture(prefix+'-visibility-undo');
      await click(at((await appearance()).eye));await settle();
      await click(at((await appearance()).eye));await settle();
      const shownAgain=await capture(prefix+'-visibility-reenabled');
      const points=which==='frame'&&w===1298?[[860,424],[860,400]]:[];
      const colors=im=>points.map(([x,y])=>[...im.pixel(x*2,y*2)]);
      const full=colors(before),editedPixels=colors(edited),hiddenPixels=colors(hidden);
      assert.deepEqual(colors(shown),full);assert.deepEqual(colors(shownAgain),full);
      if(points.length){
        assert.deepEqual(full,[[0,0,0],[255,255,255]]);
        assert.deepEqual(editedPixels,[[145,145,145],[255,255,255]]);
        assert.deepEqual(hiddenPixels,[[255,255,255],[255,255,255]]);
      }
      await log('r75-'+prefix+'-actual-pixels',{points,full,edited:editedPixels,hidden:hiddenPixels,undo:colors(shown),reenabled:colors(shownAgain)});
    }
    await select(rectangle);await wheel(-1500);await capture(w+'-rectangle');
  }
  // The existing layer menu is the lock authority. Do not invent a lock
  // shortcut or interpret a hidden/collapsed inspector as a disabled field.
  await select(nested);await wheel(-1500);
  const item=(await rows()).find(r=>r.label===nested.label&&r.level===nested.level);
  await guard();await click([item.box[0]+134,item.box[1]+item.box[3]/2],{button:'right'});await settle();
  const menu=()=>js(`Array.from(document.querySelectorAll('[role=menuitem]'),e=>{
    const r=e.getBoundingClientRect();return {text:e.textContent.trim(),disabled:e.getAttribute('aria-disabled'),box:[r.x,r.y,r.width,r.height]};
  }).filter(e=>e.box[2]>0&&e.box[3]>0)`);
  const commands=await menu();await capture('lock-menu',{commands});
  const settings=commands.find(c=>c.text==='Settings');
  if(settings){await move(at(settings));await pause(700);await capture('settings-menu',{commands:await menu()});}
  const lock=(await menu()).find(c=>/^Lock\b/.test(c.text)&&c.disabled!=='true');
  if(lock){
    await guard();await click(at(lock));await settle();await capture('locked');
    await guard();await click([item.box[0]+134,item.box[1]+item.box[3]/2]);await settle();
    await capture('locked-reselected');
  }
}
