import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';

const [wide,compact,out]=process.argv.slice(2);
assert(wide&&compact&&out,'WIDE_RECEIPT COMPACT_RECEIPT OUTPUT');
const raw=await Promise.all([wide,compact].map(async path=>JSON.parse(await readFile(path,'utf8'))));
const urls=new Set(raw.flatMap(r=>r.catalogLayout.layout.visible.map(x=>x.path)).filter(Boolean));
const host='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
const rows=[];
for(const url of urls){
  const {origin,pathname,search}=new URL(url);
  assert(origin===host&&!search&&/^\/goodies\/shader-library\/images\/[a-f0-9]{20}\.webp$/.test(pathname));
  const response=await fetch(url,{method:'GET',redirect:'error',credentials:'omit',signal:AbortSignal.timeout(10000)});
  assert.equal(response.url,url);
  assert.equal(response.status,200);
  const mime=response.headers.get('content-type');
  assert.match(mime,/^image\/webp/);
  const bytes=Buffer.from(await response.arrayBuffer());
  assert(bytes.length<1_000_000);
  const sha256=createHash('sha256').update(bytes).digest('hex');
  assert(sha256.startsWith(pathname.split('/').at(-1).split('.')[0]));
  rows.push({origin,path:pathname,type:'Image',bytes:bytes.length,mime,sha256});
}
await writeFile(out,JSON.stringify(rows,null,2)+'\n');
