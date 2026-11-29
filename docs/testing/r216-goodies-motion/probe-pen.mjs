import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {publicPenBoot} from '../r118-model-picker/network.mjs';
import {origin,sha} from '../r210-pen-gallery-actions/network.mjs';
import {browserUi,large,small} from '../r210-pen-gallery-actions/ui.mjs';

const [outArg,lane='wide']=process.argv.slice(2);
assert(outArg&&['wide','compact'].includes(lane),'OUTPUT wide|compact');
const out=resolve(outArg);
await mkdir(out,{recursive:true});
const view=lane==='wide'?[1298,900,2]:[820,760,2];
const blob='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
const prefix='/goodies/shader-library/';
const catalog=JSON.parse(await readFile(new URL(
  '../../../crates/op-editor-core/assets/pen-shader-catalog-v1.json',import.meta.url)));
const reviewed=catalog.families[0].tiles.slice(0,2);
assert.equal(catalog.families[0].family,'ASCII Echo');
const paths=new Map(reviewed.flatMap(t=>[
  [prefix+'images/'+t.still,'Image'],[prefix+'videos/'+t.video,'Media'],
]));
assert([...paths.keys()].every(path=>/^\/goodies\/shader-library\/(?:images\/[a-f0-9]{20}\.webp|videos\/[a-f0-9]{20}\.webm)$/.test(path)));

async function trafficGate(b,allow) {
  const delivered=[], faults=[], inFlight=new Set();
  let cancelled=0;
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Fetch.requestPaused',({requestId,request,resourceType})=>{
    const u=new URL(request.url), admit=allow(u,request.method,resourceType);
    if(admit)delivered.push([request.method,u.origin,u.pathname,resourceType]);
    const done=b.cdp(admit?'Fetch.continueRequest':'Fetch.failRequest',
      admit?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>{
      // Resizing or unmounting a media tile can cancel its request while
      // the interception response is in flight. These requests never land.
      if(error.message.includes('Invalid InterceptionId'))cancelled++;
      else faults.push(error.message);
    }).finally(()=>inFlight.delete(done));
    inFlight.add(done);
  });
  b.listen('Network.responseReceived',({response})=>{
    const u=new URL(response.url);
    if(['http:','https:'].includes(u.protocol)&&
      !delivered.some(([m,o,p])=>m==='GET'&&o===u.origin&&p===u.pathname))faults.push('non-allowlisted HTTP response');
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return {delivered,async result(){await Promise.all(inFlight);assert.deepEqual(faults,[]);return {delivered,cancelled};}};
}

function observe(names) {
  const box=e=>Array.from(['x','y','width','height'],k=>+(e.getBoundingClientRect()[k]).toFixed(3));
  const label=e=>e.getAttribute('aria-label');
  const tiles=[...document.querySelectorAll('[role="dialog"] button[aria-label]')];
  const find=name=>tiles.find(e=>label(e)==='Use shader example: '+name);
  const hero=find(names[0]);
  if(!hero)return null;
  const family=hero.closest('section');
  const other=[...family.parentElement.querySelectorAll('section')].find(e=>e!==family);
  let scroller=hero;
  while(scroller&&getComputedStyle(scroller).overflowY!=='auto')scroller=scroller.parentElement;
  if(!scroller)return null;
  const sample=name=>{
    const root=find(name), img=root.querySelector('img'), clip=root.querySelector('video');
    const command=tiles.find(e=>label(e)==='Use Shader Example: '+name);
    return {box:box(root),poster:img?{ready:img.complete&&img.naturalWidth>0}:null,
      commands:{columns:getComputedStyle(command.parentElement).gridTemplateColumns.split(' ').length,
        height:box(command)[3],font:getComputedStyle(command).fontSize},
      clip:clip&&{ready:clip.readyState,time:+clip.currentTime.toFixed(4),width:clip.videoWidth,height:clip.videoHeight,
        duration:Number.isFinite(clip.duration)?+clip.duration.toFixed(4):null,opacity:getComputedStyle(clip).opacity,
        paused:clip.paused,muted:clip.muted,loop:clip.loop,auto:clip.autoplay,inline:clip.playsInline,
        preload:clip.preload,codec:clip.querySelector('source')?.type,hidden:clip.getAttribute('aria-hidden'),
        frameCount:clip.getVideoPlaybackQuality().totalVideoFrames}};
  };
  return {view:[innerWidth,innerHeight,devicePixelRatio],dark:matchMedia('(prefers-color-scheme:dark)').matches,
    reduced:matchMedia('(prefers-reduced-motion:reduce)').matches,scroll:scroller.scrollTop,
    scroller:box(scroller),contentWidth:box(family.parentElement)[2],
    sections:[box(family),box(other)],hero:sample(names[0]),detail:sample(names[1]),
    mounted:document.querySelectorAll('[role="dialog"] video').length};
}

const result={lane,expectedView:view,states:{},breakpoints:[],responses:[],screenshots:{}};
await withChrome(async b=>{
  const ui=browserUi(b);
  const media=reduce=>b.cdp('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'},{name:'prefers-reduced-motion',value:reduce?'reduce':'no-preference'},
  ]});
  await b.size(...view);
  await media(lane==='compact');
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  let phase='boot';
  const gate=await trafficGate(b,(u,m,t)=>
    m==='GET'&&(phase==='boot'&&(publicPenBoot(u,m,t)
      ||u.origin===origin&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(u.pathname))
     ||phase==='gallery'&&!u.search&&u.origin===blob
       &&(paths.get(u.pathname)===t||paths.get(u.pathname)==='Media'&&['Fetch','Other'].includes(t))));
  b.listen('Network.responseReceived',({type,response})=>{
    const u=new URL(response.url);
    if(u.origin===blob&&paths.has(u.pathname)){
      result.responses.push({path:u.pathname,type,status:response.status,mime:response.mimeType});
    }
  });
  const read=()=>b.js('('+observe+')('+JSON.stringify([large,small])+')');
  const wait=(ok,name,ms=13000)=>until(async()=>{const s=await read();return s&&ok(s)&&s;},name,ms);
  const take=async name=>{
    const base64=await b.shot(), bytes=Buffer.from(base64,'base64');
    const file=lane+'-'+name+'.png';
    await writeFile(join(out,file),bytes);
    result.screenshots[name]={file,sha256:sha(bytes)};
    return screenPng(base64);
  };
  const playing=s=>s.hero.clip?.ready>=2&&!s.hero.clip.paused&&s.hero.clip.time>.05;
  const noMotion=s=>!s.hero.clip&&!s.detail.clip&&s.mounted===0;
  const moveToChrome=async s=>{
    await b.move([s.view[0]*.5,s.scroller[1]-18]);
    await b.stable();
  };
  const wheel=async(s,d)=>b.cdp('Input.dispatchMouseEvent',{
    type:'mouseWheel',x:s.scroller[0]+s.scroller[2]*.52,y:s.scroller[1]+s.scroller[3]*.52,deltaY:d,deltaX:0,
  });
  try {
    result.chrome=(await b.cdp('Browser.getVersion')).product;
    await b.cdp('Page.navigate',{url:origin+'/'});
    await until(()=>b.js('location.origin==="https://app.pen.dev"&&!!document.body&&/Sign In/.test(document.body.innerText)&&/untitled\.pen/i.test(document.body.innerText)&&!!document.querySelector("canvas")'),
      'anonymous disposable Pen editor',25000);
    await ui.choose('Command palette');
    phase='gallery';
    await ui.openGoodies();
    const initial=await wait(s=>s.hero.poster?.ready,'actual ASCII Echo poster');
    assert.deepEqual(initial.view,view);
    assert(initial.dark);
    await moveToChrome(initial);
    if (lane==='compact') {
      result.states.initialReduce=await wait(s=>s.reduced&&noMotion(s),'initial reduce uses stills only');
      assert(!gate.delivered.some(([,host,path])=>host===blob&&paths.get(path)==='Media'));
      await take('reduced');
      await media(false);
    }
    result.states.idlePlaying=await wait(playing,'visible clip plays with pointer off the card');
    const first=result.states.idlePlaying;
    const pictureA=await take('motion-a');
    await delay(420);
    result.states.alsoPlaying=await wait(s=>playing(s)&&s.hero.clip.frameCount>first.hero.clip.frameCount,
      'visible decoder advances without hover');
    const pictureB=await take('motion-b');
    const [x,y,w,h]=first.hero.box, dpi=first.view[2];
    let changed=0;
    for(let i=1;i<=12;i++)for(let j=1;j<=7;j++){
      const point=[Math.floor((x+w*i/13)*dpi),Math.floor((y+h*j/15)*dpi)];
      if(pictureA.pixel(...point).some((v,k)=>Math.abs(v-pictureB.pixel(...point)[k])>8))changed++;
    }
    result.changedSamples=[changed,84];
    assert(changed>2,'the tile changes real Canvas/browser pixels');
    const attrs=first.hero.clip;
    assert(attrs.muted&&attrs.loop&&attrs.auto&&attrs.inline&&attrs.preload==='none'&&attrs.hidden==='true');
    await b.move([x+w*.55,y+h*.15]);
    result.states.hover=await wait(playing,'hover does not stop the same moving tile');
    await moveToChrome(first);
    await wheel(first,1170);
    result.states.offscreen=await wait(s=>s.scroll>700&&!s.hero.clip&&!s.detail.clip,
      'offscreen media elements are released');
    await wheel(result.states.offscreen,-1400);
    result.states.returned=await wait(s=>s.scroll===0&&playing(s),'back in view restarts decoder');
    await media(true);
    result.states.runtimeReduce=await wait(s=>s.reduced&&noMotion(s),'reduce changes while open');
    assert(result.states.runtimeReduce.hero.poster.ready);

    // Check actual container query transitions, not just the two anchors.
    // DPR 1 on the ultra-wide lane keeps the viewport affordable.
    if(lane==='wide')for(const width of [737,738,1047,1048,1193,1194,1259,1260,3544,3545]){
      await b.size(width,900,1);
      await media(true);
      await b.stable();
      const row=await wait(s=>s.view[0]===width&&s.reduced,'resized gallery');
      result.breakpoints.push({width,content:row.contentWidth,sections:row.sections,
        hero:row.hero.box,detail:row.detail.box,heroMenu:row.hero.commands,detailMenu:row.detail.commands});
    }
    if(lane==='compact'){
      await media(false);
      await wait(playing,'before close the tile is playing');
      await ui.close();
      assert.equal(await read(),null,'closing discards both shader media surfaces');
      result.closed=true;
    }
  } catch(error) {
    result.error=error.message;
    result.last=await read().catch(()=>null);
    throw error;
  } finally {
    phase='done';
    const traffic=await gate.result();
    result.cancelledRequests=traffic.cancelled;
    result.admittedMedia=traffic.delivered.filter(([,host,path])=>host===blob&&paths.get(path)==='Media');
    result.nonStatic=traffic.delivered.filter(([method,host,path])=>method!=='GET'
      || host!==origin&&host!==blob || host===origin&&path.startsWith('/api/'));
    assert.deepEqual(result.nonStatic,[]);
    await writeFile(join(out,lane+'-receipt.json'),JSON.stringify(result,null,2)+'\n');
  }
});
