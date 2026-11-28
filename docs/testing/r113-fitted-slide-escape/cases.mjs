// Trusted Slides input and independent compositor screenshots on the R69 deck.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {waitFor} from '../r11-render-performance/cdp.mjs';
import {button,key,move} from '../r27-presentation/capture.mjs';

const repeated=(kind,waits,count)=>waits.flatMap(ms=>
  Array.from({length:count},(_,i)=>({kind,ms,i})));
const sets={
  sweep:[
    ...repeated('rest',[0],2),
    ...repeated('same-alone',[0],2),
    ...repeated('same',[0,24,85,150,205,225,240,255,270,310,450],2),
    ...repeated('refit',[0,100,225,310],2),
    ...repeated('switch',[0,100],2),
  ],
  boundary:[
    ...repeated('same',[214,218,220,221,222,223,224,225,226,229],3),
    ...repeated('refit',[214,219,224,229,234],2),
  ],
  fine:Array.from({length:4},(_,i)=>
    [212,204,216,208,214,206,218,210].map(ms=>({kind:'same',ms,i}))).flat(),
  film:[
    ...repeated('same-alone',[0],1),
    ...repeated('same',[0,100,200],1),
    ...repeated('refit',[100],1),
    ...repeated('switch',[100],1),
  ],
  paired:[
    ...repeated('rest',[0],2),
    ...repeated('same-alone',[0],1),
    ...repeated('same',[0,85,205,270,450],2),
    ...repeated('refit',[0,100,310],1),
    ...repeated('switch',[0,100],1),
    ...repeated('same-wheel',[85],1),
  ],
};
const selectedNames=ids=>ids.map(id=>'R48 '+id);

function observeInput() {
  const selected=()=>[...document.querySelectorAll('[role=treeitem][aria-selected=true]')]
    .map(e=>e.getAttribute('aria-label'));
  const toasts=()=>[...document.querySelectorAll('body *')].flatMap(el=>{
    if(![...el.childNodes].some(n=>n.nodeType===3&&/^\s*Failed to load font\b/.test(n.textContent)))return [];
    const host=el.closest('[data-sonner-toast],[role=alert],[role=status]')??el.parentElement;
    const r=host.getBoundingClientRect(),style=getComputedStyle(host);
    return r.width>0&&r.height>0&&style.visibility!=='hidden'&&style.display!=='none'
      ?[{text:host.innerText,rect:[r.left,r.top,r.right,r.bottom]}]:[];
  });
  const events=[];
  const state=()=>({selected:selected(),focus:document.activeElement?.getAttribute('aria-label'),
    at:performance.now()});
  for(const type of ['mousedown','mouseup','click','keydown','wheel'])addEventListener(type,e=>{
    events.push({...state(),type,trusted:e.isTrusted,stamp:e.timeStamp,key:e.key,
      x:e.clientX,y:e.clientY,dx:e.deltaX,dy:e.deltaY,ctrl:e.ctrlKey,
      target:e.target.closest?.('[role=treeitem]')?.getAttribute('aria-label')??null});
  },{capture:true,passive:true});
  window.r113={events,state,toasts,origin:performance.timeOrigin};
}

async function film(browser,folder,action) {
  const frames=[],acks=[];
  await mkdir(folder);
  const off=browser.listen('Page.screencastFrame',frame=>{
    frames.push(frame);
    acks.push(browser.call('Page.screencastFrameAck',{sessionId:frame.sessionId}));
  });
  try {
    await browser.call('Page.startScreencast',{format:'png',maxWidth:760,maxHeight:625});
    await delay(80);
    await action();
    await delay(500);
  } finally {
    await browser.call('Page.stopScreencast');
    off();
    await Promise.all(acks);
  }
  assert(frames.length>0,'Chrome sent compositor frames');
  return Promise.all(frames.map(async ({data,metadata},i)=>{
    const file=String(i).padStart(2,'0')+'.png';
    await writeFile(join(folder,file),Buffer.from(data,'base64'));
    return {file,timestamp:metadata.timestamp};
  }));
}

export async function exercise({b,out,base,view,shape,record,select,locate,wheel}) {
  assert.equal(shape,'original','use the original R69 A/C/B deck');
  const profile=process.env.R113_PROFILE??(base?'paired':'sweep');
  assert(sets[profile], 'R113_PROFILE must be sweep, boundary, fine, film or paired');
  const browser={call:b.cdp??b.call,listen:b.listen};
  const ev=async expression=>{
    const r=await browser.call('Runtime.evaluate',{expression,returnByValue:true});
    assert(!r.exceptionDetails,JSON.stringify(r.exceptionDetails));
    return r.result.value;
  };
  await ev(`(${observeInput})()`);
  const save=data=>writeFile(join(out,'r113.json'),JSON.stringify(data)+'\n');
  const source=base?null:await ev(`performance.getEntriesByType('resource')
    .map(e=>new URL(e.name).pathname).find(p=>/\\/page-[a-z0-9]+\\.js$/i.test(p))?.split('/').at(-1)??null`);
  const meta={view,profile,origin:await ev('r113.origin'),source,offline:await ev('!navigator.onLine'),
    browser:b.meta?.version??await browser.call('Browser.getVersion'),
    reduced:await ev("matchMedia('(prefers-reduced-motion: reduce)').matches"),
    trials:[]};
  if(!base)assert(meta.offline,'Pen geometry and inputs must be offline');
  await browser.call('Page.enable');
  if(profile==='fine') {
    await select('C');
    await delay(400);
    await waitFor(async()=>!(await ev('r113.toasts()')).length,'named font toast cleared before fine sweep',15000);
  }
  for(const {kind,ms,i} of sets[profile]) {
    const tag=`${kind}-${ms}-${i}`;
    await ev('r113.events.length=0');
    await select('C');
    const seed=(await ev('r113.events')).findLast(e=>e.type==='mouseup');
    assert(seed?.trusted,`${tag} trusted seed click`);
    await delay(440);
    if(kind==='refit') {
      await wheel(-34,27);
      await wheel(0,28,2);
      await delay(190);
    }
    const card=kind==='switch'?'B':'C';
    const [x,y]=await locate(card);
    await move(browser,x,y);
    await ev('r113.events.length=0');
    const before=await record(tag+'-before',['C'],{wait:50,shot:true});
    const beforeToasts=await ev('r113.toasts()');
    const action=async()=>{
      if(kind!=='rest') {
        await button(browser,x,y,true);
        await button(browser,x,y,false);
      }
      if(kind==='same-wheel')await wheel(32,-18);
      if(kind!=='same-alone') {
        if(ms)await delay(ms);
        await key(browser,'Escape');
      }
    };
    const frames=profile==='film'?await film(browser,join(out,tag),action):null;
    if(!frames)await action();
    const events=await ev('r113.events');
    assert(events.every(e=>e.trusted),`${tag} all input trusted`);
    assert.deepEqual(events.map(e=>e.type),kind==='rest'?['keydown']:kind==='same-alone'
      ?['mousedown','mouseup','click']:kind==='same-wheel'
      ?['mousedown','mouseup','click','wheel','keydown']:['mousedown','mouseup','click','keydown'],tag);
    const release=events.find(e=>e.type==='mouseup');
    const esc=events.find(e=>e.type==='keydown'&&e.key==='Escape');
    if(release) {
      assert.deepEqual([release.x,release.y],[events[0].x,events[0].y],tag+' no drag');
      assert.deepEqual(release.selected,selectedNames(['C']),tag+' before releasing');
      if(!base)assert.equal(release.target,selectedNames([card])[0],tag+' hit actual Pen treeitem');
    }
    const after=await record(tag+'-after',kind==='same-alone'?['C']:[],{wait:500,shot:true});
    const afterToasts=await ev('r113.toasts()');
    const pick=({selected,focus,mask,plates,zoom,actorSelection})=>
      ({selected,focus,mask,plates,zoom,actorSelection});
    meta.trials.push({tag,kind,requestedMs:ms,seed,events,
      elapsed:esc?esc.stamp-(release??seed).stamp:null,
      before:{...pick(before),toasts:beforeToasts},after:{...pick(after),toasts:afterToasts},frames});
    await save(meta);
  }
  return meta;
}
