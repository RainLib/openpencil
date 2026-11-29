// Read-only confirmation through the existing loopback preview, not an ephemeral daemon.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {mediaHost,moviePaths,posterPaths} from './browser-kit.mjs';

const [origin,packageDir,fixture,out]=process.argv.slice(2);
assert(origin&&packageDir&&fixture&&out,'LOOPBACK_URL PACKAGE FIXTURE OUTPUT');
const base=new URL(origin).origin;
assert.equal(new URL(base).hostname,'127.0.0.1');
const wasmPath='/pkg/op_host_web_bg.wasm';
const wasm=await hashFile(join(packageDir,'op_host_web_bg.wasm'));
const file=await hashFile(fixture);
const digest=async()=>{
  const response=await fetch(base+wasmPath,{cache:'no-store',redirect:'error'});
  assert(response.ok);
  return sha(Buffer.from(await response.arrayBuffer()));
};
assert.equal(await digest(),wasm);
await mkdir(out,{recursive:true});
await withChrome(async b=>{
  const boot=localBoot(base);
  const network=await guardNetwork(b,(u,m,t)=>boot(u,m,t)||m==='GET'&&
    !u.search&&u.origin===mediaHost&&[...posterPaths,...moviePaths].includes(u.pathname));
  await b.size(1298,900,2);
  await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const elements=()=>b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id][data-op-bounds]'), e=>({
    id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
    selected:e.getAttribute('aria-pressed'),box:e.dataset.opBounds.split(',').map(Number),
  })).filter(e=>e.box[2]>e.box[0]&&e.box[3]>e.box[1])`);
  const lookup=async value=>(await elements()).find(e=>e.id===value||e.label===value);
  const named=value=>until(()=>lookup(value),value,13000);
  const click=async value=>{
    const [l,t,r,bottom]=(await named(value)).box;
    await b.click([(l+r)/2,(t+bottom)/2]);
  };
  await click('Goodies');
  await click('Shaders');
  const card=await named('Use shader example: ASCII Echo — Real usage scene');
  const [l,t,r,bottom]=card.box;
  const hero=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&
    e.params.response.url===mediaHost+moviePaths[0]&&e.params.response.status===206),
  'the public hero clip loads through the locally served release',16000);
  await b.move([(l+r)/2,t+(bottom-t)*.15]);
  await named('Apply Shader Effect: ASCII Echo — Real usage scene');
  await writeFile(join(out,'live-gallery.png'),Buffer.from(await b.shot(),'base64'));
  await click('Close Goodies');
  await until(async()=>!await lookup(card.label),'gallery closed');
  if(!await lookup('1013'))await click('1022');
  await click('1013');
  await until(async()=> (await lookup('1013'))?.selected==='true','Components is active');
  await click('1014');
  await named('Browse kit: OpenPencil Starter');
  assert.equal(await digest(),wasm);
  assert.equal(await hashFile(fixture),file);
  const {delivered}=network.result();
  assert(delivered.every(([m,host,path])=>m==='GET'||m==='POST'&&host===base&&
    ['/api/mcp/selection','/api/mcp/sync-reset'].includes(path)));
  assert(!delivered.some(([,host])=>host==='https://app.pen.dev'));
  await writeFile(join(out,'preview.json'),JSON.stringify({
    port:Number(new URL(base).port),wasm,document:file,unchangedDocument:true,liveGallery:true,
    heroStatus:hero.params.response.status,components:true,libraries:true,
  })+'\n');
});
