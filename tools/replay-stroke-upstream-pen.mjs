// R70 measures section boundaries in the same disposable, offline drawing.
import assert from 'node:assert/strict';
import {until} from './replay-layer-tree-browser.mjs';

export async function probeStrokeUpstream({log,save,rows,controls,guard,click,stable,cdp,js,size}){
  await js(`(()=>{
    const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const visible=e=>{const [,,w,h]=box(e);return w>0&&h>0&&getComputedStyle(e).visibility==='visible';};
    const headlines=new Set(['Context','Alignment','Position','Layout','Dimensions','Appearance',
      'Fill','Stroke','Effects','Motion','Interactions','Code','Export']);
    window.r70Panel=()=>{
      const panels=[...document.querySelectorAll('div,aside,section')].filter(e=>visible(e)&&e.clientWidth>=208&&
        box(e)[0]>=innerWidth-232&&getComputedStyle(e).overflowY.match(/scroll|auto/));
      const rail=panels.find(p=>[...p.querySelectorAll('div,span,label')].some(
        e=>!e.childElementCount&&e.textContent.trim()==='Stroke'&&visible(e)));
      if(!rail)return null;
      const leaves=[...rail.querySelectorAll('div,span,label,h1,h2,h3,h4,button')].filter(e=>
        visible(e)&&headlines.has(e.textContent.trim())&&(!e.childElementCount||
          (e.tagName==='BUTTON'&&![...e.children].some(c=>c.textContent.trim()===e.textContent.trim()))));
      const read=e=>({text:e.textContent.trim().replace(/\\s+/g,' ').slice(0,38),box:box(e),
        tag:e.tagName,role:e.getAttribute('role'),value:e.matches('input')?e.value:null,
        label:e.getAttribute('aria-label')||e.title||null});
      const styling=e=>{const c=getComputedStyle(e);return {box:box(e),borderTop:c.borderTopWidth,
        borderBottom:c.borderBottomWidth,paddingTop:c.paddingTop,paddingBottom:c.paddingBottom};};
      const sections=leaves.map(e=>{
        const parents=[];
        for(let p=e.parentElement;p&&p!==rail;p=p.parentElement){
          const metrics=styling(p);
          if(metrics.box[2]>=150)parents.push(metrics);
        }
        return {heading:read(e),parents};
      });
      return {rail:box(rail),scroll:rail.scrollTop,content:rail.scrollHeight,client:rail.clientHeight,sections,
        fields:[...rail.querySelectorAll('input,button,[role=combobox]')].filter(visible).map(read)};
    };
  })()`);
  const inspect=()=>js('r70Panel()');
  const at=({box:[x,y,w,h]})=>[x+w/2,y+h/2];
  const settle=async()=>{await new Promise(r=>setTimeout(r,230));await stable();};
  const fresh=async idx=>{
    await guard();
    const layer=(await rows()).filter(r=>r.level===2)[idx];
    assert.ok(layer);
    await click([layer.box[0]+135,layer.box[1]+layer.box[3]/2]);await settle();
    assert.deepEqual((await rows()).filter(r=>r.selected==='true').map(r=>r.box),[layer.box]);
  };
  for(const [w,h] of [[1298,1029],[820,700]]){
    await size(w,h);await settle();
    const wheel=async delta=>{
      await guard();
      await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:w-105,y:h-75,deltaX:0,deltaY:delta});
      await settle();
    };
    const toggle=async()=>{
      await guard();
      const chip=(await controls()).find(e=>e.tag==='BUTTON'&&e.box[0]>w-54&&e.box[1]>=55&&
        e.box[1]<88&&e.box[2]===24);
      assert.ok(chip,'ordinary Inspector disclosure');
      await click(at(chip));await settle();
      return chip.box;
    };
    for(const [index,kind] of [[0,'diagonal-path'],[1,'horizontal-path'],[2,'filled-rectangle']]){
      await fresh(index);await wheel(-1700);
      const collect=async(state,control=null)=>{
        const panel=await inspect(),stage=`r70-pen-${w}-${kind}-${state}`;
        await log(stage,{viewport:[w,h,2],panel,control,selection:(await rows()).filter(r=>r.selected==='true')});
        await save(stage);return panel;
      };
      const top=await collect('open');
      assert.ok(top?.sections.some(s=>s.heading.text==='Stroke'));
      if(kind==='horizontal-path'){
        const context=top.fields.find(f=>f.tag==='BUTTON'&&f.text==='Context');
        assert.ok(context,'actual Context disclosure');
        await click(at(context));await settle();
        const contextOpen=await collect('context-expanded',context.box);
        const start=p=>p.sections.find(s=>s.heading.text==='Stroke').heading.box[1];
        assert.ok(start(contextOpen)>start(top));
        const actual=contextOpen.fields.find(f=>f.tag==='BUTTON'&&f.text==='Context');
        await click(at(actual));await settle();
        assert.deepEqual((await inspect()).sections,top.sections,'Context closes without changed section geometry');
      }
      await wheel(w===820?240:38);
      const scrolled=await collect('scrolled');
      assert.ok(scrolled.scroll>0||scrolled.content<=scrolled.client);
      assert.deepEqual(scrolled.sections.map(s=>s.heading.text),top.sections.map(s=>s.heading.text));
      assert.deepEqual(scrolled.sections.map(s=>s.heading.box[1]+scrolled.scroll),top.sections.map(s=>s.heading.box[1]));
      await wheel(-1700);
      const hide=await toggle();
      assert.equal(await collect('folded',hide),null);
      assert.equal((await rows()).filter(r=>r.selected==='true').length,1);
      const show=await toggle();
      await until(inspect,'Inspector expanded on the same node');
      const reopened=await collect('reopened',show);
      assert.deepEqual(reopened.sections,top.sections);
    }
  }
}
