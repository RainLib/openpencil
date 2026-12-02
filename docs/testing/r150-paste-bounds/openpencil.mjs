// Isolated Web acceptance and R147 guard control with a supplied prebuilt bundle.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,realpath,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork,localBoot} from '../r118-model-picker/network.mjs';

const [outArg,bundleArg,daemonArg,mode='candidate']=process.argv.slice(2);
assert(outArg&&bundleArg&&daemonArg&&['candidate','baseline'].includes(mode),
  'Usage: node openpencil.mjs NEW_OUT PACKAGE WEB_SERVER [candidate|baseline]');
const out=resolve(outArg), bundle=await realpath(bundleArg), daemon=await realpath(daemonArg);
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const wasm=sha(await readFile(join(bundle,'op_host_web_bg.wasm')));
const file=join(out,'scratch.op');
const nodes=[
  {type:'text',id:'note',name:'R150 note',x:67,y:-92,content:'R150 gj',fontSize:16,fill:'#FFFFFF'},
  {type:'frame',id:'board',name:'R150 board',x:145,y:20,width:70,height:65,layout:'none',
    children:[{type:'rectangle',id:'child',x:12,y:10,width:20,height:10,fill:'#CCCCCC'}]},
  {type:'rectangle',id:'turn',name:'R150 turn',x:61,y:142,width:58,height:41,rotation:30,fill:'#CCCCCC'},
];
await writeFile(file,JSON.stringify({version:'1.1',children:[],pages:[
  {id:'r150-page',name:'R150 scratch',backgroundColor:'#18181B',children:nodes},
]}));
const report={mode,wasm,daemon:sha(await readFile(daemon)),lanes:{}};
const roots=doc=>doc.pages[0].children;
const center=([x,y,w,h])=>[Math.round(x+w/2),Math.round(y+h/2)];
const close=(actual,expected)=>assert(Math.abs(actual-expected)<0.51,`${actual} vs ${expected}`);

function localClipboardFence(){
  const calls=window.r150Clipboard=[];
  Object.defineProperty(navigator,'clipboard',{value:{
    async read(){calls.push('read');return [];}, async readText(){calls.push('readText');return '';},
    async write(){calls.push('write');}, async writeText(){calls.push('writeText');},
  }});
  for(const name of ['copy','cut','paste'])addEventListener(name,e=>{
    if(e.isTrusted){calls.push(name); e.preventDefault();e.stopImmediatePropagation();}
  },true);
}

function semantics(){
  return [...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),box:[x,y,r-x,b-y]};
  });
}

function marker(shot,start,end,node){
  const img=screenPng(shot);
  const rgb=img.pixel(start[0]+end[0],start[1]+end[1]);
  let l=img.width,t=img.height,r=0,b=0;
  for(let y=2*start[1]-6;y<2*end[1]+6;y++)for(let x=2*start[0]-6;x<2*end[0]+6;x++){
    if(!img.pixel(x,y).every((v,i)=>v===rgb[i]))continue;
    l=Math.min(l,x);t=Math.min(t,y);r=Math.max(r,x+1);b=Math.max(b,y+1);
  }
  assert.deepEqual([(r-l)/2,(b-t)/2],[node.width,node.height],'unclipped 100% ruler pixel dimensions');
  return [l/2-node.x,t/2-node.y];
}

function layoutMin(n){
  if(!n.rotation)return [n.x,n.y];
  const a=n.rotation*Math.PI/180,c=Math.abs(Math.cos(a)),s=Math.abs(Math.sin(a));
  return [n.x+(n.width-n.width*c-n.height*s)/2,n.y+(n.height-n.width*s-n.height*c)/2];
}

async function replay(b,base,width,height,receipt){
  const local=localBoot(base);
  const gate=await guardNetwork(b,(u,m)=>local(u,m)||u.origin===base&&m==='POST'&&u.pathname==='/api/mcp/document');
  const read=()=>b.js('('+semantics+')()');
  const lookup=async key=>(await read()).find(n=>n.id===key||n.name===key);
  const find=key=>until(()=>lookup(key),String(key),7500);
  const click=async key=>b.click(center((await find(key)).box));
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const settle=async()=>{await b.stable();await delay(260);};
  const matches=(a,c)=>a.length===c.length&&a.every(v=>c.includes(v));
  await b.size(width,height);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+localClipboardFence+')()'});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  const module=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
  assert(module.ok&&sha(Buffer.from(await module.arrayBuffer()))===wasm);
  if((await find(4000)).box[0]===0){await click(3010);await settle();}
  if(!await lookup(1000)&&await lookup(1011)){await click(1011);await settle();}
  await find('R150 note');
  const mod=await b.js('navigator.platform.includes("Mac")')?4:2;
  if((await find(43510)).name!=='100%'){
    await b.key('0','Digit0',mod);
    await until(async()=>(await find(43510)).name==='100%','100%');
  }
  const point=width>1000?[945,625]:[662,585];
  await b.click(point);await settle();
  await b.key('r','KeyR');
  const start=width>1000?[537,192]:[478,154];
  const end=[start[0]+29,start[1]+17];
  await b.drag(start,end);
  const ruler=await until(async()=>roots(await doc()).find(n=>!nodes.some(old=>n.id===old.id)),
    'a real scratch ruler drawn on the canvas');
  await b.key('v','KeyV');
  await b.click(point);await settle();
  const paint=await b.shot();
  await writeFile(join(out,width+'-registered.png'),Buffer.from(paint,'base64'));
  const origin=marker(paint,start,end,ruler), cursor=point.map((v,i)=>v-origin[i]);
  const initial=await doc();
  receipt.origin=origin;
  receipt.point=point;
  receipt.cases={};
  for(const labels of [['note'],['board'],['turn'],['note','board','turn'],[ruler.id]]){
    for(const [i,id] of labels.entries()){
      const n=roots(initial).find(n=>n.id===id);
      // Add individual layers, not a Shift range through the Board's child.
      await b.click(center((await find(n.name??'Rectangle')).box),{modifiers:i===0?0:mod});
    }
    const sourceOrder=await until(async()=>{
      const ids=await selected();
      return matches(ids,labels)&&ids;
    },'document Copy source selection '+labels.join(','));
    const copy=sourceOrder.map(id=>roots(initial).find(n=>n.id===id));
    await b.key('c','KeyC',mod);
    await b.click(point);await until(async()=>!(await selected()).length,'blank point');
    await b.click(point,{button:'right'});
    await settle();
    const paste=await find('Paste here');
    await b.click(center(paste.box));
    await until(async()=>!await lookup(71003),'menu dismissed');
    if(mode==='baseline'&&labels[0]!==ruler.id){
      assert.deepEqual(await doc(),initial,'R147 declines a mixed or non-Rectangle root payload');
      receipt.cases[labels.join(',')]={declined:true};
      continue;
    }
    const min=copy.reduce((a,n)=>layoutMin(n).map((v,i)=>Math.min(a[i],v)),[Infinity,Infinity]);
    const result=await until(async()=>{
      const next=roots(await doc());
      return next.length===roots(initial).length+copy.length&&next;
    },'new roots');
    const clones=result.slice(0,copy.length);
    assert.deepEqual(result.slice(copy.length),roots(initial));
    for(const [i,n] of clones.entries()){
      const old=copy[copy.length-1-i];
      const clean=({id,x,y,children,...body})=>body;
      assert.deepEqual(clean(n),clean(old));
      assert.notEqual(n.id,old.id);
      close(n.x,old.x+cursor[0]-min[0]);
      close(n.y,old.y+cursor[1]-min[1]);
      if(old.children) {
        const [child]=n.children;
        assert.equal(n.children.length,1);
        assert.notEqual(child.id,old.children[0].id);
        assert.deepEqual({...child,id:old.children[0].id},old.children[0]);
      }
    }
    await until(async()=>matches(await selected(),clones.map(n=>n.id)),'fresh root selection');
    await b.key('z','KeyZ',mod);
    await until(async()=>JSON.stringify(await doc())===JSON.stringify(initial),'one Undo');
    receipt.cases[labels[0]===ruler.id?'rectangle-control':labels.join(',')]={
      poses:clones.map(n=>[n.type,n.x,n.y]),undo:true,
    };
  }
  assert.deepEqual(await b.js('r150Clipboard'),[],'document Copy and Paste here never read the OS clipboard');
  assert(gate.result().delivered.every(e=>e[1]===base));
}

try{
  for(const [w,h] of [[1298,1029],[760,760]]){
    const r=report.lanes[w]={view:[w,h,2]};
    await withDaemon(bundle,false,base=>withChrome(b=>replay(b,base,w,h,r)),file);
    console.log(mode,w,'passed');
  }
}catch(error){report.failure=error.message;throw error;}
finally{await writeFile(join(out,'web-'+mode+'.json'),JSON.stringify(report,null,2)+'\n');}
