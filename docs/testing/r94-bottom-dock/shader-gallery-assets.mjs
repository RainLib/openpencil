#!/usr/bin/env node
// Exercise the Inspector's static images, not the animated Goodies gallery.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,repo,withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle,directory,mode='verify']=process.argv.slice(2);
assert(bundle && directory && ['baseline','verify'].includes(mode),'Usage: node shader-gallery-assets.mjs PACKAGE OUT [baseline|verify]');
const out=resolve(directory), fixture=join(out,'shader-gallery.op');
const names=['iridescent_glass','spark_burst','candlesticks_3d','turbulence'];
const hash=buf=>createHash('sha256').update(buf).digest('hex');
await mkdir(out,{recursive:true});
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'test',name:'Asset witness',children:[
  {type:'rectangle',id:'shape',name:'Shader sample',x:40,y:0,width:120,height:80,
    fill:[{type:'shader',preset:'iridescent_glass'}]},
]}]}));

await withDaemon(bundle,false,base=>withChrome(async b=>{
  await b.size(1298,1029,2);
  await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
  const row=await until(()=>b.js(`document.querySelector('[role="treeitem"][aria-label="Shader sample"]')?.dataset.opBounds`),'shape layer');
  const [x,y,r,t]=row.split(',').map(Number);await b.click([(x+r)/2,(y+t)/2]);
  await until(()=>b.js(`!!document.querySelector('[data-op-a11y-id="2010"]')`),'Inspector');
  const document=async()=> (await get(base,'/api/mcp/document')).document;
  const original=await document();
  const requests=()=>b.js(`performance.getEntriesByType('resource').filter(e=>new URL(e.name).pathname.startsWith('/pkg/assets/shader_gallery/'))
    .map(e=>({name:new URL(e.name).pathname.split('/').at(-1),status:e.responseStatus,size:e.decodedBodySize}))`);
  assert.deepEqual(await requests(),[],'no thumbnails loaded at bootstrap');
  await b.click([1180,622]);
  const fetched=mode==='verify' ? await until(async()=>{
    const list=await requests();return list.length===4 && list;
  },'4 real thumbnail fetches') : [];
  const rgba=(image,box)=>{
    const [l,t,r,b]=box, ids=new Set(), calc=createHash('sha256');
    for(let y=t*2;y<b*2;y++)for(let x=l*2;x<r*2;x++) {
      const pixel=image.pixel(x,y);calc.update(pixel);ids.add(pixel.toString('hex'));
    }
    return {hash:calc.digest('hex'),colors:ids.size};
  };
  const aim=[[1083,680,1168,733],[1187,680,1274,733],[1083,773,1168,824],[1187,773,1274,824]];
  await b.move([1048,621]);
  await delay(1000);await b.stable();
  const png=await b.shot(), image=screenPng(png);
  const rendered=aim.map(box=>rgba(image,box));
  assert(rendered.every(g=>g.colors>16),'each card rendered actual thumbnail pixels');
  await writeFile(join(out,'gallery.png'),Buffer.from(png,'base64'));
  assert.deepEqual(await document(),original,'opening gallery did not change the fill');
  if(mode==='verify') {
    assert.deepEqual(fetched.map(x=>x.name).sort(),names.map(x=>x+'.png').sort());
    for(const {name,size,status} of fetched) {
      const src=await readFile(join(repo,'crates/op-editor-ui/assets/shader_gallery',name));
      assert.equal(size,src.length);
      assert.equal(status,200);
      const response=await fetch(base+'/pkg/assets/shader_gallery/'+name);
      // The generic bundle route sends binary assets as octet-stream.
      // CanvasKit decodes them by content, so require the exact PNG bytes.
      assert(response.ok);
      assert.equal(hash(Buffer.from(await response.arrayBuffer())),hash(src));
    }
  }
  await b.click([1235,709]);
  await until(async()=> (await document()).pages[0].children[0].fill[0].preset==='spark_burst','actual Spark Burst apply');
  await b.key('z','KeyZ',2);
  await until(async()=>JSON.stringify(await document())===JSON.stringify(original),'Undo restores original document');
  await writeFile(join(out,'receipt.json'),JSON.stringify({mode,fetched,rendered,apply:'spark_burst',undo:true},null,2)+'\n');
}),fixture);
