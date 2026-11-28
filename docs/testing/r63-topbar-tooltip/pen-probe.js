/* Read only the visible public buttons and tooltip box during an input run. */
(() => {
  const labels = ['Start presentation', 'Settings', 'Goodies'];
  const element = label => document.querySelector(`button[aria-label="${label}"]`);
  const rect = el => {
    const {x,y,width,height} = el.getBoundingClientRect();
    return [x,y,width,height];
  };
  const describe = el => el && ({
    tag:el.tagName,label:el.getAttribute('aria-label'),
    text:el.tagName==='BUTTON'?el.textContent.trim().slice(0,90):null,
    focusVisible:el.matches(':focus-visible'),tabIndex:el.tabIndex,
  });
  let run, candidates = new Map();
  function refresh() {
    candidates = new Map();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n=walker.nextNode();n;n=walker.nextNode()) {
      const label = n.textContent.trim();
      if (labels.includes(label)) {
        if (!candidates.has(label)) candidates.set(label,[]);
        candidates.get(label).push(n.parentElement);
      }
    }
  }
  new MutationObserver(records => {
    if (run && records.some(r => r.type === 'childList' || r.type === 'characterData')) refresh();
  }).observe(document.body,{subtree:true,childList:true,characterData:true});

  function tipBox(label, seed) {
    for (let el=seed;el&&el!==document.body;el=el.parentElement) {
      const style=getComputedStyle(el);
      if (style.backgroundColor==='rgba(0, 0, 0, 0)' || parseFloat(style.borderRadius)<2) continue;
      const r=rect(el);
      if (r[1]<35||r[1]>105||r[2]<20||r[3]<12||r[3]>70) return null;
      let opacity=1, transform=[];
      for (let p=seed;p;p=p.parentElement) {
        const s=getComputedStyle(p);
        opacity*=Number(s.opacity);
        if (s.transform!=='none'||s.scale!=='none'||s.translate!=='none') {
          transform.push([s.transform,s.scale,s.translate,s.transformOrigin]);
        }
      }
      const text=getComputedStyle(seed);
      const shell=el.parentElement;
      const arrow=el.querySelector('svg')??shell?.querySelector('svg');
      return {
        label,text:el.textContent.trim(),rect:r,opacity,transform,
        visibility:style.visibility,pointerEvents:style.pointerEvents,
        fill:style.backgroundColor,radius:style.borderRadius,padding:style.padding,
        foreground:text.color,size:text.fontSize,weight:text.fontWeight,
        shadow:style.boxShadow,arrow:arrow&&rect(arrow),
      };
    }
    return null;
  }
  function sample(t) {
    if (!run) return;
    const buttons=labels.map(label=>{
      const el=element(label);
      if(!el)return null;
      const s=getComputedStyle(el);
      return {label,background:s.backgroundColor,hover:el.matches(':hover'),
        focus:el.matches(':focus-visible'),shadow:s.boxShadow};
    }).filter(Boolean);
    const tips=[...candidates].flatMap(([label,seeds])=>seeds.map(seed=>tipBox(label,seed)).filter(Boolean));
    run.samples.push({t,at:performance.now(),buttons,tips,focus:describe(document.activeElement)});
    requestAnimationFrame(sample);
  }
  const events=['pointermove','mousemove','pointerdown','mousedown','pointerover','pointerout','pointerup',
    'focusin','focusout','keydown','keyup','click','pointercancel'];
  for(const type of events) window.addEventListener(type,e=>{
    if(run)run.events.push({type,entry:performance.now(),time:e.timeStamp,trusted:e.isTrusted,
      x:e.clientX,y:e.clientY,key:e.key,pointerType:e.pointerType,
      target:describe(e.target.closest?.('button')??e.target),
      related:describe(e.relatedTarget?.closest?.('button')??e.relatedTarget)});
  },{capture:true,passive:true});
  window.r63Pen={
    start() { if(run)throw Error('already sampling');run={events:[],samples:[]};refresh();requestAnimationFrame(sample); },
    stop() { const result=run;run=null;return result; },
    focus() { return describe(document.activeElement); },
    info() { return {viewport:[innerWidth,innerHeight,devicePixelRatio],
      reduced:matchMedia('(prefers-reduced-motion: reduce)').matches,
      dark:document.documentElement.classList.contains('dark'),
      className:document.documentElement.className, scheme:getComputedStyle(document.documentElement).colorScheme,
      rects:Object.fromEntries(labels.map(s=>[s,element(s)&&rect(element(s))])),
      tabs:Object.fromEntries(labels.map(s=>[s,element(s)?.tabIndex])),
    }; },
    hit(x,y) { return describe(document.elementFromPoint(x,y)?.closest('button')); },
  };
})();
