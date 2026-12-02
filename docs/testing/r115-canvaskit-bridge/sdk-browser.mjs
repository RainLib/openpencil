#!/usr/bin/env node
// Verify a generated SDK's ESM siblings and draw real pixels in private Chrome.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {createServer} from 'node:http';
import {readdir,readFile,writeFile} from 'node:fs/promises';
import {basename,join,relative} from 'node:path';
import {fileURLToPath} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {readBridgeGraph} from '../../../tools/canvaskit-bridge-sources.mjs';

const [pkg,output]=process.argv.slice(2);
assert(pkg&&output,'Usage: node sdk-browser.mjs GENERATED_SDK_PACKAGE OUTPUT.json');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const main=await readFile(join(pkg,'op_web_sdk.js'),'utf8');
const entry=main.match(/from ['"]\.\/(snippets\/[^'"\n]+\/op_ck_bridge\.js)['"]/)?.[1];
assert(entry,'SDK entry imports the bridge');
const bundled=await readBridgeGraph(join(pkg,entry),entry);
const local=fileURLToPath(new URL('../../../crates/op-host-web/src/op_ck_bridge.js',import.meta.url));
const source=await readBridgeGraph(local);
const expected=Object.fromEntries(source.files.map(f=>[basename(f.path),sha(f.original)]));
const staged=Object.fromEntries(bundled.files.map(f=>[basename(f.path),sha(f.original)]));
assert.deepEqual(staged,expected);

const fixture={version:'1.0.0',pages:[{id:'p',name:'Draw',children:[{
  id:'rect',name:'SDK rectangle',type:'rectangle',x:96,y:94,width:184,height:108,
  fill:[{type:'solid',color:'#E84040'}],
}]}]};
const html=`<!doctype html><meta charset="utf-8"><canvas id="probe" width="800" height="600"></canvas>
<script type="module">
import init, {Viewer} from './pkg/op_web_sdk.js';
try {
  await init();
  const viewer=new Viewer();
  viewer.load_str(${JSON.stringify(JSON.stringify(fixture))});
  await viewer.attach_canvas('probe');
  window.r115Sdk={pages:viewer.page_count()};
} catch(error) { window.r115Sdk={error:String(error)}; }
</script>`;
const wasm=await readFile(join(pkg,'op_web_sdk_bg.wasm'));
const imports=WebAssembly.Module.imports(await WebAssembly.compile(wasm));
assert(!imports.some(entry=>entry.module==='env'));
const assets=new Map([['/',['text/html',html]],['/pkg/op_web_sdk.js',['text/javascript',main]],
  ['/pkg/op_web_sdk_bg.wasm',['application/wasm',wasm]]]);
const snippets=await readdir(join(pkg,'snippets'),{recursive:true,withFileTypes:true});
for(const entry of snippets.filter(file=>file.isFile()&&file.name.endsWith('.js'))){
  const path=join(entry.parentPath,entry.name);
  assets.set('/pkg/'+relative(pkg,path),['text/javascript',await readFile(path)]);
}
for(const [file,type] of [['canvaskit.js','text/javascript'],['canvaskit.wasm','application/wasm']]){
  const url=new URL('../../../crates/op-host-web/assets/canvaskit/'+file,import.meta.url);
  assets.set('/canvaskit/'+file,[type,await readFile(url)]);
}
const served=[];
const server=createServer((req,res)=>{
  const artifact=req.method==='GET'&&assets.get(new URL(req.url,'http://127.0.0.1').pathname);
  if(!artifact){res.writeHead(404).end();return;}
  served.push(req.url);
  res.writeHead(200,{'Content-Type':artifact[0]}).end(artifact[1]);
});
await new Promise((ready,failed)=>{server.once('error',failed);server.listen(0,'127.0.0.1',ready);});
try{
  await withChrome(async b=>{
    await b.size(850,650,1);
    await b.cdp('Page.navigate',{url:'http://127.0.0.1:'+server.address().port+'/'});
    const ready=await until(()=>b.js('window.r115Sdk'),'SDK attached to a real canvas',24000);
    assert.deepEqual(ready,{pages:1});
    await b.stable();
    const screenshot=await b.shot();
    const pixels=screenPng(screenshot);
    let matching=0;
    for(let y=0;y<pixels.height;y+=2)for(let x=0;x<pixels.width;x+=2){
      const [r,g,blue]=pixels.pixel(x,y);
      if(Math.abs(r-232)<=1&&Math.abs(g-64)<=1&&Math.abs(blue-64)<=1)matching++;
    }
    assert(matching>2000,'visible pixels from the SDK document');
    assert(bundled.files.every(f=>served.includes('/pkg/'+f.route)));
    await writeFile(output,JSON.stringify({passed:true,wasmSha256:sha(wasm),envImports:0,staged,ready,
      matching,stride:2,served:[...new Set(served)]},null,2)+'\n');
    console.log(`SDK mounted all ${bundled.files.length} bridge modules and painted ${matching} sampled pixels`);
  });
}finally{
  await new Promise(ready=>server.close(ready));
}
