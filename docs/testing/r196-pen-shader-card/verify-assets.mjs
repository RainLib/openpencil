import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';

const [receipt,out]=process.argv.slice(2);
assert(receipt&&out,'Usage: node verify-assets.mjs OFFLINE_RECEIPT ASSETS_JSON');
const data=JSON.parse(await readFile(receipt,'utf8'));
const verified=[
  {origin:'https://app.pen.dev',path:'/goodies/shader-library/assets/ascii-echo.glsl',type:'XHR',networkType:'Fetch',sample:'ASCII Echo'},
  {origin:'https://app.pen.dev',path:'/goodies/shader-library/assets/tube.glsl',type:'XHR',networkType:'Fetch',sample:'Tube'},
  {origin:'https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com',path:'/goodies/shader-library/images/87e9bb52d3d9d199ddf4.webp',type:'Image'},
];
for(const row of verified){
  assert(data.network.editRequests.some(r=>r.method==='GET'&&r.origin===row.origin&&r.path===row.path&&r.type===(row.networkType??row.type)),
    'exact asset seen as a GET in the isolated offline replay');
  const url=row.origin+row.path;
  const r=await fetch(url,{method:'GET',redirect:'error',credentials:'omit',signal:AbortSignal.timeout(10000)});
  assert.equal(r.url,url);
  assert.equal(r.status,200);
  const mime=r.headers.get('content-type');
  if(row.type==='Image')assert(mime?.startsWith('image/webp'));
  else assert(mime&&!/html|json|image\//i.test(mime));
  const bytes=Buffer.from(await r.arrayBuffer());
  assert(bytes.length>100&&bytes.length<1000000);
  Object.assign(row,{bytes:bytes.length,mime,sha256:createHash('sha256').update(bytes).digest('hex')});
}
await writeFile(out,JSON.stringify(verified,null,2)+'\n');
console.log(JSON.stringify(verified,null,2));
