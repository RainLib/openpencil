// Real Stroke +, row edits, history and saved File paint parity.
import assert from 'node:assert/strict';
import {copyFile,mkdir,readFile,writeFile} from 'node:fs/promises';
import {dirname,join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {digest,withManagedProject} from '../pen-effect-web/authored-cut/with-project.mjs';
import {bootStatus,byId,byLabel,nodes,point} from '../web-bundled-library/browser.mjs';

const [pkgArg,serverArg,outputArg,viewport='1100x760']=process.argv.slice(2);
assert(pkgArg&&serverArg&&outputArg&&/^\d+x\d+$/.test(viewport),
  'node replay.mjs BUNDLE WEB_SERVER OUTPUT [WIDTHxHEIGHT]');
const [pkg,server,output]=[pkgArg,serverArg,outputArg].map(x=>resolve(x));
const here=dirname(fileURLToPath(import.meta.url));
const width=Number(viewport.split('x')[0]),height=Number(viewport.split('x')[1]),dpr=2;
const editorHash=digest(await readFile(join(pkg,'op_host_web_bg.wasm')));
const receipt={editorHash,viewport:[width,height],dpr,masks:{},controls:{}};
await mkdir(output,{recursive:true});

const id='painted-path';
const start={type:'rectangle',id:'start',x:125,y:18,width:8,height:8,fill:'#07937f'};
const end={type:'rectangle',id:'end',x:290,y:166,width:8,height:8,fill:'#6f33bc'};
const item={type:'path',id,name:'Closed stroke',x:151,y:60,width:45,height:29,d:'M0 0H45V29H0Z',
  stroke:{align:'center',thickness:4,join:'miter',cap:'none',fill:[{type:'solid',color:'#6419e6'}]}};
const seed={version:'1.1',children:[start,item,end]};
const stages={
  'before-plus':[100,25,230],'after-plus':[80,20,184],'added-color':[89,65,215],
  'undo-color':[80,20,184],'undo-plus':[100,25,230],
};
const assets=Object.fromEntries(await Promise.all(Object.keys(stages).map(async key=>[key,
  screenPng((await readFile(join(here,'reference',key+'.png'))).toString('base64'))])));
const color=(pixel,c,tol=3)=>c.every((n,j)=>Math.abs(n-pixel[j])<=tol);
const rows=stroke=>stroke.fill.map(p=>[p.color.toLowerCase(),p.opacity??1]);
const normal=[['#6419e6',1]], black=[['#000000',0.2],...normal], green=[['#2fe39c',0.2],...normal];
const rect=({box:[a,b,c,d]})=>[a,b,c-a,d-b];

async function pull(base,path) {
  const response=await fetch(base+'/api/mcp/'+path,{signal:AbortSignal.timeout(6000)});
  assert.equal(response.status,200);
  return response.json();
}
async function stroke(base) {
  const {document}=await pull(base,'document');
  return (document.pages?.[0]?.children??document.children).find(n=>n.id===id).stroke;
}
const same=(x,y)=>JSON.stringify(x)===JSON.stringify(y);
const geometry=({fill,...shape})=>shape;
async function mount(b,base){
  const response=await fetch(base+'/pkg/op_host_web_bg.wasm',{signal:AbortSignal.timeout(6500)});
  assert.equal(digest(Buffer.from(await response.arrayBuffer())),editorHash);
  const gate=await guardNetwork(b,url=>url.origin===base);
  await b.size(width,height,dpr);
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  await until(()=>bootStatus(b).then(s=>s==='ok'),'CanvasKit stroke editor',22000);
  await until(()=>b.events.some(e=>e.method==='Network.responseReceived'
    &&e.params.response.url.startsWith(base+'/api/mcp/document')&&e.params.response.status===200),
  'the browser loaded the actual file',12000);
  return gate;
}
function find(image,ink){
  let ax=Infinity,ay=Infinity,n=0;
  for(let y=54*dpr;y<image.height-40*dpr;y++)for(let x=16*dpr;x<image.width-16*dpr;x++){
    if(!color(image.pixel(x,y),ink,1))continue;
    ax=Math.min(ax,x);ay=Math.min(ay,y);n++;
  }
  return n>=100?[ax,ay]:null;
}
async function canvas(b){
  await b.stable();
  const encoded=await b.shot(),image=screenPng(encoded);
  const a=find(image,[7,147,127]), z=find(image,[111,51,188]);
  if(!a||!z)return null;
  const origin=a.map((v,i)=>v-[start.x,start.y][i]*dpr);
  assert.deepEqual(z.map((v,i)=>v-origin[i]),[end.x*dpr,end.y*dpr],'actual 100% canvas');
  return {image,origin,encoded};
}
async function measure(b,name,reference){
  const {image,origin,encoded}=await until(()=>canvas(b),'visible paint and both landmark boxes');
  await writeFile(join(output,name+'.png'),Buffer.from(encoded,'base64'));
  const gold=assets[reference], ink=stages[reference], offset=origin.map((v,i)=>v+([item.x,item.y][i]-10)*dpr);
  let pixels=0,extra=0,missing=0;
  for(let y=0;y<gold.height;y++)for(let x=0;x<gold.width;x++){
    const hit=color(gold.pixel(x,y),ink), drawn=color(image.pixel(offset[0]+x,offset[1]+y),ink);
    extra+=Number(drawn&&!hit);missing+=Number(hit&&!drawn);pixels+=Number(hit);
  }
  receipt.masks[name]={pixels,extra,missing};
  assert.deepEqual([pixels,extra,missing],[2368,0,0],name);
  return origin;
}
async function control(b,name){
  for(let i=0;i<4;i++){
    await b.stable();
    const c=(await nodes(b)).find(n=>n.label===name&&n.box&&n.box[1]>=56&&n.box[3]<height-12);
    if(c)return c;
    if(i<3)await b.cdp('Input.dispatchMouseEvent',{
      type:'mouseWheel',x:width-82,y:height-100,deltaX:0,deltaY:190,
    });
  }
  throw Error('Expected visible '+name);
}
async function input(b,label,value){
  await b.click(point(await control(b,label)));
  await until(()=>b.js("document.activeElement.id==='op-ime-input'"),label+' receives native text input');
  await b.key('a','KeyA',2);
  await b.cdp('Input.insertText',{text:String(value)});
  await b.key('Enter');
}
async function editableRows(b) {
  const labels=['Stroke color 1','Stroke opacity 1','Stroke color 2','Stroke opacity 2'];
  const result={};
  for(const name of labels)result[name]=rect(await control(b,name));
  assert.equal(result['Stroke color 2'][1]-result['Stroke color 1'][1],28,'Pen two-row pitch');
  assert(labels.every(label=>result[label][3]===24),'one consistent field height');
  const controls=await nodes(b);
  for(const label of ['Position','Weight','Join','Cap','Style']){
    assert.equal(controls.filter(n=>n.label===label || n.label?.startsWith(label+',') ||
      n.label?.startsWith(label+':')).length,1,'one geometry group '+label);
  }
  return result;
}

try {
  const saved=await withManagedProject(server,pkg,({base,file})=>withChrome(async b=>{
    const gate=await mount(b,base);
    const original=geometry(await stroke(base));
    const waitRows=async(expected,label)=>until(async()=>{
      const s=await stroke(base);
      if(!same(rows(s),expected))return false;
      assert.deepEqual(geometry(s),original,'paint edits must not change the geometry');
      return true;
    },label);
    const origin=await measure(b,'before-plus','before-plus');
    const click=(x,y)=>b.click([origin[0]/dpr+x,origin[1]/dpr+y]);
    const select=async()=>{
      await click(item.x+15,item.y);
      await until(async()=>JSON.stringify(await pull(base,'selection')).includes(JSON.stringify(id)),
        'selected the actual closed Path');
    };
    const clear=()=>click(240,120);
    const undo=async(expected,label)=>{
      await clear();
      await b.key('z','KeyZ',2);
      await waitRows(expected,label);
      await clear();
      await until(async()=>!JSON.stringify(await pull(base,'selection')).includes(JSON.stringify(id)),
        'clear the selection restored by Undo');
    };

    await select();
    await b.click(point(await control(b,'Add stroke paint')));
    await waitRows(black,'Plus stacks the black 20 percent top paint');
    receipt.controls.plus=await editableRows(b);
    await writeFile(join(output,'stack-inspector.png'),Buffer.from(await b.shot(),'base64'));
    await clear(); await measure(b,'after-plus','after-plus');
    await select();
    await input(b,'Stroke color 1','2FE39C');
    await waitRows(green,'indexed hex edit keeps the original lower paint');
    await clear(); await measure(b,'added-color','added-color');
    await undo(black,'one undo restores the new black paint');
    await measure(b,'undo-color','undo-color');
    await undo(normal,'one undo restores the single original stroke');
    await measure(b,'undo-plus','undo-plus');
    await b.key('z','KeyZ',10);await waitRows(black,'Redo restores both paints');
    await b.key('z','KeyZ',10);await waitRows(green,'Redo restores the indexed colour');

    await select(); await input(b,'Stroke opacity 1',50);
    await waitRows([['#2fe39c',0.5],...normal],'indexed opacity changes one paint');
    await undo(green,'undo restores only that opacity');
    await select();await b.click(point(await control(b,'Hide stroke paint 1')));
    await waitRows([['#2fe39c00',0.2],...normal],'indexed eye hides only that paint');
    await clear();await measure(b,'hidden-top','before-plus');
    await undo(green,'undo restores the hidden paint');
    await select();await b.click(point(await control(b,'Remove stroke paint 1')));
    await waitRows(normal,'remove only the top paint, not the stroke');
    await undo(green,'undo restores the removed paint');

    await b.click(point(await byId(b,43540)));
    const since=b.events.length;
    await b.click(point(await byLabel(b,'Save','menuitem')));
    const posted=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'
      &&e.params.response.url.startsWith(base+'/api/file/save')),'bound File Save');
    assert.equal(posted.params.response.status,200);
    const dest=join(output,'saved.op');
    await copyFile(file,dest);
    const doc=JSON.parse(await readFile(dest,'utf8'));
    const saved=(doc.pages?.[0]?.children??doc.children).find(n=>n.id===id).stroke;
    assert.deepEqual(rows(saved),green);
    assert.deepEqual(geometry(saved),original);
    receipt.saved=true;
    const net=gate.result(); receipt.network={admitted:net.delivered.length,blocked:net.blocked.length};
    return dest;
  }),async project=>{
    const file=join(project,'stroke-stack.op');
    await writeFile(file,JSON.stringify(seed));
    return {file};
  });
  await withManagedProject(server,pkg,({base})=>withChrome(async b=>{
    const gate=await mount(b,base);
    assert.deepEqual(rows(await stroke(base)),green);
    await measure(b,'cold-reopen','added-color');
    gate.result();
    receipt.cold=true;
  }),async project=>{
    const file=join(project,'reopened-stroke-stack.op');
    await copyFile(saved,file);
    return {file};
  });
} finally {
  await writeFile(join(output,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
}
console.log(JSON.stringify(receipt));
