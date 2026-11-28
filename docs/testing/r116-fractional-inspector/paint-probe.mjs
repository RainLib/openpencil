// Observe calls made by the real painter in one disposable Chrome tab.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {fontHash} from '../r108-long-word-wrap/matrix.mjs';

const sha=bytes=>createHash('sha256').update(bytes).digest('hex');

export async function withPaintProbe(b, base, pkg, fontPath, run) {
  const main=await readFile(join(pkg,'op_host_web.js'),'utf8');
  const relative=main.match(/from ['"](\.\/snippets\/[^'"\n]+\/op_ck_bridge\.js)['"]/)?.[1];
  assert(relative,'CanvasKit FFI entry in the compiled package');
  const bridge=await readFile(join(pkg,relative),'utf8');
  const entry='export async function opCkInit(';
  assert.equal(bridge.split(entry).length,2,'stable FFI entry seam');
  const traced=bridge.replace(entry,'async function r116Init(')+`
export async function opCkInit(...args) {
  const bridge=await r116Init(...args);
  const wrap=(key, hook)=>{
    const method=bridge[key];
    bridge[key]=function(...values) { return hook(method, this, values); };
  };
  let frame=[];
  wrap('beginFrame',(f, self, a)=>{frame=[];return f.apply(self,a);});
  wrap('endFrame',(f, self, a)=>{
    const result=f.apply(self,a);window.r116Paint=frame;return result;
  });
  for(const key of ['drawText','drawShapedText'])wrap(key,(f,self,a)=>{
    if(frame.length<5000)frame.push(a.slice(0,5));
    return f.apply(self,a);
  });
  wrap('registerBundledFont',(f,self,a)=>{
    const result=f.apply(self,a);
    if(result&&(a[0]==='Inter'||a[0]==='inter')){
      const bytes=Uint8Array.from(a[1]);
      void crypto.subtle.digest('SHA-256',bytes).then(d=>{
        window.r116Font=Array.from(new Uint8Array(d),x=>x.toString(16).padStart(2,'0')).join('');
      });
    }
    return result;
  });
  return bridge;
}
`;
  const bridgeUrl=new URL('/pkg/'+relative.slice(2),base).href;
  const bodies=new Map([[bridgeUrl,[Buffer.from(traced),'text/javascript']]]);
  if(fontPath){
    const font=await readFile(fontPath);
    assert.equal(sha(font),fontHash,'same Inter bytes served to the reference guest');
    bodies.set(new URL('/pkg/assets/fonts/Inter-VF.ttf',base).href,[font,'font/ttf']);
  }
  const faults=[];
  const release=b.listen('Fetch.requestPaused',({requestId,request})=>{
    const [bytes,type]=bodies.get(request.url)??[];
    if(!bytes){faults.push('unexpected interception '+request.url);return;}
    void b.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,responseHeaders:[{name:'Content-Type',value:type}],
      body:bytes.toString('base64')}).catch(e=>faults.push(e.message));
  });
  try{
    await b.cdp('Fetch.enable',{patterns:[...bodies.keys()].map(urlPattern=>({urlPattern,requestStage:'Request'}))});
    await run({bridgeSha256:sha(bridge),expectedFont:fontPath?fontHash:null,
      font:()=>until(()=>b.js('window.r116Font'),'registered Inter face',17000),
      frame:()=>b.js('window.r116Paint||[]')});
    assert.deepEqual(faults,[]);
  }finally{
    release();
    await b.cdp('Fetch.disable');
  }
}
