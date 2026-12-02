import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withChrome,until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';

const [arg]=process.argv.slice(2);
assert(arg,'OUTPUT');
const out=resolve(arg);
await mkdir(out,{recursive:true});
const mediaBase='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com/goodies/shader-library/videos/';
const movie=mediaBase+'ed8b7b4603f0c9fcc2ea.webm', broken=mediaBase+'7978c38bbae4571d449d.webm';
const mime='video/webm; codecs="av01.0.04M.08.0.111.01.01.01.0"';

async function mount(movie,broken,mime) {
  const {createGoodiesVideoPainter}=await import('/bridge.js');
  const CK=await CanvasKitInit({locateFile:name=>'/canvaskit/'+name});
  const el=document.getElementById('display');
  let surface=CK.MakeWebGLCanvasSurface(el.id);
  if (!surface) throw Error('actual CanvasKit WebGL surface required');
  let active=null, paired=false, ready=false, pending=false, frames=0, drawn=false;
  const players=[], create=document.createElement.bind(document);
  document.createElement=(name,...args)=>{
    const node=create(name,...args);
    if(name==='video')players.push(node);
    return node;
  };
  const work={gray:CK.Color4f(.07,.09,.145,1),still:CK.Color4f(.70,.17,.43,1),menu:CK.Color4f(0,1,.678,1)};
  const paint=new CK.Paint();
  const draw=(cv,xywh,color)=>{
    paint.setColor(color);
    cv.drawRect(CK.XYWHRect(...xywh),paint);
  };
  const frame=()=>{
    pending=false;
    const cv=surface.getCanvas();
    cv.clear(work.gray);
    layer.beginFrame();
    drawn=false;
    if(active){
      cv.save();
      cv.clipRect(CK.XYWHRect(50,80,240,168),CK.ClipOp.Intersect,false);
      draw(cv,[50,80,260,180],work.still);
      drawn=layer.draw(0,active,mime,50,80,260,180);
      draw(cv,[80,214,150,28],work.menu);
      cv.restore();
    }
    if(paired)layer.draw(1,movie,mime,320,80,160,100);
    surface.flush();
    layer.endFrame();
    frames++;
  };
  const invalidate=()=>{
    if(!pending){pending=true;requestAnimationFrame(frame);}
  };
  const layer=createGoodiesVideoPainter({CK,document,surface:()=>surface,
    canvas:()=>surface.getCanvas(),invalidate});
  window.witness={
    set(name) {
      active=name==='movie'?movie:name==='broken'?broken:name==='invalid'?movie+'?escape=1':null;
      paired=name==='paired';
      if(paired)active=movie;
      invalidate();
    },
    changeSurface() {
      layer.resetTextures();
      surface.delete();
      el.width=502;
      surface=CK.MakeWebGLCanvasSurface(el.id);
      invalidate();
    },
    close(){layer.close();active=null;paired=false;invalidate();},
    read(){return {ready,frames,drawn,players:players.map(v=>({
      src:v.getAttribute('src'),paused:v.paused,currentTime:v.currentTime,loaded:v.readyState,
      crossOrigin:v.crossOrigin,muted:v.muted,loop:v.loop,inline:v.playsInline,
    }))};},
  };
  ready=true;
  frame();
}

const canvasRoot=new URL('../../../crates/op-host-web/assets/canvaskit/',import.meta.url);
const files=new Map([
  ['/bridge.js',['text/javascript',new URL('../../../crates/op-host-web/src/op_ck_bridge_video.js',import.meta.url)]],
  ['/canvaskit/canvaskit.js',['text/javascript',new URL('canvaskit.js',canvasRoot)]],
  ['/canvaskit/canvaskit.wasm',['application/wasm',new URL('canvaskit.wasm',canvasRoot)]],
]);
const html=`<!doctype html><meta charset="utf-8"><link rel="icon" href="data:,">
<style>body{margin:0;background:#000}</style>
<canvas id="display" width="500" height="350"></canvas><script src="/canvaskit/canvaskit.js"></script>
<script type="module">(${mount})(${JSON.stringify(movie)},${JSON.stringify(broken)},${JSON.stringify(mime)})
.catch(error=>window.witnessError=String(error));</script>`;
const server=createServer(async(req,res)=>{
  if(req.url==='/'){
    res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});res.end(html);return;
  }
  const file=files.get(req.url);
  if(!file){res.writeHead(404);res.end();return;}
  res.writeHead(200,{'Content-Type':file[0]});
  res.end(await readFile(file[1]));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const base='http://127.0.0.1:'+server.address().port;
const receipt={states:{},pixels:{},network:{attempted:[],responses:[]}};
try {
  await withChrome(async b=>{
    await b.size(500,350,1);
    await b.cdp('Network.setBypassServiceWorker',{bypass:true});
    await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
    const networkErrors=[];
    b.listen('Fetch.requestPaused',({requestId,request,resourceType})=>{
      const u=new URL(request.url);
      const local=u.origin===base&&(u.pathname==='/'||files.has(u.pathname));
      const official=request.url===movie;
      if(!local)receipt.network.attempted.push([request.url===movie?'movie':
        request.url===broken?'withheld clip':'unexpected',resourceType]);
      const admit=request.method==='GET'&&(local||official);
      void b.cdp(admit?'Fetch.continueRequest':'Fetch.failRequest',
        admit?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>{
        if(!error.message.includes('Invalid InterceptionId'))networkErrors.push(error.message);
      });
    });
    b.listen('Network.responseReceived',({response,type})=>{
      if(response.url===movie)receipt.network.responses.push({type,status:response.status,mime:response.mimeType});
      else if(new URL(response.url).origin!==base)networkErrors.push('unexpected response origin');
    });
    await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
    await b.cdp('Page.navigate',{url:base+'/'});
    const read=()=>b.js('window.witnessError?{error:window.witnessError}:window.witness?.read()');
    const state=(f,label,ms=15000)=>until(async()=>{
      const s=await read();if(s?.error)throw Error(s.error);return s&&f(s)&&s;
    },label,ms);
    const set=name=>b.js(`window.witness.set(${JSON.stringify(name)})`);
    const grab=async(name)=>{
      const bytes=await b.shot();
      await writeFile(join(out,name+'.png'),Buffer.from(bytes,'base64'));
      return screenPng(bytes);
    };
    const rgba=(img,point)=>[...img.pixel(...point)];
    const same=(a,b)=>a.every((value,i)=>Math.abs(value-b[i])<=2);
    const visible=s=>s.drawn&&!s.players.at(-1).paused&&s.players.at(-1).currentTime>.06;
    receipt.states.initial=await state(s=>s.ready,'same vendored CanvasKit initializes');
    assert.equal(receipt.states.initial.players.length,0);
    await set('movie');
    receipt.states.first=await state(visible,'actual cross-origin video texture reaches CanvasKit');
    const first=await grab('motion-a');
    assert.deepEqual(receipt.network.attempted.map(([path])=>path),['movie']);
    const now=receipt.states.first.players.at(-1).currentTime;
    await delay(420);
    receipt.states.second=await state(s=>visible(s)&&s.players.at(-1).currentTime>now+.25,
      'actual video frame updates advance texture');
    const second=await grab('motion-b');
    let changed=0;
    for(let y=95;y<190;y+=5)for(let x=60;x<270;x+=5){
      if(!same(rgba(first,[x,y]),rgba(second,[x,y])))changed++;
    }
    assert(changed>16,'texture changes real framebuffer pixels');
    for(const img of [first,second]){
      assert(same(rgba(img,[300,100]),[18,23,37]),'video is clipped by CanvasKit, not drawn over sidebar');
      assert(same(rgba(img,[100,230]),[0,255,173]),'foreground menu still covers moving window');
    }
    receipt.pixels={changed,clip:rgba(second,[300,100]),foreground:rgba(second,[100,230])};
    assert.equal(receipt.states.first.players[0].crossOrigin,'anonymous');
    assert(receipt.states.first.players[0].muted&&receipt.states.first.players[0].loop&&receipt.states.first.players[0].inline);
    await b.js('window.witness.changeSurface()');
    receipt.states.resized=await state(s=>visible(s)&&s.frames>receipt.states.second.frames,'new surface repaints');
    assert.equal(receipt.states.resized.players.length,1,'GPU rebind keeps decoder');
    await set('offscreen');
    receipt.states.offscreen=await state(s=>!s.drawn&&s.players[0].src===null&&s.players[0].paused,
      'leaving clip releases URL and decoder');
    await delay(240);
    assert.equal((await read()).frames,receipt.states.offscreen.frames,'no GIF-like idle repaint loop');
    await set('movie');
    receipt.states.returned=await state(s=>visible(s)&&s.players.length===2,'scrolling back opens the decoder');
    const reduced=flag=>b.cdp('Emulation.setEmulatedMedia',{features:[
      {name:'prefers-reduced-motion',value:flag?'reduce':'no-preference'},
    ]});
    await reduced(true);
    receipt.states.reduced=await state(s=>!s.drawn&&s.players.every(v=>v.paused&&v.src===null),'reduced motion releases video');
    const still=await grab('still');
    receipt.pixels.still=rgba(still,[100,100]);
    assert(same(receipt.pixels.still,[179,43,110]));
    await reduced(false);
    await state(s=>visible(s)&&s.players.length===3,'changing preference resumes visible tile');
    await set('broken');
    receipt.states.failed=await state(s=>!s.drawn&&s.players.length===4&&s.players[3].src===null,'denied clip falls back to still');
    const priorFailures=receipt.network.attempted.filter(([path])=>path==='withheld clip').length;
    await set('broken');
    const next=await state(s=>s.frames>receipt.states.failed.frames&&s.players.length===4,
      'failure stays on the poster across repaint');
    assert.equal(receipt.network.attempted.filter(([path])=>path==='withheld clip').length,priorFailures);
    await set('invalid');
    await state(s=>s.frames>next.frames&&s.players.length===4&&!s.drawn,'reject non-catalogue URL');
    await set('paired');
    receipt.states.paired=await state(s=>s.drawn&&s.players.length===6&&s.players.slice(-2)
      .every(v=>!v.paused&&v.currentTime>.06),'two visible cards with one URL decode independently');
    await set('movie');
    receipt.states.onlyFirst=await state(s=>s.drawn&&!s.players[4].paused&&s.players[5].src===null,
      'dropping one duplicate does not stop the other');
    await b.js('window.witness.close()');
    receipt.states.closed=await state(s=>!s.drawn&&s.players.every(v=>v.paused&&v.src===null),'close releases both cards');
    assert.deepEqual(networkErrors,[]);
    assert(!receipt.network.attempted.some(([path])=>path==='unexpected'));
    assert(receipt.network.responses.every(r=>[200,206].includes(r.status)&&r.mime==='video/webm'));
    assert(receipt.network.responses.length>=1);
  });
} finally {
  await new Promise(resolve=>server.close(resolve));
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}
