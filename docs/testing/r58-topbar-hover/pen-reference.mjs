#!/usr/bin/env node
// Public visual comparison only. No private clock, worker or render metrics.
import assert from 'node:assert/strict';
import {mkdir} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,clickControl,evaluate,move,observe,openScreencast,shot,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,media,narrow,viewport,wide} from '../r32-presentation-camera/capture.mjs';

const [dir,size,...flags]=process.argv.slice(2);
assert(dir&&['wide','narrow'].includes(size),'Usage: pen-reference.mjs /new-output wide|narrow [--reduce]');
const out=resolve(dir), view=size==='wide'?wide:narrow, reduced=flags.includes('--reduce');
const origin='https://app.pen.dev';
await mkdir(out);
const browser=await openChrome(chrome,out);
let cast;
try {
  await browser.call('Page.enable');await viewport(browser,wide);await media(browser,reduced);
  const nav=await browser.call('Page.navigate',{url:origin+'/'});
  assert(!nav.errorText);
  await waitFor(()=>evaluate(browser,`location.origin==='${origin}'&&document.querySelector('canvas')&&
    /Sign In/.test(document.body.innerText)&&document.querySelector('[aria-label="Frame"]')!==null`),'anonymous blank editor',24000);
  await observe(browser);
  const initial=await snapshot(browser);
  assert(/untitled\.pen/i.test(initial.text)&&!initial.controls.some(c=>c.role==='treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert(!(await snapshot(browser)).online);
  await clickControl(browser,'Move');await sleep(120);await clickControl(browser,'Frame');await sleep(120);
  await move(browser,464,225);await button(browser,464,225,true);
  for(let i=1;i<=8;i++) {await move(browser,464+i*50,225+i*35,true);await sleep(21);}
  await button(browser,864,505,false);
  await waitFor(async()=>/^Frame 1$/m.test((await snapshot(browser)).text),'authored test frame');
  await viewport(browser,view);await sleep(490);
  const play=(await snapshot(browser)).controls.find(c=>c.label==='Start presentation');
  assert(play,'public Play hit target');
  const end=[Math.round(play.rect[0]+play.rect[2]/2),Math.round(play.rect[1]+play.rect[3]/2)];
  const start=[Math.round(view[0]*.65),238];
  await evaluate(browser,`(() => {
    const el=document.querySelector('[aria-label="Start presentation"]');
    let events=[], samples=[], active=false;
    function tick(t) {
      if(!active)return;
      const c=getComputedStyle(el);
      const targets=new Set(document.querySelectorAll('[role=tooltip]'));
      const walker=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
      for(let n=walker.nextNode();n;n=walker.nextNode()) {
        if(n.textContent.trim()==='Start presentation')targets.add(n.parentElement);
      }
      const tips=[...targets].map(t=>{
        const s=getComputedStyle(t),q=t.getBoundingClientRect();
        let opacity=1;
        for(let e=t;e;e=e.parentElement)opacity*=Number(getComputedStyle(e).opacity);
        return {text:t.textContent,state:t.dataset.state,opacity,transform:s.transform,
          animation:s.animationName,visibility:s.visibility,rect:[q.x,q.y,q.width,q.height]};
      }).filter(t=>t.rect[2]>8&&t.rect[3]>8&&t.rect[1]>=0&&t.rect[1]<110);
      samples.push({t,at:performance.now(),background:c.backgroundColor,opacity:c.opacity,
        animation:c.animationName,transform:c.transform,tips});
      requestAnimationFrame(tick);
    }
    for(const k of ['mousemove','pointermove','pointerover']) window.addEventListener(k,e=>{
      if(active)events.push({type:k,x:e.clientX,y:e.clientY,trusted:e.isTrusted,t:e.timeStamp,entry:performance.now()});
    },true);
    window.penHover={start(){events=[];samples=[];active=true;requestAnimationFrame(tick)},
      stop(){active=false;return {events,samples}}};
  })()`);
  cast=await openScreencast(out,origin);
  await json(out,'environment.json',{browser:browser.meta,view,reduced,start,end,play});
  const cases=[['hold-1',850],['hold-2',850],['leave-early',70]];
  for(const [id,ms] of cases) {
    await move(browser,...start);await sleep(460);
    await shot(browser,join(out,`${id}-before.png`));
    await evaluate(browser,'penHover.start()');
    await cast.watch(browser,join(out,id),async()=>{
      for(let i=1;i<=4;i++) {
        const u=i/4;await move(browser,start[0]+(end[0]-start[0])*u,start[1]+(78-start[1])*u);
        await sleep(6);
      }
      await move(browser,...end);
      await sleep(ms);
      await shot(browser,join(out,`${id}-hover.png`));
      await move(browser,...start);
    },420);
    const trace=await evaluate(browser,'penHover.stop()');
    assert(trace.events.some(e=>e.trusted&&e.type==='pointermove'&&e.x===end[0]&&e.y===end[1]));
    await shot(browser,join(out,`${id}-leave.png`));
    await json(out,`${id}.json`,trace);
  }
  await json(out,'complete.json',{view,reduced,cases:cases.map(([id])=>id),offline:!(await snapshot(browser)).online});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await snapshot(browser).catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {cast?.close();await Promise.race([browser.close(),sleep(3500)]);}
process.exit(0);
