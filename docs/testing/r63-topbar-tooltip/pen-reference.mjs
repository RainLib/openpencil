#!/usr/bin/env node
import assert from 'node:assert/strict';
import {mkdir,readFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,click,clickControl,evaluate,key,move,observe,openScreencast,shot,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,narrow,viewport,wide} from '../r32-presentation-camera/capture.mjs';

const [dir,size,theme,...flags]=process.argv.slice(2);
assert(dir&&['wide','narrow'].includes(size)&&['dark','light'].includes(theme),
  'Usage: pen-reference.mjs /new-output wide|narrow dark|light [--reverse] [--interaction] [--film]');
const view=size==='wide'?wide:narrow, out=resolve(dir), origin='https://app.pen.dev';
const play='Start presentation', visibleTip=t=>t.label===play&&t.opacity>.015&&t.visibility==='visible';
await mkdir(out);
const browser=await openChrome(chrome,out);
const ev=js=>evaluate(browser,js);
const media=reduced=>browser.call('Emulation.setEmulatedMedia',{features:[
  {name:'prefers-color-scheme',value:theme},
  {name:'prefers-reduced-motion',value:reduced?'reduce':'no-preference'},
]});
const point=xy=>move(browser,...xy);
const midpoint=([x,y,w,h])=>[Math.floor(x+w/2),Math.floor(y+h/2)];
let start, target, neighbor, gap;

async function sample(tag,action) {
  await ev('r63Pen.start()');
  await action();
  const trace=await ev('r63Pen.stop()');
  await json(out,tag+'.json',trace);
  return trace;
}
async function staged(tag,action) {
  await point(start);await sleep(450);
  return sample(tag,action);
}
async function approach() {
  for(let i=1;i<=4;i++) {
    const p=i/4;
    await point([start[0]+p*(target[0]-start[0]),start[1]+p*(76-start[1])]);
  }
  await point(target);
}
const pointerPress=async()=>{
  await button(browser,...target,true);await button(browser,...target,false);
};
async function switchTheme() {
  await clickControl(browser,'Settings');
  const text=theme==='dark'?'Dark':'Light';
  const choice=await waitFor(()=>ev(`[...document.querySelectorAll('button,[role=radio]')].filter(e=>
    e.textContent.trim()===${JSON.stringify(text)}).map(e=>{
      const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]
    }).find(r=>r[2]>8&&r[3]>8)`),'public appearance control');
  await click(browser,...midpoint(choice));await sleep(210);await key(browser,'Escape');await sleep(330);
  assert.equal(await ev("document.documentElement.classList.contains('dark')"),theme==='dark');
}
async function keyboard(prefix) {
  await click(browser,Math.round(view[0]*.72),169);await sleep(430);
  let focused=false, hops=[];
  await sample(prefix+'-tab',async()=>{
    for(let i=0;i<94;i++) {
      await key(browser,'Tab',i<25?8:0);
      const focus=await ev('r63Pen.focus()');
      hops.push(focus);
      if(focus?.label===play&&focus?.focusVisible) {
        focused=true;await sleep(720);break;
      }
      await sleep(12);
    }
  });
  if(focused) {
    await shot(browser,join(out,prefix+'-tab.png'));
    await sample(prefix+'-tab-away',async()=>{await key(browser,'Tab');await sleep(280);});
  }
  return {focused,hops};
}
async function run(reduced, extras) {
  const prefix=reduced?'reduce':'normal';
  await point(start);await media(reduced);await sleep(480);
  const info=await ev('r63Pen.info()');
  assert.equal(info.reduced,reduced);assert.deepEqual(info.viewport,view);
  assert.equal(info.dark,theme==='dark');
  target=midpoint(info.rects[play]);
  neighbor=midpoint(info.rects.Settings);
  gap=[Math.floor((info.rects.Settings[0]+info.rects.Settings[2]+info.rects[play][0])/2),target[1]];
  const hits=Object.fromEntries(await Promise.all(Object.entries({
    center:target, inside:[info.rects[play][0]+info.rects[play][2]-1,target[1]],
    outside:[info.rects[play][0]+info.rects[play][2]+1,target[1]],gap,
  }).map(async ([name,xy])=>[name,{xy,hit:await ev(`r63Pen.hit(${xy})`)}])));
  if(extras&&flags.includes('--film')) {
    const cast=await openScreencast(out,origin), tag=prefix+'-film';
    try {
      await point(start);await sleep(540);
      await sample(tag,()=>cast.watch(browser,join(out,tag),async()=>{
        await approach();await sleep(810);await point(start);
      },320));
    } finally {cast.close();}
  }
  await point(start);await shot(browser,join(out,prefix+'-before.png'));
  const receipts=[];
  for(let i=1;i<=2;i++) {
    const trace=await staged(prefix+'-hold-'+i,async()=>{await approach();await sleep(835);});
    assert(trace.events.some(e=>e.trusted&&e.type==='mousemove'&&e.x===target[0]&&e.y===target[1]));
    const settle=trace.samples.at(-1)?.tips.find(visibleTip);
    assert(settle,'settled Play tooltip');
    receipts.push(settle);
    if(i===1)await shot(browser,join(out,prefix+'-settled.png'));
    await sample(prefix+'-leave-'+i,async()=>{await point(start);await sleep(315);});
  }
  await staged(prefix+'-short',async()=>{await approach();await sleep(160);await point(start);await sleep(650);});
  await staged(prefix+'-neighbor-alone',async()=>{await point(neighbor);await sleep(785);});
  await shot(browser,join(out,prefix+'-neighbor.png'));
  await sample(prefix+'-neighbor-to-play',async()=>{
    await point(gap);await sleep(34);await point(target);await sleep(690);
  });
  await staged(prefix+'-play-to-neighbor',async()=>{
    await approach();await sleep(775);await point(gap);await sleep(34);await point(neighbor);await sleep(420);
  });
  let extra={};
  if(extras) {
    const edge=hits.inside.xy;
    await staged(prefix+'-edge',async()=>{await point(edge);await sleep(765);});
    await shot(browser,join(out,prefix+'-edge.png'));
    await staged(prefix+'-outside-edge',async()=>{await point(hits.outside.xy);await sleep(665);});
    extra.keyboard=await keyboard(prefix);
    await staged(prefix+'-press-early',async()=>{await approach();await sleep(55);await pointerPress();await sleep(530);});
    await shot(browser,join(out,prefix+'-stage.png'));
    extra.stageAfterEarly=(await snapshot(browser)).controls.filter(c=>c.rect[1]>view[1]-85).map(c=>c.label??c.text);
    await key(browser,'Escape');await sleep(550);
    await staged(prefix+'-press-after-tip',async()=>{await approach();await sleep(775);await pointerPress();await sleep(525);});
    await key(browser,'Escape');await sleep(550);
  }
  if(extras&&flags.includes('--interaction')) {
    for(const hold of [15,120,195,330,400,500,650]) {
      await staged(prefix+'-switch-'+hold,async()=>{
        await point(neighbor);await sleep(790);await point(gap);
        await sleep(hold);await point(target);await sleep(720);
      });
    }
    await staged(prefix+'-cold-switch',async()=>{
      await point(neighbor);await sleep(315);await point(target);await sleep(760);
    });
    await staged(prefix+'-interrupted',async()=>{
      await point(target);await sleep(600);await point(start);await sleep(315);
    });
  }
  console.log(JSON.stringify({theme,size,prefix,info,hits,settled:receipts,keyboard:extra.keyboard?.focused??null}));
  return {info,hits,target,neighbor,gap,start,receipts,...extra};
}
try {
  await browser.call('Page.enable');await viewport(browser,wide);await media(false);
  const nav=await browser.call('Page.navigate',{url:origin+'/'});
  assert(!nav.errorText);
  await waitFor(()=>ev(`location.origin==='${origin}'&&!!document.querySelector('canvas')&&
    /Sign In/.test(document.body.innerText)&&!!document.querySelector('[aria-label=Frame]')`),'public anonymous editor',25000);
  await observe(browser);
  const initial=await snapshot(browser);
  assert(/untitled\.pen/i.test(initial.text)&&!initial.controls.some(c=>c.role==='treeitem'));
  await browser.call('Network.enable');
  await browser.call('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert(!(await snapshot(browser)).online);
  await clickControl(browser,'Move');await sleep(100);await clickControl(browser,'Frame');await sleep(100);
  await move(browser,462,224);await button(browser,462,224,true);
  for(let i=1;i<=8;i++) {await move(browser,462+i*50,224+i*35,true);await sleep(19);}
  await button(browser,862,504,false);
  await waitFor(async()=>/^Frame 1$/m.test((await snapshot(browser)).text),'authored scratch Frame');
  await switchTheme();
  await viewport(browser,view);
  start=[Math.round(view[0]*.64),225];
  await ev(await readFile(new URL('./pen-probe.js',import.meta.url),'utf8'));
  const phases=flags.includes('--reverse')?[true,false]:[false,true];
  const lanes={};
  for(const [i,reduced] of phases.entries())lanes[reduced?'reduce':'normal']=await run(reduced,i===0);
  await json(out,'complete.json',{view,size,theme,lanes,browser:browser.meta,offline:!(await snapshot(browser)).online});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await snapshot(browser).catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {await Promise.race([browser.close(),sleep(3500)]);}
process.exit(0);
