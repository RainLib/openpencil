// Real pointer actions on an isolated offline Preview binding surface.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {withPaintProbe} from '../r116-fractional-inspector/paint-probe.mjs';

const [packageArg,outArg]=process.argv.slice(2);
assert(packageArg&&outArg,'PACKAGE OUTPUT');
const bundle=resolve(packageArg),out=resolve(outArg),dpr=2;
const original=fileURLToPath(new URL('preview-slugs.op',import.meta.url));
await mkdir(out,{recursive:true});
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const source=JSON.parse(await readFile(original,'utf8'));
source.children[0].children.push(...[
  ['registration-a',8,30,'#BD006B'],['registration-b',352,176,'#007D4B'],
].map(([id,x,y,color])=>({type:'rectangle',id,x,y,width:8,height:8,fill:[{type:'solid',color}]})));
const fixture=join(out,'browser-slugs.op');
await writeFile(fixture,JSON.stringify(source)+'\n');
const receipt={wasm:sha(await readFile(join(bundle,'op_host_web_bg.wasm'))),
  fixture:sha(await readFile(fixture)),view:[1298,900,dpr],stages:[]};

function surface(bytes) {
  const png=screenPng(bytes);
  const markers=[[189,0,107],[0,125,75]].map(rgb=>({rgb,l:Infinity,t:Infinity,r:-1,b:-1}));
  // The desktop stage fills its background separately. Register two authored
  // rectangles, not the white device backdrop.
  for(let y=24*dpr;y<png.height-20*dpr;y+=2)for(let x=0;x<png.width;x+=2){
    const rgb=png.pixel(x,y);
    const mark=markers.find(m=>rgb.every((v,i)=>Math.abs(v-m.rgb[i])<=1));
    if(mark){mark.l=Math.min(mark.l,x);mark.t=Math.min(mark.t,y);mark.r=Math.max(mark.r,x);mark.b=Math.max(mark.b,y);}
  }
  if(markers.some(m=>m.r<0))return null;
  const [[x,y],[x2,y2]]=markers.map(m=>[(m.l+m.r)/(2*dpr),(m.t+m.b)/(2*dpr)]);
  const sx=(x2-x)/344,sy=(y2-y)/146;
  if(Math.abs(sx-sy)>0.03||sx<.2)return null;
  return {left:x-12*sx,top:y-34*sy,scale:sx};
}

await withDaemon(bundle,false,(base,file)=>withChrome(async b=>withPaintProbe(b,base,bundle,null,async paint=>{
  await b.size(...receipt.view);
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','ws://*/*','wss://*/*']});
  const controls=()=>$controls(b);
  const named=label=>until(async()=> (await controls()).find(e=>e.label===label&&e.role==='button'),
    label,14000);
  const click=async label=>{
    const {rect:[x,y,r,bottom]}=await named(label);
    await b.click([(x+r)/2,(y+bottom)/2]);
  };
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await named('Preview');
  await until(async()=> (await paint.frame()).find(row=>row[0]==='Count: -'),
    'actually loaded bound fixture before disconnecting',14000);
  const before=(await get(base,'/api/mcp/document')).document;
  const persisted=sha(await readFile(file));
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  const since=b.events.length;
  const stage=async count=>{
    await until(async()=> (await paint.frame()).find(row=>row[0]===`Count: ${count}`),
      'painted count '+count,7000).catch(async error=>{
      const frame=(await paint.frame()).slice(0,80);
      const controls=await $controls(b);
      await writeFile(join(out,'diagnostic.png'),Buffer.from(await b.shot(),'base64'));
      await writeFile(join(out,'diagnostic.json'),JSON.stringify({frame,controls,document:before},null,2)+'\n');
      throw error;
    });
    const measurement=await until(async()=>{
      const bytes=await b.shot(), board=surface(bytes);
      return board&&{bytes,board};
    },'painted Preview canvas geometry',10000).catch(async error=>{
      await writeFile(join(out,'geometry-diagnostic.png'),Buffer.from(await b.shot(),'base64'));
      throw error;
    });
    const idx=receipt.stages.length;
    await writeFile(join(out,`count-${idx}-${count}.png`),Buffer.from(measurement.bytes,'base64'));
    receipt.stages.push({count,rect:measurement.board});
    return measurement.board;
  };
  const clickSwitch=({left,top,scale},y)=>b.click([left+46*scale,top+y*scale]);
  await click('Preview');
  await named('Exit preview');
  // Device-entry animation owns pointer input until the stage settles.
  await wait(520);
  await clickSwitch(await stage(2),84);
  await clickSwitch(await stage(3),136);
  await stage(13);
  await b.key('Escape');
  await click('Preview');
  await stage(2);
  await b.key('Escape');
  await named('Preview');
  assert.deepEqual((await get(base,'/api/mcp/document')).document,before);
  assert.equal(sha(await readFile(file)),persisted);
  receipt.afterOffline=b.events.slice(since)
    .filter(e=>e.method==='Network.responseReceived')
    .map(e=>new URL(e.params.response.url).pathname);
  assert.deepEqual(receipt.afterOffline,[]);
  receipt.authoredUnchanged=true;
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
})),fixture);

function $controls(b) {
  return b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'),e=>({
    label:e.getAttribute('aria-label'),role:e.getAttribute('role'),rect:e.dataset.opBounds.split(',').map(Number),
  })).filter(e=>e.rect.length===4 && e.rect[2]>e.rect[0] && e.rect[3]>e.rect[1])`);
}
