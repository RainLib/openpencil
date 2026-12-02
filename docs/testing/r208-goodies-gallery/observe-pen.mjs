import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';

function measure() {
  const round=n=>+n.toFixed(3);
  const bounds=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(round);
  };
  const gallery=[...document.querySelectorAll('[role="dialog"]')].find(e=>
    e.querySelector('button[aria-label^="Use shader example: "]'));
  if(!gallery)return null;
  const stays=e=>{
    const [x,y,w,h]=bounds(e);
    const p=document.elementFromPoint(x+w/2,y+h/2);
    return p!==null&&e.contains(p);
  };
  const label=e=>e.getAttribute('aria-label')||e.title||e.textContent.trim();
  const data=e=>{
    const s=getComputedStyle(e);
    return {label:label(e),box:bounds(e),hit:stays(e),role:e.getAttribute('role'),
      disabled:!!e.disabled||e.getAttribute('aria-disabled')==='true',
      style:[s.fontSize,s.fontWeight,s.backgroundColor,s.color,s.borderRadius,s.padding]};
  };
  const tileButtons=[...gallery.querySelectorAll('button[aria-label^="Use shader example: "]')];
  const tiles=tileButtons.map(e=>{
    const name=e.getAttribute('aria-label').slice('Use shader example: '.length);
    const sep=name.indexOf(' — ');
    const img=e.querySelector('img,video');
    const media=img?.getAttribute('src')||img?.getAttribute('poster')||'';
    let path=null;
    try{
      const url=new URL(media,location.origin);
      if(url.protocol==='https:'&&!url.search&&url.pathname.startsWith('/goodies/shader-library/')){
        path=url.origin+url.pathname;
      }
    }catch{}
    return {family:sep<0?name:name.slice(0,sep),variant:sep<0?'':name.slice(sep+3),
      box:bounds(e),hit:stays(e),media:img?.tagName??null,path};
  });
  const families=Object.entries(Object.groupBy(tiles,t=>t.family))
    .map(([family,variants])=>[family,variants.map(v=>v.variant)]);
  let scroll=tileButtons[0].parentElement;
  while(scroll&&scroll!==gallery&&!['auto','scroll'].includes(getComputedStyle(scroll).overflowY))scroll=scroll.parentElement;
  const first=tileButtons[0];
  const tileContext=[];
  for(let e=first.parentElement;e&&e!==scroll&&tileContext.length<7;e=e.parentElement){
    const style=getComputedStyle(e);
    tileContext.push({tag:e.tagName,box:bounds(e),display:style.display,columns:style.gridTemplateColumns,
      gap:style.gap,padding:style.padding,overflow:style.overflow,text:e.innerText.slice(0,240)});
  }
  return {view:[innerWidth,innerHeight,devicePixelRatio],dialog:bounds(gallery),
    header:[...gallery.querySelectorAll('h1,h2,h3,[role="heading"],[role="tab"],input')].filter(stays).slice(0,32).map(data),
    actions:[...gallery.querySelectorAll('button[aria-label]')].filter(e=>
      /^(Use Shader Example|Add Shader Fill|Apply Shader Effect|Copy Fill):/.test(e.getAttribute('aria-label'))&&stays(e)
    ).slice(0,14).map(data),
    scroll:scroll&&{box:bounds(scroll),height:scroll.scrollHeight,width:scroll.scrollWidth,top:round(scroll.scrollTop),
      padding:getComputedStyle(scroll).padding},
    tileContext,tileCount:tiles.length,families,visible:tiles.filter(t=>t.hit),
    detail:tiles.filter(t=>['Analog Video','ASCII Echo','Tube'].includes(t.family)).map(({family,variant,box,media,path})=>
      ({family,variant,box,media,path}))};
}

export async function observePenGallery({b,out,settle,until}) {
  const snapshot=()=>b.js('('+measure+')()');
  const initial=await until(snapshot,'the real Goodies shader inventory');
  assert(initial.tileCount>=100&&initial.families.some(([name])=>name==='Tube'));
  const first=initial.visible[0];
  assert(first,'one accessible live card displayed');
  const [tx,ty,tw,th]=first.box;
  const point=[tx+tw*.55,ty+th*.14];
  await b.move(point);
  await settle(320);
  const hover=await snapshot();
  assert(hover.actions.some(a=>a.label.startsWith('Apply Shader Effect:')));
  await writeFile(join(out,'hover.png'),Buffer.from(await b.shot(),'base64'));
  const [dx,dy,dw,dh]=initial.scroll.box;
  const wheel=(deltaY)=>b.cdp('Input.dispatchMouseEvent',{
    type:'mouseWheel',x:dx+dw*.55,y:dy+dh*.62,deltaX:0,deltaY,
  });
  // Row and family positions are measured relative to the scroll container,
  // not extrapolated from the pointer's wheel distance.
  const pick=initial.detail.find(t=>t.family==='ASCII Echo'&&t.variant==='Shader only');
  const desired=pick.box[1]-dy-90;
  if(desired>0)await wheel(desired);
  await settle(380);
  const scrolled=await snapshot();
  await writeFile(join(out,'scrolled.png'),Buffer.from(await b.shot(),'base64'));
  await writeFile(join(out,'catalog-order.json'),'[\n'+initial.families.map(x=>JSON.stringify(x)).join(',\n')+'\n]\n');
  const {families,...layout}=initial;
  return {layout,familyCount:families.length,firstFamilies:families.slice(0,8),lastFamilies:families.slice(-5),
    hover:{point,actions:hover.actions},scrolled:{top:scrolled.scroll.top,visible:scrolled.visible},
    ariaVersion:(await b.cdp('Browser.getVersion')).product};
}
