/* Test-only live pointer chronology and bridge command signatures.
 * R15 still owns rAF/submit and optional Wasm stack observation. */
(() => {
  let run, current;
  const now = () => performance.now();
  const describe = e => e instanceof Element ? {
    tag:e.tagName, role:e.getAttribute('role'), label:e.getAttribute('aria-label'),
    id:e.id || null,
  } : null;
  const events = ['pointermove','mousemove','pointerout','mouseout','pointerdown','mousedown','mouseup',
    'keydown','keyup','focusin','focusout','beforeinput','input','compositionend'];
  for (const type of events) window.addEventListener(type,e=>{
    if (!run) return;
    run.events.push({
      type,entry:now(),time:e.timeStamp,trusted:e.isTrusted,x:e.clientX,y:e.clientY,key:e.key,
      data:e.data,target:describe(e.target),related:describe(e.relatedTarget),focus:describe(document.activeElement),
    });
  },{capture:true,passive:true});

  function add(signature, text) {
    for (let j=0;j<text.length;j++) {
      const c=text.charCodeAt(j);
      signature.a=Math.imul(signature.a^c,16777619);
      signature.b=Math.imul(signature.b+c,1597334677);
    }
  }

  function instrument(bridge) {
    const target=Object.keys(bridge).filter(k=>typeof bridge[k]==='function' &&
      (/^(draw|fill|stroke|clip|clear|save|restore|translate|rotate|scale|concat|set[A-Z])/.test(k) ||
       ['beginFrame','endFrame'].includes(k)));
    for(const name of target) {
      const operation=bridge[name];
      bridge[name]=function (...args) {
        if (run) {
          if(name==='beginFrame')current={a:2166136261,b:82520,calls:0,topText:[],topPaint:[],keys:[]};
          if(current) {
            if(run.fingerprint) {
              add(current,name);
              add(current,JSON.stringify(args));
            }
            current.calls++;
            if(name==='drawText'&&args[3]>=44&&args[3]<=95) {
              current.topText.push({text:String(args[0]),x:args[2],y:args[3]});
            }
            if(name==='fillRoundRect'&&args[1]>=0&&args[1]<52&&args[0]>=innerWidth-100&&args[2]<40) {
              current.topPaint.push(args);
            }
            if(name==='drawText'&&String(args[0]).includes('r58key'))current.keys.push(String(args[0]));
          }
        }
        const ret=operation.apply(this,args);
        if(run && current && name==='endFrame') {
          const {a,b,calls,topText,topPaint,keys}=current;
          run.frames.push({calls,topText,topPaint,keys,signature:run.fingerprint?[a>>>0,b>>>0]:null});
          current=undefined;
        }
        return ret;
      };
    }
    return bridge;
  }

  window.r58={
    observeBridge:instrument,
    start(label,attribution,fingerprint) {
      if(run)throw Error('R58 session already active');
      run={label,fingerprint,events:[],frames:[]};
      r15.start(label,attribution);
    },
    stop() {
      const result=run;
      const bridge=r15.stop();
      run=undefined;
      if(bridge.submits.length!==result.frames.length)throw Error('unpaired CanvasKit submission');
      return {...bridge,input:result.events,frames:result.frames,fingerprint:result.fingerprint};
    },
  };
})();
