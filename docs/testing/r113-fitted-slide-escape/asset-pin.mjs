// Pin the actual local response bytes on both sides of the input replay.
// 4310 (when named) is only ever used for anonymous static GETs.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,readdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {isDeepStrictEqual as equal} from 'node:util';

const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const wasm='/pkg/op_host_web_bg.wasm';
const staticPaths=['/','/pkg/op_host_web.js',wasm,'/canvaskit/canvaskit.js','/canvaskit/canvaskit.wasm'];
const localck=new URL('../../../crates/op-host-web/assets/canvaskit/',import.meta.url);

async function hashes(paths,load) {
  return Object.fromEntries(await Promise.all(paths.map(async path=>[path,sha(await load(path))])));
}

function loopback(origin) {
  const url=new URL(origin);
  assert(url.protocol==='http:' && url.hostname==='127.0.0.1' && url.origin===origin,origin+' local origin');
  return origin;
}

function staticBytes(origin) {
  return async path=>{
    const res=await fetch(origin+path,{cache:'no-store',redirect:'error',signal:AbortSignal.timeout(8000)});
    assert(res.ok,`GET ${origin}${path} returned ${res.status}`);
    return Buffer.from(await res.arrayBuffer());
  };
}

export async function start(base,bundle,out,daemon) {
  loopback(base);
  assert.notEqual(new URL(base).port,'4310');
  const preview=process.env.R113_PREVIEW_ORIGIN?loopback(process.env.R113_PREVIEW_ORIGIN):null;
  const additions=(await readdir(join(bundle,'snippets'),{recursive:true})).filter(p=>p.endsWith('.js'))
    .sort().map(p=>'/pkg/snippets/'+p);
  const paths=staticPaths.concat(additions);
  const check=async()=>({
    at:new Date().toISOString(),
    daemon:sha(await readFile(daemon)),
    disk:await hashes(paths.slice(1),p=>p.startsWith('/pkg/')?
      readFile(join(bundle,p.slice(5))):readFile(new URL(p.slice('/canvaskit/'.length),localck))),
    replay:await hashes(paths,staticBytes(base)),
    preview:preview?await hashes(paths,staticBytes(preview)):null,
  });
  const expect=process.env.R113_EXPECT_WASM??null;
  const receipt={preview,expect,valid:false};
  const save=()=>writeFile(join(out,'asset-pin.json'),JSON.stringify(receipt,null,2)+'\n');
  const matched=({disk,replay,preview:served})=>
    (!served||equal(replay,served))&&Object.entries(disk).every(([p,d])=>replay[p]===d)&&
    (!expect||replay[wasm]===expect);
  try {
    receipt.before=await check();
  } catch (error) {
    receipt.error=String(error);
  }
  await save();
  const {before}=receipt;
  assert(before&&matched(before),'product preflight differs from disk, the preview or the requested SHA');
  return {async finish(events) {
    receipt.browser=events.filter(e=>e.method==='Network.responseReceived')
      .map(({params:{response:r}})=>({url:new URL(r.url),status:r.status,cached:r.fromDiskCache||r.fromPrefetchCache}))
      .filter(r=>r.url.origin===base&&paths.includes(r.url.pathname))
      .map(r=>({path:r.url.pathname,status:r.status,cached:!!r.cached}));
    try {
      receipt.after=await check();
      receipt.valid=matched(receipt.after)&&equal(before.disk,receipt.after.disk)&&
        equal(before.replay,receipt.after.replay)&&equal(before.preview,receipt.after.preview)&&
        before.daemon===receipt.after.daemon&&paths.every(path=>
          receipt.browser.some(r=>r.path===path&&r.status===200&&!r.cached));
    } catch (error) {
      receipt.error=String(error);
    }
    await save();
    assert(receipt.valid,'product pin invalidated or Chrome did not fetch every pinned asset');
  }};
}
