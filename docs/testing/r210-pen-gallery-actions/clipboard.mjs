// Installed before navigation in the disposable Chrome profile. Never touches
// the system clipboard. Captured rich bytes remain in process/browser memory.
export function installClipboard() {
  const events=[], writes=[], clicks=[];
  let staged=null;
  const stage=i=>{staged=i;};
  const capture=async(items,operation)=>{
    const n=writes.length;
    writes.push(null);
    const data=[];
    let pos=0;
    for(const item of items) {
      const slot={};
      for(const type of item.types) {
        const blob=await item.getType(type);
        slot[type]=await blob.text();
      }
      data[pos++]=slot;
    }
    writes[n]={operation,data};
  };
  Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
    write:items=>capture(items,'write'),
    writeText:text=>capture([new ClipboardItem({'text/plain':new Blob([text],{type:'text/plain'})})],'writeText'),
    async read(){
      events.push({type:'clipboard.read'});
      return (writes[staged]?.data??[]).map(slot=>new ClipboardItem(Object.fromEntries(
        Object.entries(slot).map(([type,s])=>[type,new Blob([s],{type})]))));
    },
    async readText(){
      events.push({type:'clipboard.readText'});
      return writes[staged]?.data[0]?.['text/plain']??'';
    },
  }});
  addEventListener('paste',e=>{
    events.push({type:'paste',trusted:e.isTrusted,types:[...e.clipboardData.types]});
    // CDP's trusted paste starts with an empty system payload. Its plain event
    // is recorded, then the caller may explicitly test a sandbox-only event.
  },true);
  addEventListener('click',e=>{
    const name=e.target.closest?.('button')?.getAttribute('aria-label');
    if(name?.includes(': ASCII Echo — '))clicks.push({name,trusted:e.isTrusted,point:[e.clientX,e.clientY]});
  },true);
  window.r210Clipboard={writes,events,clicks,stage,dispatch(){
    const data=new DataTransfer();
    for(const [type,s] of Object.entries(writes[staged]?.data[0]??{}))data.setData(type,s);
    (document.activeElement??document).dispatchEvent(new ClipboardEvent('paste',{
      clipboardData:data,bubbles:true,cancelable:true,composed:true,
    }));
  }};
}

export function decode(write) {
  const data=write?.data?.[0]??{};
  const markup=data['text/html']??'';
  const attrs=[...markup.matchAll(/\b(data-[a-z0-9-]+)="([^"]*)"/gi)];
  const summaries=[];
  for(const [,name,value] of attrs) {
    let parsed;
    if(/clipboard/.test(name)&&/^[A-Za-z0-9+/=]+$/.test(value)) {
      try { parsed=JSON.parse(Buffer.from(value,'base64').toString('utf8')); } catch {}
    }
    summaries.push({name,decoded:parsed});
  }
  return {data,attributes:summaries,parsed:summaries.find(x=>x.decoded)?.decoded};
}

const shape=v=>{
  if(v===null)return null;
  if(Array.isArray(v))return {array:v.length,items:v.slice(0,3).map(shape)};
  if(typeof v!=='object')return typeof v;
  return Object.fromEntries(Object.entries(v).map(([k,val])=>[k,shape(val)]));
};
const publicText=s=>s.replace(/file:\/\/\/[^/]+\//g,'file:///<scratch-doc>/');
const safeName=s=>typeof s==='string'&&
  /^(?:[\w .—:+/#-]{0,110}|file:\/\/\/[^/]+\/shaders\/[\w-]+\.glsl)$/.test(s)
  ?publicText(s):undefined;
function safeUniforms(v) {
  if(Array.isArray(v))return v.map(safeUniforms);
  if(v&&typeof v==='object')return Object.fromEntries(Object.entries(v)
    .filter(([k])=>/^(?:u_[\w]+|[\w]+)$/.test(k)&&!/code|source|id|path/i.test(k))
    .map(([k,a])=>[k,safeUniforms(a)]));
  if(typeof v==='boolean'||typeof v==='number'||v===null)return v;
  return typeof v==='string'&&/^#[0-9a-f]{6,8}$/i.test(v)?v:safeName(v);
}
export function paint(p) {
  if(!p||typeof p!=='object')return typeof p==='string'?safeName(p):p;
  const result={keys:Object.keys(p)};
  for(const k of ['type','name','shader','shaderPath','shaderUrl','url','path','color','mode','blendMode','enabled',
    'opacity','radius','spread','blur','shadowType','offset','background','layer','amount','placement','uniforms','shaderUniforms','parameters','params']){
    if(Object.hasOwn(p,k)) {
      result[k]=['uniforms','shaderUniforms','parameters','params','offset'].includes(k)
        ?safeUniforms(p[k]):typeof p[k]==='string'?safeName(p[k]):typeof p[k]==='object'?shape(p[k]):p[k];
    }
  }
  return result;
}
export function summarizeClipboard(write) {
  const {data,attributes,parsed}=decode(write);
  return {
    operation:write?.operation,
    items:write?.data?.map(x=>Object.fromEntries(Object.entries(x).map(([type,s])=>[
      type,{bytes:Buffer.byteLength(s),empty:s.length===0},
    ]))),
    htmlEnvelope:data['text/html']===undefined?null:{
      tags:[...data['text/html'].matchAll(/<([a-z0-9-]+)(?:\s|>)/gi)].map(m=>m[1]),
      attributes:attributes.map(a=>a.name),
      innerTextEmpty:data['text/html'].replace(/<[^>]+>/g,'').trim()==='',
      payloadEncoding:parsed?'base64 of UTF-8 JSON':null,
    },
    base64JSONShape:parsed?shape(parsed):null,
    // Typed paint fields only. All IDs/code remain out of the receipt.
    decodedPaints:findPaints(parsed),
    plainTextMeaning:data['text/plain']===undefined?'absent':data['text/plain']===''?'empty':
      data['text/plain'].trimStart().startsWith('<svg')?'svg':'nonempty (contents omitted)',
  };
}
function findPaints(value) {
  const results=[];
  function visit(v,path) {
    if(!v||typeof v!=='object')return;
    if(v.type==='shader'||v.type==='solid')results.push({path,fields:paint(v)});
    for(const [k,a] of Object.entries(v))if(!/^(?:code|source|glsl|svg)$/i.test(k))visit(a,path.concat(k));
  }
  visit(value,[]);
  return results;
}
export function layer(n,depth=0) {
  if(!n||depth>8)return null;
  const r={type:safeName(n.type),name:safeName(n.name)};
  for(const k of ['width','height','x','y','rotation','opacity','visible','clip'])if(k in n)r[k]=
    typeof n[k]==='string'?safeName(n[k]):typeof n[k]!=='object'?n[k]:undefined;
  for(const k of ['fill','fills','effect','effects','stroke']) if(k in n) {
    if(Array.isArray(n[k]))r[k]=n[k].map(paint);
    else r[k]=paint(n[k]);
  }
  if(Array.isArray(n.children))r.children=n.children.map(x=>layer(x,depth+1));
  return r;
}

export function selectedNodes(write) {
  return decode(write).parsed?.remoteData?.nodes?.map(n=>layer(n))??null;
}
