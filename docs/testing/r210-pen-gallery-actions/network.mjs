import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {publicPenBoot} from '../r118-model-picker/network.mjs';

export const origin='https://app.pen.dev';
const library='/goodies/shader-library/';
const blob='https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com';
export const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
// Exact entries from the shipped ASCII Echo family. Videos and all other
// images/programs are intentionally excluded. The GLSL and detail poster
// were independently verified in R196/R204.
export const assets=[
  {name:'source',origin,path:library+'assets/ascii-echo.glsl',types:['Fetch','XHR'],
    sha256:'5a2e1f9de8ffc58e5aff11dd2266ddc9810077f0ac85b6fc8e7bef15534177a8'},
  {name:'example',origin,path:library+'examples/ascii-echo.pen.json',types:['Fetch','XHR'],
    sha256:'e40233c025725046c7dae62b39797843e4ebf6fceea03c1bd754b6a2de8baace'},
  {name:'heroPoster',origin:blob,path:library+'images/b7c822417e3835c25310.webp',types:['Image'],
    sha256:'b7c822417e3835c25310b1b5c8ccc9fe2107b178fa2d54655cb71b8eb544060f'},
  {name:'detailPoster',origin:blob,path:library+'images/87e9bb52d3d9d199ddf4.webp',types:['Image'],
    sha256:'87e9bb52d3d9d199ddf44af9e31ff6293ba4b94aa8ad6e37f30abef920eb520c'},
];

export async function gated(b,reviewed=assets) {
  let phase='boot', caseName='boot';
  const allowed=[], responses=[], errors=[], pending=new Set(), responseIds=new Map(), blocked=new Map();
  const match=(u,type)=>reviewed.find(a=>a.origin===u.origin&&a.path===u.pathname&&a.types.includes(type));
  const queue=job=>{
    const tracked=job.catch(e=>{if(!e.message.includes('Invalid InterceptionId'))errors.push('CDP gate or verification failed');}).finally(()=>pending.delete(tracked));
    pending.add(tracked);
  };
  await b.cdp('Network.setBypassServiceWorker',{bypass:true});
  await b.cdp('Network.setBlockedURLs',{urls:['ws://*/*','wss://*/*']});
  b.listen('Fetch.requestPaused',({requestId,request,resourceType:type})=>{
    const u=new URL(request.url), method=request.method;
    const asset=match(u,type);
    const boot=phase==='boot'&&(publicPenBoot(u,method,type)||
      method==='GET'&&u.origin===origin&&/^\/(?:favicon\.svg|images\/pen-wordmark-(?:light|dark)\.png)$/.test(u.pathname));
    const pass=(phase==='static'&&method==='GET'&&!u.search&&asset)||
      (boot&&(!u.search||u.pathname.startsWith('/_next/static/')));
    if(pass)allowed.push({phase,case:caseName,method,origin:u.origin,path:u.pathname,type,asset:asset?.name});
    else {
      // Endpoint classes and counts only. No unknown URLs, query strings,
      // request data, headers, cookies, or raw response text enter a receipt.
      const bucket=u.origin===origin
        ?u.pathname.startsWith(library)?'other official library':u.pathname.startsWith('/api/')?'app API':'other app'
        :u.origin===blob?'other official blob':'other origin';
      const key=[method,bucket,type].join(' / ');
      blocked.set(key,(blocked.get(key)??0)+1);
    }
    queue(b.cdp(pass?'Fetch.continueRequest':'Fetch.failRequest',
      pass?{requestId}:{requestId,errorReason:'BlockedByClient'}));
  });
  b.listen('Network.responseReceived',({requestId,response,type})=>{
    const u=new URL(response.url);
    if(!['http:','https:'].includes(u.protocol))return;
    const matched=allowed.find(a=>a.origin===u.origin&&a.path===u.pathname&&a.method==='GET');
    if(!matched||(u.search&&!(matched.phase==='boot'&&u.pathname.startsWith('/_next/static/')))){errors.push('Unexpected HTTP(S) response'); return;}
    const asset=match(u,type);
    if(asset) {
      const row={case:caseName,asset:asset.name,status:response.status,mime:response.mimeType,type};
      responses.push(row);
      responseIds.set(requestId,{row,asset});
    }
  });
  let example=null;
  b.listen('Network.loadingFinished',({requestId})=>{
    const result=responseIds.get(requestId);
    if(!result||result.row.status!==200)return;
    const {row,asset}=result;
    queue((async()=>{
      const {body,base64Encoded}=await b.cdp('Network.getResponseBody',{requestId});
      const bytes=Buffer.from(body,base64Encoded?'base64':'utf8');
      row.bytes=bytes.length;row.sha256=sha(bytes);
      if(asset.sha256)assert.equal(row.sha256,asset.sha256,'reviewed public bytes drifted');
      if(asset.name==='example')example=JSON.parse(bytes.toString('utf8'));
    })());
  });
  await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
  return {
    lock(){phase='static';},
    mark(name){caseName=name;},
    example:()=>example,
    async result(){
      phase='done';
      await Promise.all(pending);
      assert.deepEqual(errors,[]);
      assert(allowed.every(x=>x.method==='GET'));
      return {bootRequests:allowed.filter(x=>x.phase==='boot').length,
        admittedStatic:allowed.filter(x=>x.phase==='static'),responses,
        blockedCounts:Object.fromEntries(blocked),serviceOrProviderResponses:0};
    }
  };
}
