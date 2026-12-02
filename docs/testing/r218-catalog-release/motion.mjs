import assert from 'node:assert/strict';
import {mkdir} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {lanes,mediaHost,moviePaths,posterPaths,runLane,stagedFixture} from './browser-kit.mjs';

const [outArg,bundleArg,daemonArg,wanted]=process.argv.slice(2);
assert(outArg&&bundleArg&&daemonArg&&(!wanted||wanted in lanes),'OUTPUT PACKAGE DAEMON [wide|compact]');
const out=resolve(outArg),bundle=resolve(bundleArg),fixture=join(out,'motion-fixture.op');
process.env.OPENPENCIL_REPLAY_DAEMON=resolve(daemonArg);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out,{recursive:true});
await stagedFixture(out,'motion-fixture.op',{version:'1.0.0',pages:[{id:'lab',name:'Motion lab',children:[
  {type:'rectangle',id:'witness',name:'Goodies motion witness',x:10,y:20,width:180,height:120,
    fill:[{type:'solid',color:'#DC7E94'}]},
]}]});

function observeMedia() {
  const create=document.createElement.bind(document), players=[];
  document.createElement=function(name,...rest) {
    const v=create(name,...rest);
    if(name==='video')players.push(v);
    return v;
  };
  window.r218Players=()=>players.map(v=>({src:v.getAttribute('src'),paused:v.paused,time:v.currentTime,
    frames:v.getVideoPlaybackQuality().totalVideoFrames,ready:v.readyState,muted:v.muted,
    loop:v.loop,cors:v.crossOrigin,attached:v.isConnected}));
}

for(const lane of Object.keys(lanes).filter(l=>!wanted||l===wanted))await runLane({
  bundle,out,lane,fixture,preload:'('+observeMedia+')()',
  allow:(u,m)=>m==='GET'&&!u.search&&u.origin===mediaHost&&[...posterPaths,...moviePaths].includes(u.pathname),
},async({b,media,gate,find,lookup,click,open,doc,shot,record})=>{
  const hero='Use shader example: ASCII Echo — Real usage scene';
  const data=()=>b.js('r218Players()');
  const url=mediaHost+moviePaths[0];
  const alive=await data();
  assert.equal(alive.length,0,'nothing decodes before opening Shaders');
  const before=await doc();
  await open();
  const [x,y,w,h]=(await find(hero,'button')).box;
  const [dx,dy,dw]=(await find('Goodies','dialog')).box;
  await b.move([dx+dw*.6,dy+20]);
  const first=await playing(), a=screenPng(await shot('motion-a'));
  assert(first.muted&&first.loop&&first.cors==='anonymous'&&!first.attached);
  await delay(460);
  const second=await until(async()=>{
    const p=(await data()).find(v=>v.src===url);
    return p&&p.frames>first.frames&&p;
  },'same mounted decoder advances',10000);
  const z=screenPng(await shot('motion-b'));
  let changed=0;
  for(let j=1;j<=7;j++)for(let i=1;i<=12;i++){
    const px=Math.floor(2*(x+w*i/13)),py=Math.floor(2*(y+h*j/15));
    if(a.pixel(px,py).some((value,k)=>Math.abs(value-z.pixel(px,py)[k])>8))changed++;
  }
  assert(changed>2,'real product gallery pixels animate before hover');
  record.animation={start:first.time,later:second.time,changed,total:84};
  await b.move([x+w*.55,y+h*.18]);
  const action=await find('Apply Shader Effect: ASCII Echo — Real usage scene','button');
  assert(!action.disabled);
  await shot('hover-foreground');
  const wheel=deltaY=>b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:360,y:340,deltaX:0,deltaY:2*deltaY});
  await wheel(1170);
  await until(async()=>!await lookup(hero,'button')&&(await data()).every(v=>v.src!==url),
    'scroll-out releases the first movie source',10000);
  await wheel(-1400);
  await find(hero,'button');
  await playing();
  const active=await data();
  assert(active.some(v=>v.src===null&&v.paused));
  await media(true);
  await until(async()=> (await data()).every(v=>v.src===null&&v.paused),'reduced motion unloads all players',10000);
  await b.move([dx+dw*.6,dy+20]);
  const still=screenPng(await shot('reduced'));
  assert(new Set([.3,.45,.6,.7].map(f=>[...still.pixel(Math.floor(2*(x+w*f)),Math.floor(2*(y+h*.25)))].join(','))).size>1,
    'the still has actual decoded poster content');
  await media(false);
  await playing();
  if(lane==='wide')await b.key('Escape');
  else await click('Close Goodies','button');
  await until(async()=>!await lookup('Goodies','dialog')&&(await data()).every(v=>v.src===null&&v.paused),
    'closing the actual editor dialog releases all sources',10000);
  assert.deepEqual(await doc(),before);
  assert(gate.responses.some(r=>r.path===moviePaths[0]&&r.status===206&&r.mime==='video/webm'));
  record.checks=['cold idle','visible AV1','hover action above film','scroll release','return resumes',
    'still in reduced motion','runtime preference resumes','dialog close releases','document unchanged'];

  async function playing() {
    return until(async()=>{
      const rows=await data(), p=rows.find(v=>v.src===url);
      return p&&p.ready>=2&&!p.paused&&p.time>.05&&p;
    },'official hero plays through the mounted gallery',16000);
  }
});
