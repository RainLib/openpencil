// Read only public DOM geometry, focus, form state and displayed captions.
export function inspectPane() {
  const rect=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));
  };
  const attrs=['aria-label','aria-pressed','aria-selected','data-state','role','type','inputmode','min','max','step','title','placeholder'];
  const trim=e=>(e.innerText??'').trim();
  const info=e=>{
    if(!e)return null;
    const box=rect(e), style=getComputedStyle(e);
    return {tag:e.tagName,box,label:e.getAttribute('aria-label')||e.getAttribute('title')||trim(e).slice(0,160),
      value:'value' in e?e.value:undefined,attrs:Object.fromEntries(attrs.flatMap(k=>e.hasAttribute(k)?[[k,e.getAttribute(k)]]:[])),
      tab:e.tabIndex,bg:style.backgroundColor,cursor:style.cursor,overflow:style.overflowY,
      pointerEvents:style.pointerEvents,
      icon:e.querySelector('svg')?.getAttribute('class')??null,
      scrollHeight:e.scrollHeight,clientHeight:e.clientHeight,scrollTop:e.scrollTop,
      hasHit:e.contains(document.elementFromPoint(box[0]+box[2]/2,box[1]+box[3]/2)),
      ...(e===document.activeElement&&e.matches('input')?{selection:[e.selectionStart,e.selectionEnd]}:{})};
  };
  const rows=document.querySelector('input[aria-label="Rows"]');
  let owner=rows;
  while(owner&&owner.parentElement&&rect(owner)[2]<185)owner=owner.parentElement;
  let scroll=owner;
  while(scroll&&(!['auto','scroll'].includes(getComputedStyle(scroll).overflowY)||rect(scroll)[2]<185))scroll=scroll.parentElement;
  const names=['Rows','Key','Gain','Shimmer','Stars','Echo','Speed','Use paper colour','Source colour'];
  const inputs=Object.fromEntries(names.flatMap(name=>{
    const e=document.querySelector('input[aria-label="'+name+'"]');
    if(!e)return [];
    let row=e;
    for(let i=0;i<4&&row.parentElement&&rect(row)[2]<170;i++)row=row.parentElement;
    const [x,y,w,h]=rect(row);
    const hit=[0.15,0.5,0.92].map(u=>info(document.elementFromPoint(x+w*u,y+h/2)));
    return [[name,{field:info(e),row:info(row),parts:[...row.children].map(info),hit}]];
  }));
  const roots=scroll??owner?.parentElement??document;
  const buttons=[...roots.querySelectorAll('button')].filter(e=>rect(e)[0]>innerWidth-245);
  const modes=Object.fromEntries(['Image','Background','Object'].flatMap(n=>{
    const e=buttons.find(e=>trim(e)===n);
    return e?[[n,info(e)]]:[];
  }));
  const fields=[...roots.querySelectorAll('input')].filter(e=>rect(e)[0]>innerWidth-245).map(info);
  const leaves=[...roots.querySelectorAll('span,label,div')].filter(e=>e.childElementCount===0&&rect(e)[0]>innerWidth-245);
  const swatches=Object.fromEntries(['Ink','Paper'].flatMap(n=>{
    const leaf=leaves.find(e=>trim(e)===n);
    if(!leaf)return [];
    let row=leaf.parentElement;
    while(row&&row!==roots&&!row.querySelector('input'))row=row.parentElement;
    return row&&row!==roots?[[n,{row:info(row),input:info(row.querySelector('input')),button:info(row.querySelector('button'))}]]:[];
  }));
  return {open:!!rows,focus:info(document.activeElement),inputs,modes,fields,swatches,
    pane:scroll?info(scroll):null,header:scroll?.parentElement?info(scroll.parentElement):null,
    panelCaption:scroll?.innerText.slice(0,1500),buttons:scroll?buttons.map(info):[]};
}
