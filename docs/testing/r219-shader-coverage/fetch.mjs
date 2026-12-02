// Fetch the reviewed static catalogue objects into an untracked scratch directory.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';

const [dir]=process.argv.slice(2);
assert(dir,'OUTPUT_DIR');
const out=resolve(dir);
const manifest=await readFile(new URL('../../../crates/op-editor-core/assets/pen-shader-catalog-v1.json',import.meta.url));
const manifestHash=hash(manifest);
const tiles=JSON.parse(manifest).families.flatMap(f=>f.tiles);
const host='https://app.pen.dev/goodies/shader-library/';
const assets=[];
for(const [key,className,re,limit] of [
  ['glsl','assets',/^[A-Za-z0-9][A-Za-z0-9_-]{0,95}\.glsl$/,256*1024],
  ['example','examples',/^[A-Za-z0-9][A-Za-z0-9_-]{0,95}\.pen\.json$/,2*1024*1024],
]){
  await mkdir(join(out,className),{recursive:true});
  for(const name of [...new Set(tiles.map(t=>t[key]))].sort()){
    assert(re.test(name),'asset outside the reviewed object name class');
    assets.push({className,name,limit});
  }
}

function hash(bytes){return createHash('sha256').update(bytes).digest('hex');}

async function retrieve({className,name,limit}){
  const row={className,name};
  try{
    const res=await fetch(new URL(className+'/'+name,host),{
      credentials:'omit',referrerPolicy:'no-referrer',redirect:'error',signal:AbortSignal.timeout(18000),
    });
    row.status=res.status;
    row.mime=res.headers.get('Content-Type');
    if(!res.ok){await res.body?.cancel();return row;}
    if(Number(res.headers.get('Content-Length'))>limit){
      await res.body?.cancel();throw Error('declared body exceeds audit cap');
    }
    const chunks=[];
    let length=0;
    const reader=res.body.getReader();
    try {
      for(;;){
        const {value,done}=await reader.read();
        if(done)break;
        length+=value.byteLength;
        if(length>limit)throw Error('stream exceeded audit cap');
        chunks.push(value);
      }
    }catch(error){await reader.cancel().catch(()=>{});throw error;}
    finally{reader.releaseLock();}
    const bytes=Buffer.concat(chunks,length);
    const text=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
    if(className==='examples'){
      assert(Array.isArray(JSON.parse(text)),'example is not a JSON array');
    }else assert(!text.startsWith('<!DOCTYPE')&&!text.startsWith('<html'),'source is an HTML document');
    row.bytes=length;
    row.sha256=hash(bytes);
    await writeFile(join(out,className,name),bytes);
  }catch(error){row.error=error.message;}
  return row;
}

let next=0;
const rows=[];
await Promise.all(Array.from({length:5},async()=>{
  while(next<assets.length){
    const i=next++;
    rows[i]=await retrieve(assets[i]);
  }
}));
await writeFile(join(out,'assets-receipt.json'),JSON.stringify({manifestHash,rows},null,2)+'\n');
const good=rows.filter(r=>r.sha256).length;
console.log(`${good}/${assets.length} reviewed objects received`);
if(good!==assets.length)process.exitCode=1;
