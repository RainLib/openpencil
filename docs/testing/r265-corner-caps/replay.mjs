// Real CanvasKit document and independent Chromium rendering of File SVG.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {digest,withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';
import {bootStatus,nodes,point} from '../web-bundled-library/browser.mjs';

const [pkgArg,serverArg,nativeArg,outArg,mode]=process.argv.slice(2);
assert(pkgArg&&serverArg&&nativeArg&&outArg&&(!mode||mode==='--svg-only'),
  'node replay.mjs BUNDLE WEB_SERVER NATIVE_CAPTURE OUTPUT [--svg-only]');
const [pkg,server,native,out]=[pkgArg,serverArg,nativeArg,outArg].map(p=>resolve(p));
const here=dirname(fileURLToPath(import.meta.url));
const spec=JSON.parse(await readFile(join(here,'reference.json'),'utf8'));
const [cw,ch]=spec.crop, dpr=spec.dpr;
const size=[1440,960];
const cyan=[7,147,127], violet=[111,51,188], ink=[100,25,230];
const landmark1={type:'rectangle',id:'landmark-1',x:125,y:9,width:8,height:8,fill:'#07937f'};
const landmark2={type:'rectangle',id:'landmark-2',x:540,y:416,width:8,height:8,fill:'#6f33bc'};
const cases=await Promise.all(spec.cases.map(async(c,i)=>{
  const data=await readFile(join(here,'reference',c.id+'.png'));
  assert.equal(digest(data),c.sha256);
  const png=screenPng(data.toString('base64'));
  assert.deepEqual([png.width,png.height],[cw*dpr,ch*dpr]);
  const x=125+(i%6)*76,y=36+Math.floor(i/6)*62;
  return {...c,png,x,y};
}));
const receipt={dpr,viewport:size,svg:{},web:{}};
await mkdir(out,{recursive:true});

const matches=(a,color,tol)=>color.every((v,i)=>Math.abs(a[i]-v)<=tol);
function compare(c,image,[x,y]) {
  const r={added:0,missing:0,pen:0};
  for(let j=0;j<c.png.height;j++)for(let i=0;i<c.png.width;i++) {
    const a=matches(image.pixel(x+i,y+j),ink,3);
    const b=matches(c.png.pixel(i,j),ink,3);
    r.added+=Number(a&&!b); r.missing+=Number(b&&!a); r.pen+=Number(b);
  }
  assert.equal(r.pen,c.penPixels,c.id);
  return r;
}
function exact(results,id,r) {
  results[id]=r;
  assert.equal(r.added+r.missing,0,id+' '+JSON.stringify(r));
}

function landmark(image,color) {
  let x=Infinity,y=Infinity,count=0;
  for(let j=54*dpr;j<image.height-35*dpr;j++)for(let i=16*dpr;i<image.width-16*dpr;i++) {
    if(!matches(image.pixel(i,j),color,1))continue;
    x=Math.min(x,i); y=Math.min(y,j); count++;
  }
  return count>=100?[x,y]:null;
}
async function canvas(b,name) {
  await b.stable();
  const encoded=await b.shot();
  const image=screenPng(encoded);
  const a=landmark(image,cyan), z=landmark(image,violet);
  if(!a||!z)return null;
  const origin=a.map((v,i)=>v-[landmark1.x,landmark1.y][i]*dpr);
  assert.deepEqual(z.map((v,i)=>v-origin[i]),[landmark2.x*dpr,landmark2.y*dpr],'actual 100% canvas');
  await writeFile(join(out,name+'.png'),Buffer.from(encoded,'base64'));
  return {image,origin};
}
const crop=(shot,c)=>shot.origin.map((v,i)=>v+([c.x,c.y][i]-10)*dpr);
const screenPoint=(origin,x,y)=>[origin[0]/dpr+x,origin[1]/dpr+y];
const stroke=c=>({thickness:c.weight,align:c.position,cap:c.cap,join:c.join,dashPattern:c.dash,
  fill:[{type:'solid',color:'#6419e6'}]});
const document={
  version:'1.1',
  children:[landmark1,landmark2,...cases.map(c=>({
    type:'path',id:c.id,name:c.id,x:c.x,y:c.y,width:spec.shapeSize[0],height:spec.shapeSize[1],
    d:spec.shapes[c.shape],stroke:stroke(c),
  }))],
};
const readRoute=async(base,route)=>{
  const r=await fetch(base+'/api/mcp/'+route,{signal:AbortSignal.timeout(7000)});
  assert.equal(r.status,200);
  return r.json();
};
async function field(b,label) {
  for(let i=0;i<4;i++){
    await b.stable();
    const item=(await nodes(b)).find(n=>n.label===label&&n.box&&n.box[1]>=55&&n.box[3]<size[1]-12);
    if(item)return item;
    if(i<3)await b.cdp('Input.dispatchMouseEvent',{
      type:'mouseWheel',x:size[0]-92,y:size[1]-117,deltaX:0,deltaY:233,
    });
  }
  throw Error('Missing inspector field '+label);
}

try {
  if(!mode){
    receipt.editorHash=digest(await readFile(join(pkg,'op_host_web_bg.wasm')));
    await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
      const served=await fetch(base+'/pkg/op_host_web_bg.wasm',{signal:AbortSignal.timeout(7000)});
      assert.equal(digest(Buffer.from(await served.arrayBuffer())),receipt.editorHash);
      const gate=await guardNetwork(b,url=>url.origin===base);
      await b.size(...size,dpr);
      await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
      await until(()=>bootStatus(b).then(x=>x==='ok'),'CanvasKit editor mounted',22000);
      await until(()=>b.events.some(e=>e.method==='Network.responseReceived'&&
        e.params.response.url.startsWith(base+'/api/mcp/document')&&e.params.response.status===200),
      'editor loaded the file-bound stroke grid',12000);
      const snapshot=await until(()=>canvas(b,'corner-cases-editor'),'live witness grid');
      for(const c of cases)exact(receipt.web,c.id,compare(c,snapshot.image,crop(snapshot,c)));
      const original=cases.find(c=>c.id==='rectangle-miter-square-13-8');
      const changed=cases.find(c=>c.id==='rectangle-miter-square-12-11');
      await b.click(screenPoint(snapshot.origin,original.x+6,original.y-2));
      await until(async()=>JSON.stringify(await readRoute(base,'selection')).includes(JSON.stringify(original.id)),
        'select a real outside stroke');
      async function readStroke(){
        const {document}=await readRoute(base,'document');
        return (document.pages?.[0]?.children??document.children).find(n=>n.id===original.id).stroke;
      }
      for(const [k,label,value] of [[0,'Dash',12],[1,'Gap',11]]){
        await b.click(point(await field(b,label)));
        await until(()=>b.js("document.activeElement.id === 'op-ime-input'"),label+' receives native input');
        await b.key('a','KeyA',2);
        await b.cdp('Input.insertText',{text:String(value)});
        await b.key('Enter');
        await until(async()=>(await readStroke()).dashPattern[k]===value,'commit '+label);
      }
      await b.click(screenPoint(snapshot.origin,154,449));
      const revised=await until(()=>canvas(b,'corner-cases-edited'),'edited witness grid');
      exact(receipt.web,'trusted-corner-swap',compare(changed,revised.image,crop(revised,original)));
      await b.key('z','KeyZ',2);
      await until(async()=>(await readStroke()).dashPattern[1]===8,'one undo restores Gap');
      await b.key('z','KeyZ',2);
      await until(async()=>(await readStroke()).dashPattern[0]===13,'second undo restores Dash');
      // History restores the edited selection. Compare paint without its
      // selection outline on top, as in the Pen captures.
      await b.click(screenPoint(snapshot.origin,154,449));
      await until(async()=>!JSON.stringify(await readRoute(base,'selection')).includes(JSON.stringify(original.id)),
        'clear the selection restored by Undo');
      const restored=await until(()=>canvas(b,'corner-cases-undo'),'restored witness grid');
      exact(receipt.web,'trusted-undo',compare(original,restored.image,crop(restored,original)));
      const network=gate.result();
      receipt.network={admitted:network.delivered.length,blocked:network.blocked.length};
    }),async project=>{
      const file=join(project,'corners.op');
      await writeFile(file,JSON.stringify(document));
      return {file};
    });
  }
  await withChrome(async b=>{
    await b.cdp('Network.setBlockedURLs',{urls:['http://*/*','https://*/*','ws://*/*','wss://*/*']});
    for(const c of cases){
      const source=await readFile(join(native,c.id+'.svg'),'utf8');
      assert(!source.includes('<image'));
      const view=source.match(/viewBox="([^"]+)"/)[1].split(' ').map(Number);
      await b.size(Math.ceil(view[2]),Math.ceil(view[3]),dpr);
      const html='<meta charset="utf-8"><style>body{margin:0;background:#18181b}svg{display:block}</style>'+source;
      await b.cdp('Page.navigate',{url:'data:text/html;base64,'+Buffer.from(html).toString('base64')});
      await until(()=>b.js('Boolean(document.querySelector("svg"))'),'File SVG '+c.id);
      await b.stable();
      const encoded=await b.shot();
      const r=compare(c,screenPng(encoded),view.slice(0,2).map(v=>-v*dpr));
      await writeFile(join(out,c.id+'-svg.png'),Buffer.from(encoded,'base64'));
      exact(receipt.svg,c.id,r);
    }
  });
} finally {
  await writeFile(join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}
console.log(JSON.stringify({hash:receipt.editorHash,web:Object.keys(receipt.web).length,svg:Object.keys(receipt.svg).length}));
