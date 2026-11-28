import {setTimeout as sleep} from 'node:timers/promises';

function observe(readZoom) {
  // Passive observer. No app clock, paint, selection or input is set here.
  let watching=true;
  const frames=[];
  window.r72Stop=()=>{watching=false;return frames;};
  function sample(t) {
    if(!watching)return;
    frames.push({t,at:performance.now(),zoom:readZoom(),focus:document.activeElement.getAttribute('aria-label'),
      selected:[...document.querySelectorAll('[role=treeitem][aria-selected=true]')].map(e=>e.getAttribute('aria-label'))});
    requestAnimationFrame(sample);
  }
  requestAnimationFrame(sample);
}

export async function phases({shape,size,evaluate,select,press,record,pan,zoomWheel,readZoom,
  prefix='phase',controls}) {
  const trials=[];
  const mode=shape==='original'&&size!=='holdout'?[0,0,0,'two-ticks',35,120,120]:[0,0,'two-ticks',120];
  const attempts=controls??[
    ...mode.map(wait=>({id:'C',wait,perturb:true})),
    {id:'C',wait:0,perturb:false},
    ...['A','B'].flatMap(id=>[0,120].map(wait=>({id,wait,perturb:true}))),
  ];
  for(const [i,{id,wait,perturb}] of attempts.entries()) {
    const tag=prefix+'-'+i;
    // Seed C even for the A/B controls, to distinguish focused/clicked B
    // from a restored C camera or fitting the entire page.
    await select('C');
    await record(tag+'-settled',['C'],{wait:380});
    if(perturb) {await pan();await zoomWheel();}
    await record(tag+'-before',['C'],{shot:wait===0&&i===0,wait:200});
    await evaluate(`(${observe})(${readZoom})`);
    await select(id);
    if(wait==='two-ticks') {
      await evaluate('new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))');
    } else if(wait)await sleep(wait);
    await press('Escape');
    const final=await record(tag+'-after',[],{shot:wait===0||wait===120||wait>=450,wait:490});
    const frames=await evaluate('r72Stop()');
    trials.push({id,wait,perturb,i,tag,frames,zoom:final.zoom});
  }
  return trials;
}
