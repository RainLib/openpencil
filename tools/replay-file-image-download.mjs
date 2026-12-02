// Actual shared File → Export Image dialog and browser download receipts.
import assert from 'node:assert/strict';
import {mkdir,readFile,readdir,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';

export async function actualFileDownloads({b,width,height,dpr,tag,work,out,fileChoice}){
  const {cdp,events,stable,shot,click}=b;
  const downloads=join(work,'image-downloads');
  await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  return async (stage,fmt,{selected,saveDialog=false,inspectDocument}={})=>{
    const since=events.length;
    await fileChoice(/^Export image/);await stable();
    // Static CanvasKit ExportDialog has no DOM buttons. Use its 392×236
    // centered layout for this plain fixture (no motion section).
    const x=(width-392)/2,y=(height-236)/2;
    await click([x+(fmt==='png'?52:268),y+84]);
    if(fmt==='png')await click([x+52+72*(dpr-1),y+152]);
    if(saveDialog){await stable();await writeFile(join(out,tag+'-file-dialog.png'),Buffer.from(await shot(),'base64'));}
    await click([x+328,y+199]);
    const {name,path,raw}=await until(async()=>{
      const name=(await readdir(downloads)).find(n=>n.endsWith('.'+fmt));
      if(!name)return null;
      const path=join(downloads,name);
      const raw=await readFile(path).catch(error=>{
        if(error.code==='ENOENT')return Buffer.alloc(0);
        throw error;
      });
      const complete=fmt==='png'?raw.length>=20&&raw.subarray(-8,-4).toString()==='IEND'
        :raw.toString().endsWith('</svg>');
      return complete?{name,path,raw}:null;
    },'actual '+fmt+' File download: '+stage,12000);
    await writeFile(join(out,`${tag}-file-${stage}.${fmt}`),raw);
    await rm(path);
    let request=null;
    if(fmt==='png'){
      const call=events.slice(since).find(e=>e.method==='Network.requestWillBeSent'&&
        new URL(e.params.request.url).pathname==='/api/export/raster');
      const response=events.slice(since).find(e=>e.method==='Network.responseReceived'&&
        e.params.requestId===call?.params.requestId);
      assert.equal(response?.params.response.status,200);
      const post=JSON.parse(call.params.request.postData);
      assert.equal(post.format,'png');assert.equal(post.scale,dpr);
      assert.equal(post.selectedNodeId,selected);
      inspectDocument?.(post.document);
      request={status:200,format:post.format,scale:post.scale,node:post.selectedNodeId??null};
    }
    return {raw,name,request};
  };
}

export async function rasterizeDownloadedSvg(js,svg,dpr){
  assert.ok(svg.endsWith('</svg>'),'completed File SVG bytes');
  const data=await until(()=>js(`(async()=>{
    const img=new Image();const url=URL.createObjectURL(new Blob([${JSON.stringify(svg)}],{type:'image/svg+xml'}));
    try {
      await new Promise((resolve,reject)=>{img.onload=resolve;img.onerror=reject;img.src=url;});
      const canvas=document.createElement('canvas');canvas.width=img.naturalWidth*${dpr};canvas.height=img.naturalHeight*${dpr};
      canvas.getContext('2d').drawImage(img,0,0,canvas.width,canvas.height);return canvas.toDataURL().split(',')[1];
    } catch{return null;} finally{URL.revokeObjectURL(url);}
  })()`),'Chrome rasterizes the vector download');
  return screenPng(data);
}
