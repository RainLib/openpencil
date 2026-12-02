// Compare the settled Home logo before and after moving its PNG out of Wasm.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';

const [pkg,dir,expected]=process.argv.slice(2);
assert(pkg&&dir,'Usage: node brand.mjs PACKAGE OUTPUT [BASELINE_JSON]');
const out=resolve(dir);
await mkdir(out,{recursive:true});
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const asset='/pkg/assets/brand-logo-128.png';
const source=new URL('../../../crates/op-editor-ui/assets/brand-logo-128.png',import.meta.url);
const fixture=new URL('../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op',import.meta.url);
await withDaemon(pkg,false,async (base,file)=>withChrome(async b=>{
  assert(!['4310','4311','4312','4313'].includes(new URL(base).port));
  const before=hash(await readFile(file));
  await b.size(1298,1029,2);
  const gate=await guardNetwork(b,localBoot(base));
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const hit=async label=>{
    const [l,t,r,d]=await until(()=>b.js("[...document.querySelectorAll('[data-op-a11y-id]')]"+
      ".find(e=>e.getAttribute('aria-label')==="+JSON.stringify(label)+")?.dataset.opBounds?.split(',').map(Number)"),
      'visible '+label,16000);
    await b.click([(l+r)/2,(t+d)/2]);
  };
  await hit('File menu');
  await hit('Drafting table');
  const clip={x:80,y:11,width:34,height:34,scale:1};
  const sample=await until(async()=>{
    await b.stable();
    const shot=(await b.cdp('Page.captureScreenshot',{format:'png',clip})).data;
    const image=screenPng(shot), pixels=Buffer.alloc(image.width*image.height*3);
    let whites=0, blues=0, n=0;
    for(let y=0;y<image.height;y++)for(let x=0;x<image.width;x++){
      const p=image.pixel(x,y);
      if(p.every(v=>v>235))whites++;
      if(p[0]<125&&p[1]>120&&p[2]>155)blues++;
      p.copy(pixels,n);n+=3;
    }
    return whites>300&&blues>40&&{shot,rgbSha256:hash(pixels),white:whites,blue:blues};
  },'real Home logo, not its placeholder',16000).catch(async error=>{
    await writeFile(join(out,'home-diagnostic.png'),Buffer.from(await b.shot(),'base64'));
    throw error;
  });
  await writeFile(join(out,'home-brand.png'),Buffer.from(sample.shot,'base64'));
  assert.equal(hash(await readFile(file)),before);
  const receipt={rgbSha256:sample.rgbSha256,white:sample.white,blue:sample.blue,clip,
    wasmSha256:hash(await readFile(join(pkg,'op_host_web_bg.wasm'))),sourceSha256:hash(await readFile(source))};
  const requests=gate.result().delivered.filter(row=>row[2]===asset);
  receipt.browserRequests=requests.length;
  if(expected){
    const baseline=JSON.parse(await readFile(expected,'utf8'));
    assert.equal(requests.length,1,'browser fetched the brand asset once');
    const response=b.events.find(e=>e.method==='Network.responseReceived'&&new URL(e.params.response.url).pathname===asset);
    assert.equal(response?.params.response.status,200);
    const staged=await fetch(base+asset);
    assert(staged.ok);
    assert.equal(hash(Buffer.from(await staged.arrayBuffer())),receipt.sourceSha256);
    assert.equal(receipt.rgbSha256,baseline.rgbSha256,'lossless settled logo pixels');
  }else{
    assert.equal(requests.length,0,'baseline paints the embedded logo');
  }
  await writeFile(join(out,'brand.json'),JSON.stringify(receipt,null,2)+'\n');
  console.log(JSON.stringify(receipt));
}),fixture);
