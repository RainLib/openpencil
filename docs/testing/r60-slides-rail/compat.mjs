// Run the unmodified R54 camera assertions and original R15 Play fixture
// on a diagnostic staging copy of the same R60 release wasm.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {createReadStream} from 'node:fs';
import {mkdir, stat} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {extname, join, resolve} from 'node:path';
import {repo, withDaemon} from './harness.mjs';

const [arg, output, filter='all']=process.argv.slice(2);
assert(arg&&output&&['all','r54','r15'].includes(filter),'Usage: compat.mjs /diagnostic-site /output [all|r54|r15]');
const site=resolve(arg), out=resolve(output);
await mkdir(out,{recursive:true});
async function replay(script,...args) {
  await new Promise((ready,fail)=>{
    const worker=spawn(process.execPath,[script,...args],{cwd:repo,stdio:'inherit'});
    worker.once('error',fail);
    worker.once('exit',code=>code===0?ready():fail(Error(script+' '+code)));
  });
}
if (filter !== 'r15') for (const width of ['wide','narrow']) {
  await withDaemon(join(site,'pkg'),false,(base,file)=>replay('docs/testing/r48-deck-fallback/replay.mjs',base,file,
    join(out,'r54-'+width),'east',width,'--fixed','--r54=composition','--case=blank-split-certified'));
}
if (filter !== 'r54') {
  const types={'.js':'text/javascript','.mjs':'text/javascript','.html':'text/html','.wasm':'application/wasm','.json':'application/json','.op':'application/json'};
  const server=createServer(async (req,res)=>{
    const name=new URL(req.url,'http://127.0.0.1').pathname;
    const file=resolve(site,'.'+(name==='/'?'/index.html':name));
    if(!file.startsWith(site+'/')||!(await stat(file).catch(()=>null))?.isFile()) {res.writeHead(404).end();return;}
    res.writeHead(200,{'Content-Type':types[extname(file)]??'application/octet-stream'});
    createReadStream(file).pipe(res);
  });
  await new Promise(ready=>server.listen(0,'127.0.0.1',ready));
  try {
    await replay('docs/testing/r15-play-frame-owner/replay.mjs','http://127.0.0.1:'+server.address().port,
      join(out,'r15'),'--play-only');
  } finally {
    server.close();
  }
}
