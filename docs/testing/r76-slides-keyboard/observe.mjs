// Read public DOM semantics and trusted input, never Pen's editor state.
export function observe() {
  const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];};
  function describe(e) {
    if(!(e instanceof Element))return null;
    const s=getComputedStyle(e), r=box(e);
    const show=e.matches(':focus-visible');
    return {tag:e.tagName,role:e.getAttribute('role'),
      label:e.getAttribute('aria-label')??(e.tagName==='BUTTON'?e.textContent.trim():null), id:e.id||null,
      value:e.matches('input')?e.value:null, selected:e.getAttribute('aria-selected'),
      focused:e===document.activeElement, focusVisible:show,
      outline:show?[s.outlineStyle,s.outlineWidth,s.outlineColor]:null,
      pos:e.getAttribute('aria-posinset'),size:e.getAttribute('aria-setsize'),
      rect:e.dataset.opBounds?.split(',').map(Number)??[r[0],r[1],r[0]+r[2],r[1]+r[3]],
    };
  }
  const events=[];
  for(const name of ['keydown','keyup','focusin','focusout','pointerup','wheel']) {
    addEventListener(name,e=>events.push({name,at:performance.now(),timestamp:e.timeStamp,
      trusted:e.isTrusted,key:e.key,code:e.code,which:e.keyCode,shift:e.shiftKey,meta:e.metaKey,ctrl:e.ctrlKey,
      alt:e.altKey,target:describe(e.target),dx:e.deltaX,dy:e.deltaY}),{capture:true,passive:true});
  }
  window.r76=(drain=true)=>{
    const tree=[...document.querySelectorAll('[role=tree]')].find(e=>e.querySelector('[role=treeitem]'));
    let scroller=tree;
    while(scroller&&!(['auto','scroll'].includes(getComputedStyle(scroller).overflowY)))scroller=scroller.parentElement;
    const clip=scroller?.getBoundingClientRect();
    const rows=[...document.querySelectorAll('[role=treeitem]')].map(e=>{
      const data=describe(e), [l,t,r,b]=data.rect;
      return {...data,visible:r>l&&b>t&&r>0&&l<innerWidth&&t<(clip?.bottom??innerHeight)&&b>(clip?.top??0)};
    });
    return {focus:describe(document.activeElement),
      activeDescendant:describe(document.getElementById(tree?.getAttribute('aria-activedescendant')??'')),
      scroll:scroller?[scroller.scrollTop,scroller.scrollHeight,scroller.clientHeight]:null,
      rows,menus:[...document.querySelectorAll('[role=menuitem]')].map(describe),events:drain?events.splice(0):[]};
  };
}

export async function dispatchKey(call,key,mods=0) {
  const codes={ArrowLeft:[37],ArrowUp:[38],ArrowRight:[39],ArrowDown:[40],Home:[36],End:[35],
    Escape:[27],Enter:[13],Tab:[9],' ':[32,'Space'],z:[90,'KeyZ']};
  const entry=codes[key];
  if(!entry)throw Error('Unmapped real keyboard key: '+key);
  const [windowsVirtualKeyCode,code=key]=entry;
  for(const type of ['rawKeyDown','keyUp'])await call('Input.dispatchKeyEvent',{
    type,key,code,modifiers:mods,windowsVirtualKeyCode,
  });
}
