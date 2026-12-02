// Anonymous, locally authored Path header comparisons. The caller is offline.
import assert from 'node:assert/strict';
import {until} from './replay-layer-tree-browser.mjs';

export async function probeOpenPathHeader({log,save,rows,guard,click,stable,cdp,js,size,key,press,
  ensureStroke,nested,rectangle,move,out,contextReplay}){
  const settle=async()=>{await new Promise(r=>setTimeout(r,180));await stable();};
  const at=({box:[x,y,w,h]})=>[x+w/2,y+h/2];
  const match=(a,b)=>a.label===b.label&&a.level===b.level;
  const select=async target=>{
    await guard();const item=(await rows()).find(r=>match(r,target));assert.ok(item,target.label);
    await click([item.box[0]+135,item.box[1]+item.box[3]/2]);await settle();
    const selected=(await rows()).filter(r=>r.selected==='true');
    assert.equal(selected.length,1);assert.ok(match(selected[0],target));
  };
  await size(1298,1029,2);await settle();
  await key('Escape');await stable();
  await press('Pen');
  for(const x of [740,892]){await guard();await click([x,683]);await stable();}
  await key('Escape');await stable();await press('Move');
  const root=await until(async()=> (await rows()).find(r=>r.level===1&&r.label.startsWith('Path')),
    'a newly drawn root Path outside the original Frame');
  await select(root);await ensureStroke();
  await js(`(()=>{
    const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
    const text=e=>e.textContent.trim().replace(/\\s+/g,' ').slice(0,90);
    const names=new Set(['Context','Alignment','Position','Layout','Dimensions','Appearance','Fill','Stroke','Effects','Code','Export']);
    const read=e=>{
      const s=getComputedStyle(e);
      return {text:text(e),box:box(e),tag:e.tagName,role:e.getAttribute('role'),
        label:e.getAttribute('aria-label')||e.title||e.placeholder||null,
        value:e.matches('input,textarea')?e.value:null,disabled:e.matches(':disabled'),
        ariaDisabled:e.getAttribute('aria-disabled'),expanded:e.getAttribute('aria-expanded'),
        readonly:e.matches('[readonly]'),tabIndex:e.tabIndex,pointer:s.pointerEvents};
    };
    window.r71Read=()=>{
      const panels=[...document.querySelectorAll('div,aside,section')].filter(e=>e.clientWidth>=210&&
        box(e)[0]>=innerWidth-232&&getComputedStyle(e).overflowY.match(/scroll|auto/));
      const rail=panels.find(p=>[...p.querySelectorAll('div,span,label')].some(
        e=>!e.childElementCount&&text(e)==='Stroke'));
      if(!rail)return null;
      const labels=[...rail.querySelectorAll('div,span,label,button')].filter(e=>names.has(text(e))&&
        (!e.childElementCount||(e.tagName==='BUTTON'&&![...e.children].some(c=>text(c)===text(e)))));
      const sections=labels.map(e=>({heading:read(e),region:[e,...ancestors(e,rail)].find(p=>
        box(p)[2]>=180&&getComputedStyle(p).borderTopWidth==='1px')?.getBoundingClientRect()?.toJSON()??null}));
      return {rail:box(rail),scroll:rail.scrollTop,sections,
        controls:[...rail.querySelectorAll('button,input,textarea,[contenteditable],[role=combobox]')]
          .filter(e=>box(e)[2]>2&&box(e)[3]>2).map(read),
        focus:rail.contains(document.activeElement)?read(document.activeElement):null};
    };
    function* ancestors(e,rail){for(let p=e.parentElement;p&&p!==rail;p=p.parentElement)yield p;}
  })()`);
  const inspect=()=>js('r71Read()');
  const context=p=>p.controls.find(r=>r.tag==='BUTTON'&&r.text==='Context');
  const information=p=>context(p)?.expanded==='true'
    ?p.controls.find(r=>r.tag==='TEXTAREA'||r.label==='Context information'):undefined;
  const sections=p=>Object.fromEntries(p.sections.filter(s=>s.region).toReversed().map(s=>[s.heading.text,s.region]));
  const position=p=>{
    const start=sections(p).Position?.y;
    return p.controls.filter(r=>r.tag==='INPUT'&&r.box[1]>=start&&r.box[1]<start+106).map(r=>r.value);
  };
  const disclose=async open=>{
    const before=context(await inspect());assert.ok(before);
    if(before.expanded===String(open))return;
    await guard();await click(at(before));
    await settle();
    if(open)await until(async()=>context(await inspect())?.expanded==='true','real Context opens');
  };
  if(contextReplay)return contextReplay({log,save,rows,guard,click,stable,cdp,js,size,key,move,out,
    root,nested,rectangle,settle,at,select,inspect,context,information,sections,disclose});
  for(const [w,h] of [[1298,1029],[820,700]]){
    await size(w,h);await settle();
    const collect=async(name,control=null)=>{
      const pane=await inspect();assert.ok(pane,name);
      const stage='r71-pen-'+w+'-'+name;
      await log(stage,{viewport:[w,h,2],selection:(await rows()).filter(r=>r.selected==='true'),pane,control});
      await save(stage);return pane;
    };
    for(const [kind,target] of [['root',root],['nested',nested]]){
      await select(target);
      const top=await collect(kind+'-initial');
      const opener=context(top);assert.ok(opener,'real Context control');
      await disclose(true);
      const expanded=await collect(kind+'-expanded',opener);
      if(opener.expanded==='false')assert.ok(sections(expanded).Context.height>sections(top).Context.height);
      const field=information(expanded);
      if(field&&!field.disabled&&!field.readonly&&field.ariaDisabled!=='true'){
        await click(at(field));
        await cdp('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'a',code:'KeyA',modifiers:4,commands:['selectAll']});
        await cdp('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:4});
        const note='R71 '+kind+' '+w;
        await cdp('Input.insertText',{text:note});await settle();
        const typed=await collect(kind+'-typed',field);
        assert.equal(information(typed)?.value,note,'the real input accepts text');
        // Preserve both the immediate draft and its visible outcome after a
        // settled blur, without assuming what the offline guest can save.
        const bounds=sections(typed).Alignment;
        await click([bounds.x+125,bounds.y+13]);
        await new Promise(r=>setTimeout(r,800));
        await collect(kind+'-committed-draft');
      }
      await select(rectangle);await collect(kind+'-rectangle-switch');
      await select(target);const back=await collect(kind+'-selected-again');
      if(!information(back)){await disclose(true);}
      await collect(kind+'-restored-editor');
      const pane=await inspect(), box=sections(pane).Alignment;
      const buttons=pane.controls.filter(r=>r.tag==='BUTTON'&&r.label?.startsWith('Align ')&&r.box[1]>box.y&&r.box[1]<box.y+box.height);
      assert.equal(buttons.length,6,'real neighbouring alignment controls');
      assert.ok(buttons.every(b=>b.disabled===(kind==='root')));
      await guard();await click(at(buttons[0]));await settle();
      const after=await collect(kind+'-align-click',{trigger:buttons[0],beforePosition:position(pane)});
      assert.equal(position(pane).length,3,'XY and angle refer to the top-level Position section');
      if(kind==='nested'){
        assert.notEqual(position(pane)[0],'0','the comparison starts from a displaced path');
        assert.deepEqual(position(after),['0',...position(pane).slice(1)]);
        await key('z','KeyZ',4);await settle();
        assert.deepEqual(position(await inspect()),position(pane),'scratch alignment undo');
        await collect(kind+'-align-undone');
      } else assert.deepEqual(position(after),position(pane));
    }
  }
}
