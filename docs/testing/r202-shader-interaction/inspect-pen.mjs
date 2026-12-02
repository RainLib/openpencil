import assert from 'node:assert/strict';

// Use only DOM geometry and trusted events on the synthetic document.
function overlap(bounds) {
  const [x,y,w,h]=bounds;
  const all=[...document.querySelectorAll('[role=dialog]')];
  const rect=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));
  };
  const card=all.find(e=>rect(e).every((v,i)=>Math.abs(v-bounds[i])<.001));
  const describe=e=>({
    tag:e.tagName,role:e.getAttribute('role'),
    label:e.getAttribute('aria-label'),
    editable:e.getAttribute('contenteditable'),
    cursor:getComputedStyle(e).cursor,
    box:rect(e),inside:card?.contains(e)??false,
  });
  const hitChecks=[10,25,44,61].map(inset=>{
    const p=[x+w/2,y+h-inset];
    const stack=document.elementsFromPoint(...p).slice(0,15).map(describe);
    return {p,stack};
  });
  const topHit={p:[x+w/2,y+20],stack:document.elementsFromPoint(x+w/2,y+20).slice(0,12).map(describe)};
  const composer=[...document.querySelectorAll('textarea,[contenteditable=true]')].filter(e=>{
    const [,,w,h]=rect(e);
    return w>10&&h>10&&!card?.contains(e);
  }).map(e=>{
    const parents=[];
    for(let p=e,i=0;p&&i<5;p=p.parentElement,i++) parents.push(describe(p));
    return parents;
  });
  const body=card?[...card.querySelectorAll('div')].find(e=>e.scrollHeight>e.clientHeight+4&&/auto|scroll/.test(getComputedStyle(e).overflowY)):null;
  return {found:Boolean(card),box:bounds,hitChecks,topHit,composer,body:body?{box:rect(body),scrollHeight:body.scrollHeight}:null};
}

export async function inspectAnchor(b,bounds) {
  const geometry=await b.js('('+overlap+')('+JSON.stringify(bounds)+')');
  assert(geometry.found,'the rendered card has a matching DOM element');
  assert(geometry.hitChecks.every(({stack})=>stack[0]?.inside),'card owns the bottom overlap');
  assert(geometry.topHit.stack[0]?.inside,'card owns the upper overlap');
  return geometry;
}

function sliderProbe() {
  const list=[...document.querySelectorAll('[role=dialog]')];
  const card=list.find(e=>e.innerText.includes('Use paper colour')&&e.innerText.includes('Rows'));
  if(!card)return null;
  const rect=e=>{
    const r=e.getBoundingClientRect();
    return [r.x,r.y,r.width,r.height].map(v=>+v.toFixed(3));
  };
  const map=e=>e&&({tag:e.tagName,role:e.getAttribute('role'),cursor:getComputedStyle(e).cursor,
    label:e.getAttribute('aria-label'),text:e.innerText?.slice(0,100),box:rect(e),
    input:e instanceof HTMLInputElement?{value:e.value,readOnly:e.readOnly}:null});
  const exactRowInput=label=>[...card.querySelectorAll('input')].find(e=>e.getAttribute('aria-label')===label
    ||e.parentElement?.parentElement?.innerText.trim()===label);
  const rows=Object.fromEntries(['Rows','Key','Gain','Shimmer','Source colour'].map(label=>{
    const input=exactRowInput(label);
    if(!input)return [label,null];
    const owners=[];
    for(let e=input,i=0;e&&i<5;e=e.parentElement,i++) owners.push(map(e));
    const [x,y,w,h]=rect(input);
    const hit=map(document.elementFromPoint(x+w/2,y+h/2));
    const track=owners.find(e=>e.box[2]>=155&&e.box[2]<=260&&e.box[3]>=20&&e.box[3]<=35);
    return [label,{input:map(input),owners,hit,track}];
  }));
  return {rows,lock:map(document.pointerLockElement),focus:map(document.activeElement)};
}

export async function inspectScrub({b,settle,record,waitForCard,undo,mod}) {
  const current=()=>b.js('('+sliderProbe+')()');
  const initial=await current();
  assert(initial?.rows.Rows?.track,'real numeric track was measured');
  const probe=async(label,locator,dx,dy,modifiers=0)=>{
    const before=await current();
    if(!before?.rows[label])return {label,unavailable:true};
    const {box}=locator(before.rows[label]);
    const [x,y,w,h]=box;
    const from=[x+w/2,y+h/2],to=[from[0]+dx,from[1]+dy];
    let during;
    await b.drag(from,to,{modifiers,steps:4,mid:async()=>{during=await current();}});
    await settle();
    const after=await current();
    const changed=after?.rows[label]?.input.input.value!=null
      && after.rows[label].input.input.value!==before.rows[label].input.input.value;
    const witness={label,from,to,modifiers,
      before:before.rows[label].input.input.value,
      during:during?.rows[label]?.input.input.value,
      after:after?.rows[label]?.input.input.value,
      lock:during?.lock,
      focus:after?.focus&&{tag:after.focus.tag, label:after.focus.label, input:after.focus.input}};
    if(changed){
      await record('scrub-'+label.toLowerCase()+'-'+dx+'-'+modifiers);
    }
    return witness;
  };
  const cases=[];
  for(const label of ['Rows','Gain','Source colour']) {
    if(!(await current())?.rows[label]?.track)continue;
    const probes=label==='Source colour'?[[-24,0,0]]:[[24,0,0],[-24,0,0],[24,0,8],[0,20,0]];
    for(const [dx,dy,flags] of probes) {
      cases.push(await probe(label,r=>r.track,dx,dy,flags));
    }
  }
  if((await current())?.rows.Rows) cases.push(await probe('Rows',r=>r.input,-24,0));
  await undo();await settle();
  const afterUndo=await current();
  const undoCard=await waitForCard().catch(()=>null);
  await record('scrub-undo');
  let held;
  if(afterUndo?.rows.Rows?.track) {
    const [x,y,w,h]=afterUndo.rows.Rows.track.box;
    const point=f=>[x+w*f,y+h/2];
    const number=async()=>(await current())?.rows.Rows?.input.input.value??null;
    await b.move(point(0.25));
    await b.down(point(0.25));
    await settle(140);
    const down=await number();
    await b.move(point(0.65),{buttons:1});
    await settle(140);
    const moved=await number();
    await b.move(point(0.75),{button:'left',buttons:1});
    await settle(140);
    const farther=await number();
    await b.up(point(0.75));
    await settle(140);
    const released=await number();
    await b.click(point(0.75));
    await settle(140);
    const clicked=await number();
    const input=(await current())?.rows.Rows?.input;
    let doubleClick;
    if(input) {
      const [x,y,w,h]=input.box;
      await b.click([x+w/2,y+h/2],{clicks:2});
      await settle(140);
      const focus=(await current())?.focus;
      doubleClick=focus&&{tag:focus.tag,label:focus.label,value:focus.input?.value??null};
    }
    held={start:point(0.25),movedPoint:point(0.65),end:point(0.75),down,moved,farther,released,clicked,doubleClick};
    await record('held-track');
  }
  return {initial,cases,afterUndo:{loaded:Boolean(afterUndo),box:undoCard?.box??null,
    values:afterUndo?Object.fromEntries(Object.entries(afterUndo.rows).map(([name,row])=>[name,row?.input.input.value??null])):null},
    held,platformShortcut:mod};
}
