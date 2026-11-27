// Passive rendered DOM and WAAPI sampling on the public Pen scratch page.
(() => {
  const text = el => el?.textContent?.trim().replace(/\s+/g, ' ')?.slice(0,160) ?? '';
  const box = el => {
    const r = el.getBoundingClientRect();
    return [r.left,r.top,r.width,r.height].map(v=>Math.round(v*1000)/1000);
  };
  const icons = el => Array.from(el.querySelectorAll('svg'), icon=>[...icon.classList]);
  const describe = el => el && ({tag:el.tagName, role:el.getAttribute('role'),
    label:el.getAttribute('aria-label'), title:el.getAttribute('title'), text:el===document.body?'':text(el),
    state:el.getAttribute('data-state'), controls:el.getAttribute('aria-controls'),
    selected:el.getAttribute('aria-selected'), expanded:el.getAttribute('aria-expanded'),
    disabled:el.hasAttribute('data-disabled')||el.getAttribute('aria-disabled')==='true',
    key:el.getAttribute('aria-keyshortcuts'), box:box(el), icons:el===document.body?[]:icons(el)});
  const describeMenu = el => {
    const style = getComputedStyle(el);
    return {box:box(el), side:el.getAttribute('data-side'), align:el.getAttribute('data-align'),
      state:el.getAttribute('data-state'), opacity:style.opacity, transform:style.transform,
      origin:style.transformOrigin, color:style.backgroundColor, radius:style.borderTopLeftRadius,
      pointerEvents:style.pointerEvents, border:style.border, animationName:style.animationName,
      animations:el.getAnimations().map(a=>({name:a.animationName,currentTime:a.currentTime,
        timing:a.effect.getTiming(), frames:a.effect.getKeyframes()})),
      entries:[...el.querySelectorAll('[role=menuitem],[role=separator]')].map(describe)};
  };
  const menus = () => [...document.querySelectorAll('[role=menu]')].map(describeMenu);
  const find = prefix => [...document.querySelectorAll('[role=menuitem]')].find(el=>text(el).startsWith(prefix));
  const sample = () => ({menus:menus(),focus:describe(document.activeElement),
    selected:[...document.querySelectorAll('[role=treeitem][aria-selected=true]')].map(describe)});
  window.r18Reference = {sample, point(prefix) {
    const el=find(prefix); if(!el) return null;
    const [x,y,w,h]=box(el); return [x+w/2,y+h/2];
  }, arm(type, duration) {
    const trace = {event:null,before:sample(),samples:[],focus:[],done:false};
    this.trace=trace;
    const first = event => {
      if (!event.isTrusted) return;
      window.removeEventListener(type,first,true);
      trace.event = {type:event.type,key:event.key,x:event.clientX,y:event.clientY,
        target:describe(event.target instanceof Element?event.target:null),trusted:event.isTrusted};
      const t0=performance.now();
      const focus = e=>trace.focus.push({ms:performance.now()-t0,type:e.type,target:describe(e.target)});
      document.addEventListener('focusin',focus,true);
      document.addEventListener('focusout',focus,true);
      let prior='';
      const tick=()=>{
        const now=performance.now()-t0, value=sample(), sig=JSON.stringify(value);
        if (sig!==prior || now>=duration) trace.samples.push({ms:now,...value});
        prior=sig;
        if (now<duration) requestAnimationFrame(tick);
        else {
          trace.done=true;
          document.removeEventListener('focusin',focus,true);
          document.removeEventListener('focusout',focus,true);
        }
      };
      requestAnimationFrame(tick);
    };
    window.addEventListener(type,first,true);
    return true;
  }};
  return {width:innerWidth,height:innerHeight,dpr:devicePixelRatio,zoom:visualViewport.scale,
    dark:matchMedia('(prefers-color-scheme:dark)').matches, reduced:matchMedia('(prefers-reduced-motion:reduce)').matches,
    visibility:document.visibilityState, offline:!navigator.onLine};
})()
