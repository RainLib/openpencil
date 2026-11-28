#!/usr/bin/env node
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,realpath,stat} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {openChrome,waitFor} from '../r11-render-performance/cdp.mjs';
import {button,click,clickControl,evaluate,key,move,observe,openScreencast,shot,snapshot} from '../r27-presentation/capture.mjs';
import {chrome,json,narrow,viewport,wide} from '../r32-presentation-camera/capture.mjs';

const [url,scratch,dir,size,theme,...flags]=process.argv.slice(2);
assert(dir&&['wide','narrow'].includes(size)&&['dark','light'].includes(theme),
  'Usage: product-replay.mjs http://127.0.0.1:PORT /scratch/deck.op /out wide|narrow dark|light [--fixed] [--mode=normal|reduce] [--locale=zh-CN] [--quick] [--film]');
const base=new URL(url);assert(base.protocol==='http:'&&base.hostname==='127.0.0.1'&&base.pathname==='/');
const view=size==='wide'?wide:narrow,[w,h]=view,out=resolve(dir);
const fixed=flags.includes('--fixed'),quick=flags.includes('--quick');
const locale=flags.find(f=>f.startsWith('--locale='))?.slice(9)??'en-US';
const mode=flags.find(f=>f.startsWith('--mode='))?.slice(7)??'normal';
assert(['normal','reduce'].includes(mode));
const english=locale==='en-US', play=fixed?(english?'Start presentation':'开始放映'):'Preview';
const neighbor=theme==='dark'?'Light mode':'Dark mode';
const repo=await realpath(fileURLToPath(new URL('../../../',import.meta.url))), file=await realpath(scratch);
assert(!file.startsWith(repo+'/'));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const original=sha(await readFile(file)),mtime=(await stat(file)).mtimeMs;
assert.equal(original,sha(await readFile(new URL('../r48-deck-fallback/east.op',import.meta.url))));
const get=async path=>{
  const resp=await fetch(new URL(path,base));assert(resp.ok,path);return resp.json();
};
const doc=()=>get('/api/mcp/document');
const content=({version,...document})=>document;
assert((await get('/api/mcp/server')).fileBound);
const initialDocument=await doc();
assert.equal(initialDocument.scenario,'slides');
await mkdir(out);
const browser=await openChrome(chrome,out);
const ev=js=>evaluate(browser,js), state=()=>snapshot(browser);
const press=(name,modifiers=0)=>key(browser,name,modifiers);
const point=xy=>move(browser,...xy);
const media=reduced=>browser.call('Emulation.setEmulatedMedia',{features:[
  {name:'prefers-color-scheme',value:theme},
  {name:'prefers-reduced-motion',value:reduced?'reduce':'no-preference'},
]});
const playPoint=[w-34,26], neighborPoint=[w-66,26], gapPoint=[w-50,26];
const canvas=[Math.round(.64*w),225], primary=process.platform==='darwin'?4:2;
let tool;
const stageButtons=()=>state().then(s=>s.controls.filter(c=>c.rect[1]>h-90).map(c=>c.label));
const firstLabel=(trace,label)=>trace.decoration.findIndex(f=>f.text.some(t=>t[0]===label&&t[10]>.015));
const realMove=(r,[x,y])=>r.input.find(e=>e.trusted&&e.type==='mousemove'&&e.x===x&&e.y===y);
const deckEdge=(trace,type)=>{
  const event=trace.input.find(e=>e.trusted&&e.type===type);
  assert(event);
  const draws=trace.submits.filter(s=>s.begin>=event.entry);
  const stamps=draws.map(s=>s.raf?.time);
  assert(stamps.length&&stamps.every(t=>t!==undefined));
  assert.equal(new Set(stamps).size,stamps.length);
  return stamps.length;
};
async function sample(tag,action,picture=false) {
  await ev(`r63.start(${JSON.stringify(tag)})`);
  await action();
  const r=await ev('r63.stop()');
  await json(out,tag+'.json',r);
  if(picture)await shot(browser,join(out,tag+'.png'));
  return r;
}
async function idle(tag) {
  const r=await sample(tag,()=>sleep(245));
  assert.equal(r.submits.length,0,tag);
}
async function staged(tag,action,picture=false,from=canvas) {
  await point(from);await sleep(420);
  return sample(tag,action,picture);
}
async function approach(from=canvas) {
  for(let i=1;i<=4;i++) {
    const p=i/4;
    await point([from[0]+p*(playPoint[0]-from[0]),from[1]+p*(76-from[1])]);
  }
  await point(playPoint);
}
async function clickPlay() {
  await button(browser,...playPoint,true);await button(browser,...playPoint,false);
}
function budget(trace,landing,stop=trace.ended) {
  const draws=trace.submits.filter(s=>s.begin>=landing.entry&&s.begin<stop);
  const stamps=draws.flatMap(s=>s.raf?[s.raf.time]:[]);
  const duplicate=stamps.length-new Set(stamps).size;
  assert.equal(duplicate,0,trace.label);
  return {submits:draws.length,outsideRaf:draws.length-stamps.length,duplicate};
}
async function editing(prefix) {
  const before=await doc();
  const children=d=>d.document.pages[0].children;
  await sample(prefix+'-nudge',async()=>{await press('ArrowRight');await sleep(225);});
  const next=await waitFor(async()=>{const d=await doc();return d.version>before.version&&d;},'editor edit after Play');
  const edits=children(next).filter((b,i)=>b.x!==children(before)[i].x);
  assert.equal(edits.length,1);
  assert.equal(edits[0].x,children(before).find(b=>b.id===edits[0].id).x+1);
  await sample(prefix+'-undo',async()=>{await press('z',primary);await sleep(230);});
  await waitFor(async()=>JSON.stringify(children(await doc()))===JSON.stringify(children(before)),'one Undo');
  if(!english)return edits[0].id;
  await clickControl(browser,'Command palette');await sleep(285);
  assert.equal((await state()).focus?.label,'Search actions…');
  const typed=await sample(prefix+'-typing',async()=>{
    for(const k of 'r58key') {
      const code=/\d/.test(k)?`Digit${k}`:`Key${k.toUpperCase()}`, windowsVirtualKeyCode=k.toUpperCase().charCodeAt(0);
      await browser.call('Input.dispatchKeyEvent',{type:'keyDown',key:k,code,text:k,windowsVirtualKeyCode});
      await browser.call('Input.dispatchKeyEvent',{type:'keyUp',key:k,code,windowsVirtualKeyCode});
    }
    await sleep(230);
  });
  assert(typed.frames.some(f=>f.keys.includes('r58key')));
  await press('Escape');await sleep(350);
  await point(canvas);await sleep(350);
  await idle(prefix+'-post-typing-idle');
  return edits[0].id;
}
async function run(reduced) {
  const prefix=reduced?'reduce':'normal';
  await point(canvas);await media(reduced);await point(tool);await point(canvas);await sleep(510);
  assert.equal((await state()).reduced,reduced);
  await idle(prefix+'-startup-idle');
  if(flags.includes('--film')) {
    const cast=await openScreencast(out,base.origin), tag=prefix+'-film';
    try {
      await staged(tag,()=>cast.watch(browser,join(out,tag),async()=>{
        await approach();await sleep(810);await point(canvas);
      },330));
    } finally {cast.close();}
  }
  await shot(browser,join(out,prefix+'-before.png'));
  const holds=[];
  for(let i=1;i<=(quick?1:2);i++) {
    const r=await staged(prefix+'-hold-'+i,async()=>{await approach();await sleep(845);},i===1);
    const landing=realMove(r,playPoint);assert(landing);
    const first=firstLabel(r,play);assert(first>=0,r.label+' expected '+play);
    const firstMs=r.submits[first].begin-landing.entry;
    assert(firstMs>=(fixed?515:436)&&firstMs<750,r.label);
    const settled=r.decoration.findLast(f=>f.text.some(t=>t[0]===play&&t[10]>.998));
    assert(settled?.boxes.length,r.label);
    const ink=r.decoration.flatMap(f=>f.text.filter(t=>t[0]===play).map(t=>t[10]));
    if(fixed) {
      const b=settled.boxes.at(-1);
      assert(Math.abs(b[0]+b[2]-(w-8))<0.02&&b[1]===46&&b[3]===28&&b[4]===8,'settled bubble geometry');
      assert.deepEqual(b.slice(5,8).map(x=>Math.round(x*255)),theme==='dark'?[250,250,250]:[24,24,27]);
      assert(settled.text.some(t=>t[0]===(primary===4?'⌘↩︎':'Ctrl+Enter')),'bound shortcut painted');
      assert(reduced?ink.every(a=>a===1):new Set(ink.filter(a=>a>.015&&a<.99)).size>=3,'motion profile');
    }
    holds.push({firstMs,...budget(r,landing),settled});
    const gone=await sample(prefix+'-leave-'+i,async()=>{await point(canvas);await sleep(335);},i===1);
    assert(!gone.decoration.at(-1)?.text.some(t=>t[0]===play),'tip cleared after pointer returned to canvas');
    if(fixed)assert.equal(firstLabel(gone,play)!==-1,!reduced,'exit does not animate in Reduce Motion');
    await idle(prefix+'-leave-idle-'+i);
  }
  const short=await staged(prefix+'-short',async()=>{await approach(tool);await sleep(125);await point(canvas);await sleep(645);},false,tool);
  assert.equal(firstLabel(short,play),-1);
  let arcs={}, versions={afterHover:(await doc()).version};
  if(!quick) {
    const alt=await staged(prefix+'-neighbor',async()=>{await point(neighborPoint);await sleep(800);},true);
    assert(firstLabel(alt,neighbor)>=0);
    const swapped=await sample(prefix+'-neighbor-to-play',async()=>{
      await point(gapPoint);await sleep(34);await point(playPoint);await sleep(685);
    });
    const land=realMove(swapped,playPoint);
    arcs={switchMs:swapped.submits[firstLabel(swapped,play)].begin-land.entry};
    if(fixed)assert(arcs.switchMs<85,'adjacent tip is already warm');
    const edge=[w-21,26];
    const e=await staged(prefix+'-edge',async()=>{await point(edge);await sleep(780);},true);
    assert(firstLabel(e,play)>=0);
    const outside=await staged(prefix+'-outside',async()=>{await point([w-19,26]);await sleep(725);});
    assert.equal(firstLabel(outside,play),-1);
  }
  for(const [tag,ms] of [['after-tip',780],['early',55]]) {
    const r=await staged(prefix+'-press-'+tag,async()=>{
      await approach();await sleep(ms);await clickPlay();await sleep(590);
    },!quick);
    const down=r.input.find(e=>e.trusted&&e.type==='mousedown');
    assert(down&&realMove(r,playPoint));
    const i=firstLabel(r,play);
    if(tag==='early')assert.equal(i,-1);
    else assert(i>=0&&r.submits[i].begin<down.entry);
    const entry=deckEdge(r,'mousedown');if(reduced)assert.equal(entry,1);
    assert((await stageButtons()).length>=3);
    await idle(prefix+'-stage-idle-'+tag);
    await press('Tab');
    if(english)assert.equal((await state()).focus?.label,'Exit presentation');
    const exited=await sample(prefix+'-escape-'+tag,async()=>{await press('Escape');await sleep(610);});
    if(reduced)assert.equal(deckEdge(exited,'keydown'),1);else deckEdge(exited,'keydown');
    if(english)assert.equal((await state()).focus?.label,'Canvas');
    await idle(prefix+'-editor-idle-'+tag);
    arcs[tag]={entry,prePress:budget(r,realMove(r,playPoint),down.entry)};
    versions[tag]=(await doc()).version;
  }
  if(!quick) {
    await point(canvas);await sleep(340);
    const focused=[];
    const tabbed=await sample(prefix+'-tab',async()=>{
      for(let n=0;n<40;n++) {
        await press('Tab');
        const f=(await state()).focus;focused.push(f?.label??null);
        if(f?.label===play){await sleep(630);break;}
      }
    });
    arcs.tab={focused,tip:firstLabel(tabbed,play)>=0};
    if(focused.at(-1)===play) {
      const semantic=await ev(`document.activeElement.getAttribute('aria-keyshortcuts')`);
      assert.equal(semantic,primary===4?'Meta+Enter':'Control+Enter');
      assert(tabbed.decoration.some(f=>f.focus.length),'a visible focus stroke was painted');
      await shot(browser,join(out,prefix+'-tab.png'));
      const away=await sample(prefix+'-tab-away',async()=>{await press('Tab');await sleep(180);});
      assert.notEqual((await state()).focus?.label,play);
      assert(!away.decoration.at(-1)?.focus.some(a=>Math.abs(a[0]+a[2]/2-playPoint[0])<1),
        'the Play focus stroke cleared');
      await press('Tab',8);await sleep(130);
      assert.equal((await state()).focus?.label,play,'Shift+Tab can return to Play');
      await sample(prefix+'-tab-enter',async()=>{await press('Enter');await sleep(575);},true);
      assert((await stageButtons()).length>=3,'keyboard activation entered the stage');
      await press('Escape');await sleep(580);
      versions.afterTabActivation=(await doc()).version;
    }
    if(fixed)assert.equal(focused.at(-1),play,'a real Tab reached the localized Play control');
    await click(browser,...canvas);await sleep(270);
    await sample(prefix+'-shortcut',async()=>{await press('Enter',primary);await sleep(565);},true);
    assert((await stageButtons()).length>=3,'the shown primary-Enter chord entered Deck');
    await press('Escape');await sleep(580);
    versions.afterShortcut=(await doc()).version;
  }
  return {holds,arcs,versions};
}
try {
  await browser.call('Page.enable');await viewport(browser,view);await media(mode==='reduce');
  const nav=await browser.call('Page.navigate',{url:base.origin+'/pkg/r63.html?theme='+theme+'&locale='+locale});
  assert(!nav.errorText);
  await waitFor(()=>ev('window.r11?.ready || window.r11?.error'),'CanvasKit mount',30000);
  assert(!await ev('r11.error'),await ev('r11.error'));
  await observe(browser);
  await waitFor(async()=>(await state()).controls.some(c=>c.label==='R48 A'),'editable east deck');
  const context=await ev('r11.environment()');
  assert(context.canvasKitGpu&&context.glVersion);assert.deepEqual(context.viewport,view);
  tool=[Math.round(.32*w),400];
  if(english) {
    const r=(await state()).controls.find(c=>c.label==='Rectangle')?.rect;
    assert(r);
    tool=[Math.round(r[0]+r[2]/2),Math.round(r[1]+r[3]/2)];
  }
  await json(out,'environment.json',{view,theme,locale,fixed,context,browser:browser.meta,
    build:await get('/pkg/r48-build.json'),probe:await get('/pkg/r32-probe-manifest.json'),
    playPoint,neighborPoint,gapPoint,canvas,tool,initial:await state()});
  const lanes={[mode]:await run(mode==='reduce')};
  const finalPassive=await doc();
  assert.deepEqual(content(finalPassive),content(initialDocument));
  const edited=await editing('editor');
  assert.equal(sha(await readFile(file)),original);assert.equal((await stat(file)).mtimeMs,mtime);
  await json(out,'complete.json',{view,theme,locale,fixed,lanes,original,mtime,edited,
    passiveVersion:[initialDocument.version,finalPassive.version]});
} catch(error) {
  await json(out,'failed.json',{error:String(error),state:await state().catch(()=>null)});
  await shot(browser,join(out,'failed.png')).catch(()=>{});
  throw error;
} finally {await Promise.race([browser.close(),sleep(3500)]);}
process.exit(0);
