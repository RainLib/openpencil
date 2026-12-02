#!/usr/bin/env node
// Real CanvasKit Inspector input, in a copied file with a blank A->B action.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {withPaintProbe} from '../r116-fractional-inspector/paint-probe.mjs';
import {playRoundTrip} from './play.mjs';

const [inputPackage,output,mode='verify']=process.argv.slice(2);
assert(inputPackage&&output&&['baseline','verify','overflow','control'].includes(mode),
  'Usage: node openpencil.mjs PACKAGE OUTPUT [baseline|verify|overflow|control]');
const overflow=mode==='overflow';
const size=overflow?[1120,760,2]:[1298,1029,2];
const pkg=resolve(inputPackage),out=resolve(output);
await mkdir(out,{recursive:true});
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const binary=join(pkg,'op_host_web_bg.wasm');
const digest=hash(await readFile(binary));
const original=new URL('../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op',import.meta.url);
const originalBytes=await readFile(original);
const working=JSON.parse(originalBytes);
const hotspot=doc=>doc.pages[0].children[0].children.find(n=>n.id==='go-b');
const action=doc=>hotspot(doc).events?.onTap?.[0]?.push;
const route=node=>{
  const push=node.events?.onTap?.[0]?.push;
  return (typeof push==='string'?push:push?.path)?.replace(/^['"]|['"]$/g,'');
};
assert.equal(route(hotspot(working)),'/b');
if(mode!=='control')delete hotspot(working).events;
if(overflow) working.pages.splice(1,0,...Array.from({length:44},(_,i)=>{
  const n=String(i+1).padStart(2,'0');
  return {id:'page-'+n,name:'Screen '+n,children:[
    {id:'frame-'+n,type:'frame',screen:'/route-'+n,width:320,height:480},
  ]};
}));
const fixture=join(out,mode==='control'?'prewired.op':'unwired.op');
await writeFile(fixture,JSON.stringify(working,null,2)+'\n');
const result={mode,size,wasmSha256:digest,originalFixtureSha256:hash(originalBytes),steps:{}};
const store=()=>writeFile(join(out,'product.json'),JSON.stringify(result,null,2)+'\n');
const midpoint=({box:[l,t,r,b]})=>[(l+r)/2,(t+b)/2];
const scratch=base=>assert(!['4310','4311','4312'].includes(new URL(base).port));
const savedCopy=join(out,'saved.op');

const doc=async base=> (await get(base,'/api/mcp/document')).document;
const ui=b=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
  id:e.dataset.opA11yId,box:e.dataset.opBounds?.split(',').map(Number),label:e.getAttribute('aria-label'),
  role:e.getAttribute('role'),selected:e.getAttribute('aria-selected')
}))`);
const lookup=(b,predicate,tag)=>until(async()=> (await ui(b)).find(predicate),tag,18000);
const toolbar=b=>async label=>midpoint(await lookup(b,e=>e.role==='button'&&e.label===label,label));
const open=async (base,b)=>{
  scratch(base);
  await b.size(...size);
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','*/api/ai/*','*/api/image/*']});
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(()=>{
    window.r119Events=[];
    for(const kind of ['pointerdown','wheel','keydown','beforeinput'])addEventListener(kind,e=>{
      if(e.isTrusted)r119Events.push({kind,key:e.key??null,data:e.data??null,
        xy:e.clientX?[e.clientX,e.clientY]:null,deltaY:e.deltaY??null});
    },true);
  })()`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
};
const play=async (base,b,file,prefix='')=>{
  await lookup(b,e=>e.role==='treeitem'&&e.label==='Go to B','browser loaded the prototype');
  const before=await doc(base);
  const sha=hash(await readFile(file));
  return playRoundTrip(b,{control:toolbar(b),dpr:size[2],out,prefix,verifyUnchanged:async()=>{
    assert.deepEqual(await doc(base),before,'Play must not modify the document');
    assert.equal(hash(await readFile(file)),sha,'Play must not write the file');
  }});
};

if(mode==='control') await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  await open(base,b);
  result.steps.play=await play(base,b,file);
  result.trusted=await b.js('r119Events');
}),fixture);
else await withDaemon(pkg,false,(base,file)=>withChrome(async b=>withPaintProbe(b,base,pkg,null,async paint=>{
  await open(base,b);
  const layer=r=>r.role==='treeitem'&&r.label==='Go to B';
  const observeRoute=async()=>route(hotspot(await doc(base)));
  const screenshot=async name=>{
    await b.stable();
    await writeFile(join(out,name+'.png'),Buffer.from(await b.shot(),'base64'));
  };
  const text=async()=> (await paint.frame()).filter(([, ,x,y])=>x>size[0]-300&&y>48&&y<size[1]-12);
  const paintAt=async (label,where=()=>true)=>until(async()=> (await text()).find(row=>
    (typeof label==='string'?row[0].trim()===label:label.test(row[0].trim()))&&where(row)),
    'visible label '+label,8500).catch(async e=>{
    throw Error(e.message+' '+JSON.stringify((await text()).map(row=>row[0]).slice(0,90)),{cause:e});
  });
  const clickPaint=async(label,where)=>{
    const [, ,x,y]=await paintAt(label,where);
    await b.click([x+4,y-4]);await b.stable();
  };
  await b.click(midpoint(await lookup(b,layer,'visible hotspot layer')));
  await lookup(b,r=>layer(r)&&r.selected==='true','hotspot selected by real pointer');
  assert.equal(hotspot(await doc(base)).events,undefined,'the source action really was absent');
  await clickPaint('Context');
  await clickPaint('Motion & Interactions');
  await clickPaint('+ Add interaction');
  await clickPaint(/^On tap$/i);
  const expected=mode==='baseline'?'/':overflow?'/route-01':'/b';
  assert.equal(await until(observeRoute,'persisted new tap action'),expected);
  result.steps.defaultRoute=expected;
  const label=r=>r[3]<840&&r[4]>=10;
  await clickPaint(expected,label);
  await paintAt(new RegExp('^✓\\s+'+expected+'$'));
  const labels=async()=> (await text()).map(row=>row[0]).filter(s=>/^\s*(?:✓\s+)?\/(?:b|route-\d{2})?$/.test(s));
  const options=await labels();
  result.steps.picker=options;
  await screenshot('route-picker');
  if(mode==='baseline'){
    assert(options.includes('✓ /'));
    assert(!options.some(s=>s.trim().endsWith('/b')),'the old picker omits the destination on page B');
    result.trusted=await b.js('r119Events');
    await store();
    return;
  }
  if(overflow){
    assert.equal(working.pages.length,46);
    assert(!options.some(s=>s.trim()==='/route-44'||s.trim()==='/b'));
    const [, ,x,y]=await paintAt('✓ /route-01');
    const bodyY=(await paintAt('/route-01'))[3];
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:x+12,y:y-4,deltaX:0,deltaY:2100});
    await paintAt('/b',row=>row[0]!=='/b');
    assert.equal((await paintAt('/route-01'))[3],bodyY,'the inspector under the popup did not scroll');
    result.steps.pickerAtEnd=await labels();
    await screenshot('route-picker-bottom');
    await clickPaint('/b',row=>row[0]!=='/b');
    await until(async()=> (await observeRoute())==='/b','select the last route');
    result.steps.selectedRoute='/b';
    await clickPaint('/b',label);
    await paintAt('/route-02',row=>row[0]!=='/route-02');
    assert(!(await labels()).some(s=>s.trim()==='/route-44'),'reopening starts at the top');
    result.steps.pickerResets=true;
    await b.key('Escape');
    result.trusted=await b.js('r119Events');
    assert(result.trusted.some(e=>e.kind==='wheel'&&e.deltaY>0));
    await store();
    return;
  }
  assert(options.some(s=>s.trim().endsWith('/b')));
  await clickPaint('/',row=>row[0]!=='/');
  await until(async()=> (await observeRoute())==='/', 'explicitly choose the local screen');
  await clickPaint('/',label);
  await clickPaint('/b',row=>row[0]!=='/b');
  await until(async()=> (await observeRoute())==='/b','explicitly choose the cross-page route');
  result.steps.chosenRoute='/b';
  await b.key('z','KeyZ',2);
  await until(async()=> (await observeRoute())==='/','one Undo restores the local target');
  result.steps.undoRoute='/';
  await b.key('Z','KeyZ',10);
  await until(async()=> (await observeRoute())==='/b','one Redo restores the cross-page target');
  result.steps.redoRoute='/b';

  await clickPaint('Transition · Default');
  await clickPaint('Fade');
  await until(async()=>{
    const value=action(await doc(base))?.transition;
    return value?.kind==='fade'&&value;
  },'persisted fade transition');
  const transitionY=(await paintAt('Transition · Fade'))[3];
  await clickPaint('ms',row=>row[3]-transitionY>=24&&row[3]-transitionY<=48);
  await b.key('a','KeyA',2);
  await b.cdp('Input.insertText',{text:'800'});
  await b.key('Enter');
  await until(async()=> action(await doc(base))?.transition?.durationMs===800,'persisted 800 ms duration');
  result.steps.transition={kind:'fade',durationMs:800};
  await store();
  result.steps.play=await play(base,b,file);

  const since=b.events.length;
  await b.click(midpoint(await lookup(b,e=>e.id==='43540','File menu')));
  await b.click(midpoint(await lookup(b,e=>e.role==='menuitem'&&e.label==='Save','Save')));
  const response=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
    new URL(e.params.response.url).pathname==='/api/file/save'),'Save response');
  assert.equal(response.params.response.status,200);
  const bytes=await readFile(file);
  const authored=JSON.parse(bytes);
  assert.equal(route(hotspot(authored)),'/b');
  assert.equal(action(authored).transition.kind,'fade');
  assert.equal(action(authored).transition.durationMs,800);
  await writeFile(savedCopy,bytes);
  result.saved={status:200,sha256:hash(bytes),route:'/b'};
  result.trusted=await b.js('r119Events');
  await store();
})),fixture);

if(mode==='verify')await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  await open(base,b);
  const document=await doc(base);
  assert.equal(route(hotspot(document)),'/b');
  assert.equal(action(document).transition.durationMs,800);
  result.steps.reopenedPlay=await play(base,b,file,'reopened-');
  result.reopened='/b';
}),savedCopy);
assert.equal(hash(await readFile(binary)),digest);
assert.equal(hash(await readFile(original)),result.originalFixtureSha256);
await store();
console.log(JSON.stringify({mode,digest,steps:result.steps,saved:result.saved,reopened:result.reopened}));
