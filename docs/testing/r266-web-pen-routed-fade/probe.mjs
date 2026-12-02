// Observe the same R257 authored Pen GLSL on the Web Canvas route.
import assert from 'node:assert/strict';
import {copyFile,mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {digest,withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';

const [pkgArg,serverArg,outArg]=process.argv.slice(2);
assert(pkgArg&&serverArg&&outArg,'node probe.mjs BUNDLE SERVER OUTPUT');
const [pkg,server,out]=[pkgArg,serverArg,outArg].map(x=>resolve(x)), dpr=2;
const width=1280,height=1000;
const src=resolve('docs/testing/r257-native-pen-routed-fade');
const wasm=digest(await readFile(join(pkg,'op_host_web_bg.wasm')));
const report={wasm,width,height,dpr,frames:[]};
await mkdir(out,{recursive:true});
const close=(a,b,tol=2)=>a?.every((n,i)=>Math.abs(n-b[i])<=tol);
const fillA=[16,21,35],fillB=[32,40,64];
const inkA=[255,0,255],inkB=[0,255,255],lowerB=[255,128,0];
const raster=s=>screenPng(s);
function board(z,ink) {
  let l=z.width,t=z.height,r=-1,b=-1,count=0;
  for(let y=115;y<z.height-90;y+=2)for(let x=70;x<z.width-70;x+=2){
    if(!close([...z.pixel(x,y)],ink,1))continue;
    l=Math.min(l,x);t=Math.min(t,y);r=Math.max(r,x);b=Math.max(b,y);count++;
  }
  if(count<200)return null;
  const sx=(r+2-l)/320, sy=(b+2-t)/240;
  if(Math.abs(sx-sy)>0.03)return null;
  return {origin:[l,t],scale:[sx,sy],count};
}
function sample(z,ref) {
  const p=(x,y)=>[...z.pixel(
    Math.round(ref.origin[0]+x*ref.scale[0]),
    Math.round(ref.origin[1]+y*ref.scale[1]))];
  return {
    base:p(120,36),stage:p(-15,92), a6:p(6,92),a21:p(21,92), a36:p(36,92),
    a44:p(44,92),backdrop:p(139,88),clip:p(-4,92),clear:p(21,74),button:p(263,187),
  };
}
function composed(a,b,stage,p) {
  return a.map((v,i)=>Math.round(v*(1-p)**2+b[i]*p+stage[i]*p*(1-p)));
}
function stageProgress(pixels,buttonA) {
  let best={p:null,delta:Infinity};
  for(let i=0;i<=100;i++){
    const p=i/100;
    if(!close(pixels.base,composed(fillA,fillB,pixels.stage,p),4))continue;
    // At the same pose, B has only board fill where A has the bright button.
    // Use this larger color difference to disambiguate quantized board samples.
    const button=composed(buttonA,fillB,pixels.stage,p);
    const delta=Math.max(...button.map((v,n)=>Math.abs(v-pixels.button[n])));
    if(delta<best.delta)best={p,delta};
  }
  return best.p;
}
async function save(name,encoded){
  await writeFile(join(out,name+'.png'),Buffer.from(encoded,'base64'));
}
try {
  await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
    const served=await fetch(base+'/pkg/op_host_web_bg.wasm',{signal:AbortSignal.timeout(7000)});
    assert.equal(digest(Buffer.from(await served.arrayBuffer())),wasm);
    const guard=await guardNetwork(b,localBoot(base));
    await b.size(width,height,dpr);
    await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
    await until(()=>b.js("document.documentElement.dataset.opSmoke==='ok'"),'actual file-bound editor',20000);
    await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
      &&e.params.response.url===base+'/api/mcp/document'&&e.params.response.status===200),
    'canonical document loaded',13000);
    const playing=()=>b.js('Boolean(document.querySelector("[aria-label=\\"Exit preview\\"]"))');
    await b.key('Enter','Enter',2);
    await until(playing,'actual Play shell');
    const chrome = () => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]')).map(e=>({
      label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      box:(e.dataset.opBounds??'').split(',').map(Number),
    }))`);
    if (process.env.OPENPENCIL_REQUIRE_R291_PLAY==='1') {
      const controls = await until(async()=>{
        const rows=await chrome();
        return rows.some(n=>n.label==='Previous screen') && rows;
      }, 'routed Play controls without a screen-name strip');
      const full=controls.find(n=>n.label==='Fullscreen' && n.role==='button');
      assert.equal(full?.box[2],width-12,'Play reaches the right edge of the editor');
      assert(controls.some(n=>n.label==='Next screen'));
      assert(!controls.some(n=>/^(A · outgoing|B · entering|div|section)$/.test(n.label??'')));
      report.stageControls={fullscreen:full.box};
    }
    await b.click([width/2+72,22]);
    const capture=async color=>{
      await b.stable();const png=await b.shot(),z=raster(png),pose=board(z,color);
      return pose&&{png,pose,pixels:sample(z,pose),zoom:pose.scale[0]/dpr};
    };
    let a=await until(()=>capture(fillA),'A source board');
    for(let i=0;i<12&&a.zoom>=0.48;i++) {
      const previous=a.zoom;
      await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width/2,y:height/2,deltaX:0,deltaY:110});
      a=await until(async()=>{
        const candidate=await capture(fillA);
        return candidate&&candidate.zoom<previous-0.025&&candidate;
      },'actual shrinking Canvas transform');
    }
    assert(a.zoom>0.25&&a.zoom<0.48,'virtual extent selects the 1× bucket');
    a=await until(async()=>{const r=await capture(fillA);return r&&r.pixels.a6[0]>220&&r.pixels.a6[2]>220&&r;},
      'A renders the actual earlier cut before route');
    report.a={pose:a.pose,zoom:a.zoom,pixels:a.pixels};
    await save('visible-a',a.png);
    const anchor=a.pose.origin.map((v,i)=>(v+[263,187][i]*a.pose.scale[i])/dpr);
    const now=()=>performance.now();
    const start=now();
    await b.click(anchor);
    const snapshots=[];
    while(now()-start<1050&&snapshots.length<30) {
      const begin=now();
      const encoded=await b.shot();
      const millis=Math.round((begin+now())/2-start);
      snapshots.push({millis,encoded});
    }
    const end=await until(()=>capture(fillB),'routed B settled with its board');
    report.b={pose:end.pose,zoom:end.zoom,pixels:end.pixels};
    await save('settled-b',end.png);
    for(const {encoded,millis} of snapshots){
      // The route recenters onto B. Reuse that settled camera for the
      // frames during Fade rather than sampling from A's old origin.
      const pixels=sample(raster(encoded),end.pose), p=stageProgress(pixels,a.pixels.button);
      const wantCut=p===null?null:composed(inkA,inkB,pixels.stage,p);
      const wantBackdrop=p===null?null:composed(fillA,lowerB,pixels.stage,p);
      report.frames.push({millis,p,pixels,wantCut,wantBackdrop});
      if(p!==null&&p>0.15&&p<0.85)await save('fade-'+millis,encoded);
    }
    const mid=report.frames.filter(r=>r.p!==null&&r.p>=0.18&&r.p<=0.80);
    const overlapping=mid.filter(r=>r.p<=0.63);
    const clipHolds=({pixels})=>close(pixels.clip,pixels.stage,3);
    const clearHolds=({pixels})=>close(pixels.clear,pixels.base,3);
    report.midCount=mid.length;
    report.midOverlapCount=overlapping.length;
    report.midWithCuts=overlapping.filter(f=>close(f.pixels.a6,f.wantCut,16)).length;
    report.midWithBackdrop=mid.filter(f=>close(f.pixels.backdrop,f.wantBackdrop,15)).length;
    report.midWithClip=mid.filter(clipHolds).length;
    report.midWithClear=mid.filter(clearHolds).length;
    assert(mid.length>=2,'must observe the actual transition');
    assert(overlapping.length>=1,'must observe the outgoing and entering cuts overlapping');
    assert(end.pixels.a36[1]>170&&end.pixels.backdrop[0]>180,
      'settled B must prove its cut and lower-scene shader independently');
    if (report.stageControls) {
      const previous=(await chrome()).find(n=>n.label==='Previous screen'&&n.role==='button');
      const [l,t,r,bottom]=previous.box;
      await b.click([(l+r)/2,(t+bottom)/2]);
      await until(async()=>{
        const first=await capture(fillA);
        return first && close(first.pixels.a6,inkA,12);
      },'Previous screen returns to the original rendered route');
      report.stageControls.backAction=true;
    }
    await b.key('Escape');
    await until(async()=>!(await playing()),'actual exit to editor');
    report.exitedPlay=true;
    const net=guard.result();
    report.network={admitted:net.delivered.length,blocked:net.blocked.length};
    if(process.env.OPENPENCIL_REQUIRE_WEB_FADE_CUTS==='1'){
      assert.equal(report.midWithCuts,report.midOverlapCount,'both ordered cuts during routed Fade');
      assert.equal(report.midWithBackdrop,report.midCount,'B backdrop remains scoped during Fade');
      assert.equal(report.midWithClip,report.midCount,'authored ancestor clip holds during Fade');
      assert.equal(report.midWithClear,report.midCount,'empty Object keeps the composed board');
      assert(close(a.pixels.a6,inkA,12),'A shows magenta before the route');
      assert(close(end.pixels.a36,inkB,12)&&close(end.pixels.backdrop,lowerB,12),
        'settled B shows cyan and its orange backdrop');
      assert([a,end].every(f=>clipHolds(f)&&clearHolds(f)),'settled clip and empty Object');
    }
  }),async project=>{
    for(const asset of ['route.pen','prepare.glsl','moving-a.glsl','moving-b.glsl','backdrop-b.glsl'])
      await copyFile(join(src,asset),join(project,asset));
    return {file:join(project,'route.pen')};
  });
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
}
console.log(JSON.stringify({wasm,zoom:report.a.zoom,midCount:report.midCount,
  midWithCuts:report.midWithCuts,midWithBackdrop:report.midWithBackdrop,
  midWithClip:report.midWithClip,midWithClear:report.midWithClear,exitedPlay:report.exitedPlay}));
