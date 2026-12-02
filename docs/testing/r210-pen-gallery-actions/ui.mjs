import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export const small='ASCII Echo — Shader only';
export const large='ASCII Echo — Real usage scene';
export const actions=['Use Shader Example','Add Shader Fill','Apply Shader Effect','Copy Fill'];
export const center=([x,y,w,h])=>[x+w/2,y+h/2];
const matches=(s,a)=>s.label.toLowerCase()===a.toLowerCase();

function inspect(names) {
  const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));};
  const label=e=>e?.getAttribute('aria-label')||e?.title||e?.innerText?.trim()||'';
  const describe=e=>{
    const r=box(e), [x,y,w,h]=r;
    const p=document.elementFromPoint(x+w/2,y+h/2);
    const style=getComputedStyle(e);
    return {tag:e.tagName,role:e.getAttribute('role')??(e.tagName==='BUTTON'?'button':null),
      explicitRole:e.getAttribute('role'),label:label(e).slice(0,150),text:e.innerText?.trim().slice(0,100),
      box:r,hit:!!p&&e.contains(p),disabled:!!e.disabled||e.getAttribute('aria-disabled')==='true',
      selected:e.getAttribute('aria-selected'),expanded:e.getAttribute('aria-expanded'),
      type:e instanceof HTMLInputElement?e.type:null,
      placeholder:e.getAttribute('placeholder'),icon:e.querySelector('svg')?.getAttribute('class'),
      pressed:e.getAttribute('aria-pressed'),state:e.getAttribute('data-state'),
      display:style.display,visibility:style.visibility,opacity:style.opacity,pointerEvents:style.pointerEvents,
      title:e.title||null};
  };
  const visible=e=>{
    const [x,y,w,h]=box(e);
    return w>1&&h>1&&x+w>0&&y+h>0&&x<innerWidth&&y<innerHeight&&getComputedStyle(e).visibility==='visible';
  };
  const q=(s,root=document)=>[...root.querySelectorAll(s)];
  const controls='button,[role=tab],[role=option],[role^=menuitem],[role=combobox],input';
  const buttons=q(controls).filter(e=>visible(e)&&!e.getAttribute('aria-label')?.match(/^(?:Use Shader Example|Add Shader Fill|Apply Shader Effect|Copy Fill):/i)).map(describe);
  const section=name=>{
    const heading=q('span,label,div').find(e=>!e.childElementCount&&e.innerText?.trim()===name&&
      box(e)[0]>innerWidth-244&&!e.closest('[role=dialog]'));
    let group=heading;
    while(group?.parentElement&&(box(group)[3]<=36||
      name==='Export'&&box(group)[3]<260&&!q(controls,group).some(x=>/^(?:PNG|JPE?G|PDF|WEBP|SVG)$/.test(label(x)))))group=group.parentElement;
    return group&&{box:box(group),text:group.innerText.trim().slice(0,220),controls:q(controls,group).filter(visible).map(describe)};
  };
  const dialogs=q('[role=dialog]').filter(visible);
  const card=dialogs.find(e=>q('[role=combobox]',e).some(c=>/^(Inner Shadow|Drop Shadow|Shader)$/.test(label(c)))&&box(e)[2]<318);
  const gallery=dialogs.find(e=>q('button[aria-label]',e).some(x=>/^Use shader example: /.test(label(x))));
  const goodies=gallery??dialogs.find(e=>q('[role=tab],button',e).some(x=>label(x)==='Shaders'));
  const tiles={};
  let scroll=null;
  if(gallery)for(const name of names) {
    const base=q('button[aria-label]',gallery).find(e=>label(e)==='Use shader example: '+name);
    if(!base)continue;
    if(!scroll) {
      let s=base;
      while(s&&s!==gallery&&!['auto','scroll'].includes(getComputedStyle(s).overflowY))s=s.parentElement;
      if(s)scroll={box:box(s),top:s.scrollTop};
    }
    const parent=base.parentElement;
    const commands=q('button[aria-label]',gallery)
      .filter(e=>['Use Shader Example','Add Shader Fill','Apply Shader Effect','Copy Fill'].some(a=>label(e)===a+': '+name))
      .map(describe);
    const img=base.querySelector('img,video');
    tiles[name]={body:describe(base),commands,parent:box(parent),image:img?.naturalWidth?[img.naturalWidth,img.naturalHeight]:null};
  }
  const geometry={};
  for(const e of q('input').filter(e=>visible(e)&&box(e)[0]>innerWidth-244)) {
    if(!/^-?\d+(?:\.\d+)?$/.test(e.value))continue;
    for(let p=e.parentElement,j=0;p&&j<3;p=p.parentElement,j++) {
      const text=p.innerText.trim();
      if(/^[XYWH]$/.test(text)){geometry[text]=Number(e.value);break;}
    }
  }
  return {
    geometry,view:[innerWidth,innerHeight,devicePixelRatio],dark:matchMedia('(prefers-color-scheme:dark)').matches,
    buttons,layers:q('[role=treeitem]').filter(visible).map(describe),
    fill:section('Fill'),effect:section('Effects'),export:section('Export'),
    card:card&&{box:box(card),text:card.innerText.slice(0,180),controls:q(controls,card).map(describe)},
    goodies:goodies&&{box:box(goodies),tabs:q('[role=tab]',goodies).map(describe),scroll,tiles},
    notices:q('[data-sonner-toast],[role=status],[role=alert]').filter(visible)
      .map(e=>e.innerText.trim().slice(0,180)).filter(Boolean).slice(-10),
    focus:document.activeElement?.tagName,
  };
}

export function browserUi(b,names=[small,large]) {
  const read=()=>b.js('('+inspect+')('+JSON.stringify(names)+')');
  const find=(f,name,ms=5000)=>until(async()=>f(await read()),name,ms);
  const settle=async(ms=160)=>{await delay(ms);await b.stable();};
  const click=x=>b.click(center(x.box));
  const choose=(label,filter=()=>true)=>find(s=>s.buttons.find(x=>x.hit&&!x.disabled&&matches(x,label)&&filter(x)),label);
  const button=async(name,f)=>click(await choose(name,f));
  const sidebar=async()=>{
    if(!(await read()).buttons.some(x=>matches(x,'Layers')&&x.hit))await button('Sidebar');
  };
  const keepLayers=async()=>{
    await sidebar();
    await settle(210);
    for(let i=0;i<3;i++) {
      const s=await read();
      if(s.layers.length)return;
      const f=s.buttons.find(x=>x.hit&&matches(x,'Layers'));
      if(!f)return;
      await click(f);
      await settle(300);
    }
  };
  const sectionButton=(section,f,name)=>find(s=>s[section]?.controls.find(x=>x.hit&&!x.disabled&&f(x)),name);
  const addEffect=async(type)=>{
    const plus=await sectionButton('effect',x=>x.icon?.includes('plus'),'Effects add button');
    await click(plus);
    const opt=await find(s=>s.buttons.find(x=>x.hit&&!x.disabled&&matches(x,type)&&/option|menuitem/.test(x.role??'')),type,1800).catch(()=>null);
    if(opt)await click(opt);else await button(type);
    await settle();
    return read();
  };
  const openGoodies=async(targeted=false)=>{
    if(targeted) {
      if(!(await read()).card?.controls.some(x=>matches(x,'Shader')&&x.role==='combobox')) {
        await click(await sectionButton('effect',x=>matches(x,'Shader'),'existing Shader row'));
      }
      await button('Shader Gallery...');
    } else {
      const direct=(await read()).buttons.find(x=>x.hit&&matches(x,'Goodies'));
      if(direct)await click(direct);
      else {
        await button('Command palette');
        await b.cdp('Input.insertText',{text:'Goodies'});
        const item=await find(s=>s.buttons.find(x=>x.hit&&/Goodies/i.test(x.label)&&x.role==='option'),'Goodies in command palette');
        await click(item);
      }
    }
    let s=await find(s=>s.goodies&&s,'opened actual Goodies');
    if(!s.goodies.tiles[small]){
      const tab=s.goodies.tabs.find(t=>matches(t,'Shaders')&&t.hit)??await choose('Shaders');
      await click(tab);
      s=await find(s=>s.goodies?.tiles[small]&&s,'Goodies Shaders tab');
    }
    await settle();
    return s;
  };
  const wheel=(point,deltaY)=>b.cdp('Input.dispatchMouseEvent',{
    type:'mouseWheel',x:point[0],y:point[1],deltaX:0,deltaY,
  });
  const away=async()=>{
    const g=(await read()).goodies;
    if(g)await b.move([g.box[0]+g.box[2]/2,g.box[1]+23]);
    await settle();
  };
  const hover=async(name)=>{
    await away();
    let g=(await read()).goodies,t=g?.tiles[name], first;
    assert(t,'known shipped tile rendered');
    for(let i=0;i<6;i++) {
      const a=g.scroll.box, r=t.body.box;
      const dy=r[1]+r[3]-(a[1]+a[3])+32;
      if(t.body.hit&&dy<=0&&r[1]>=a[1]+3)break;
      const delta=r[1]<a[1]+3?r[1]-a[1]-28:Math.max(dy,110);
      await wheel([a[0]+a[2]*.54,a[1]+a[3]*.60],delta);
      await settle(200);
      g=(await read()).goodies;t=g.tiles[name];
    }
    // End the wheel-induced hover before measuring the idle tile.
    await away();
    first=(await read()).goodies.tiles[name];
    const [x,y,w,h]=first.body.box;
    const point=[x+w*.53,y+h*.14];
    await b.move(point);
    await settle(290);
    const hovered=await find(s=>s.goodies?.tiles[name]?.commands.length===4&&s.goodies.tiles[name],
      'all four real hover controls for '+name);
    const points=[point,[x+w*.53,y+2],[x+3,y+h*.48],[x+w-3,y+h*.52],[x+w*.53,y+h-2]];
    const owners=await b.js('('+((points)=>{
      return points.map(([x,y])=>{
        const hit=document.elementFromPoint(x,y), e=hit?.closest('button');
        return {point:[x,y],owner:e?.getAttribute('aria-label')??null,tag:hit?.tagName};
      });
    })+')('+JSON.stringify(points)+')');
    const bodyPoint=owners.find(o=>o.owner==='Use shader example: '+name)??null;
    return {idle:first,hovered,bodyPoint,bodyProbes:owners};
  };
  const command=async(name,action,measurement)=>{
    if(action==='body'){
      assert(measurement.bodyPoint,'hittable non-action body of the hovered tile');
      return b.click(measurement.bodyPoint.point);
    }
    const item=await find(s=>s.goodies?.tiles[name]?.commands.find(x=>x.hit&&x.label===action+': '+name),action);
    return click(item);
  };
  const close=async()=>{
    if((await read()).goodies) {
      await b.key('Escape');
      await find(s=>!s.goodies,'Escape closes gallery');
      await settle();
    }
  };
  const state=()=>read().then(s=>({
    galleryOpen:!!s.goodies,card:s.card?{text:s.card.text,types:s.card.controls.filter(x=>x.role==='combobox').map(x=>x.label),
      sourceField:s.card.controls.some(x=>x.placeholder==='Shader path or URL')}:null,
    layers:s.layers.map(x=>({name:x.label,selected:x.selected,expanded:x.expanded})),
    geometry:s.geometry,fill:s.fill?.text??null,effects:s.effect?.text??null,notices:s.notices,focus:s.focus,
  }));
  return {read,find,settle,click,button,choose,sidebar,keepLayers,sectionButton,addEffect,openGoodies,hover,command,close,state};
}
