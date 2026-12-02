#!/usr/bin/env node
// Build a real cross-page Play flow from frames with no route metadata.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {withPaintProbe} from '../r116-fractional-inspector/paint-probe.mjs';
import {playRoundTrip} from '../r119-cross-page-prototype/play.mjs';

const [inputPackage,output,mode='verify']=process.argv.slice(2);
assert(inputPackage&&output&&['baseline','verify'].includes(mode),
  'Usage: node browser.mjs PACKAGE OUTPUT [baseline|verify]');
const pkg=resolve(inputPackage),out=resolve(output),size=[1298,1029,2];
await mkdir(out,{recursive:true});
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');
const binary=join(pkg,'op_host_web_bg.wasm');
const original=new URL('../../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op',import.meta.url);
const sha=hash(await readFile(original)), digest=hash(await readFile(binary));
const bare=JSON.parse(await readFile(original));
const frame=(doc,page)=>doc.pages[page].children[0];
const hot=(doc,page)=>frame(doc,page).children.find(n=>n.id===(page===0?'go-b':'back-a'));
for(const page of [0,1]){
  delete frame(bare,page).screen;
  delete hot(bare,page).events;
}
const fixture=join(out,'bare.op');
await writeFile(fixture,JSON.stringify(bare,null,2)+'\n');
const receipt={mode,wasmSha256:digest,fixtureSha256:sha,size,steps:{}};
const saveReceipt=()=>writeFile(join(out,'product.json'),JSON.stringify(receipt,null,2)+'\n');
const doc=async base=>(await get(base,'/api/mcp/document')).document;
const observed=base=>({doc:()=>doc(base),route:async page=>frame(await doc(base),page).screen??null});
const push=doc=>{
  const value=hot(doc,0).events?.onTap?.[0]?.push;
  return (typeof value==='string'?value:value?.path)?.replace(/^['"]|['"]$/g,'');
};
const rows=b=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
  id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
  box:e.dataset.opBounds?.split(',').map(Number),selected:e.getAttribute('aria-selected'),
  expanded:e.getAttribute('aria-expanded')
}))`);
const named=(b,label,role)=>until(async()=> (await rows(b)).find(e=>e.label===label&&(!role||e.role===role)),
  'visible '+label,16000);
const point=({box:[l,t,r,b]})=>[(l+r)/2,(t+b)/2];
const hit=async(b,label,role)=>b.click(point(await named(b,label,role)));
const ctl=b=>async label=>point(await named(b,label,'button'));
const saved=join(out,'saved.op');
const pageNames=['A · 开始','B · 矢量与遮罩'];
const shot=async(b,file)=>{
  await b.stable();
  await writeFile(join(out,file+'.png'),Buffer.from(await b.shot(),'base64'));
};
const open=async(b,base)=>{
  assert(!['4310','4311','4312','4313'].includes(new URL(base).port));
  await b.size(...size);
  await b.cdp('Network.setBlockedURLs',{urls:['https://*/*','*/api/ai/*','*/api/image/*']});
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(()=>{
    window.r120Events=[];
    for(const kind of ['pointerdown','keydown','beforeinput'])addEventListener(kind,e=>{
      if(e.isTrusted)r120Events.push({kind,key:e.key??null,xy:e.clientX?[e.clientX,e.clientY]:null});
    },true);
  })()`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
};

const play=async(b,base,file,prefix='')=>{
  await named(b,'Go to B','treeitem');
  const before=await doc(base),bytes=hash(await readFile(file));
  return playRoundTrip(b,{control:ctl(b),dpr:size[2],out,prefix,verifyUnchanged:async()=>{
    assert.deepEqual(await doc(base),before);
    assert.equal(hash(await readFile(file)),bytes);
  }});
};

await withDaemon(pkg,false,(base,file)=>withChrome(async b=>withPaintProbe(b,base,pkg,null,async paint=>{
  await open(b,base);
  const read=observed(base);
  const text=async()=> (await paint.frame()).filter(([, ,x,y])=>x>size[0]-300&&y>48&&y<size[1]-12);
  const matches=(label,row)=>typeof label==='string'?row[0].trim()===label:label.test(row[0].trim());
  const find=async label=>(await text()).find(row=>matches(label,row));
  const shown=async label=>until(()=>find(label),'painted '+label,8000).catch(async e=>{
    throw Error(e.message+' '+JSON.stringify((await text()).map(row=>row[0]).slice(0,85)),{cause:e});
  });
  const click=async label=>{
    const [, ,x,y]=await shown(label);
    await b.click([x+4,y-4]);await b.stable();
  };
  const select=async label=>{
    await hit(b,label,'treeitem');
    await until(async()=> (await rows(b)).find(r=>r.role==='treeitem'&&r.label===label&&r.selected==='true'),
      'selected layer '+label);
    await b.stable();
    await shown(label);
  };
  const reveal=async()=>{
    await shown('Context');
    if(!await find('Motion & Interactions'))await click('Context');
    if(!await find('+ Add interaction'))await click('Motion & Interactions');
    await shown('+ Add interaction');
  };
  const page=async index=>{
    const findRow=async()=>{
      const labels=(await paint.frame()).filter(([, ,x])=>x<385);
      const header=labels.find(row=>row[0].trim()==='Pages');
      return header&&labels.find(row=>row[0].trim()===pageNames[index]&&row[3]>header[3]);
    };
    const [, ,x,y]=await until(findRow,'visible document page '+pageNames[index],8000);
    await b.click([x+12,y-4]);
    await named(b,pageNames[index],'treeitem');
  };
  const register=async(index,path)=>{
    await select(pageNames[index]);
    await reveal();
    await shown('Mark as screen');
    if(index===1)await shot(b,'mark-b');
    await click('Mark as screen');
    await until(async()=>await read.route(index)===path,'registered '+path);
    await shown('Screen: '+path);
  };
  const addTap=async label=>{
    await select(label);
    await reveal();
    assert(!await find('Mark as screen'),'nested hotspots must not be registered as screens');
    await click('+ Add interaction');
    await click(/^On tap$/i);
  };
  await select(pageNames[0]);
  await reveal();
  assert.deepEqual([await read.route(0),await read.route(1)],[null,null]);
  receipt.steps.initial=[null,null];
  if(mode==='baseline'){
    assert(!await find('Mark as screen'));
    assert(!await find(/^Screen:/));
    receipt.steps.registrationMissing=true;
    await shot(b,'no-screen-registration');
    receipt.rows=(await rows(b)).filter(r=>/page|开始|遮罩/i.test(r.label));
    receipt.trusted=await b.js('r120Events');
    await saveReceipt();
    return;
  }
  await page(1);
  await register(1,'/b');
  await b.key('z','KeyZ',2);
  await until(async()=>await read.route(1)===null,'single Undo removes registration');
  await shown('Mark as screen');
  await b.key('Z','KeyZ',10);
  await until(async()=>await read.route(1)==='/b','single Redo restores registration');
  receipt.steps.registerUndoRedo=['/b',null,'/b'];

  await page(0);
  await register(0,'/');
  receipt.steps.reversedRegistration=['/b','/'];
  await shot(b,'a-registered');
  await addTap('Go to B');
  await until(async()=>push(await read.doc())==='/b','A receives the cross-page path');
  receipt.steps.navigate='/b';
  await click('Transition · Default');
  await click('Fade');
  await click('ms');
  await b.key('a','KeyA',2);
  await b.cdp('Input.insertText',{text:'800'});
  await b.key('Enter');
  await until(async()=>hot(await read.doc(),0).events?.onTap?.[0]?.push?.transition?.durationMs===800,
    'A fade persisted from the Inspector');
  receipt.steps.durationMs=800;

  await page(1);
  await addTap('Back to A');
  await click(/^Navigate(?: to)?$/);
  await click('Go back');
  await until(async()=>hot(await read.doc(),1).events?.onTap?.[0]?.pop===null,'B receives a Back action');
  receipt.steps.back=true;
  await page(0);
  await saveReceipt();
  receipt.steps.play=await play(b,base,file);
  const since=b.events.length;
  await hit(b,'File menu','button');
  await hit(b,'Save','menuitem');
  const response=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
    new URL(e.params.response.url).pathname==='/api/file/save'),'save result');
  assert.equal(response.params.response.status,200);
  const bytes=await readFile(file);
  const authored=JSON.parse(bytes);
  assert.deepEqual([frame(authored,0).screen,frame(authored,1).screen],['/','/b']);
  assert.equal(push(authored),'/b');
  assert.equal(hot(authored,1).events.onTap[0].pop,null);
  await writeFile(saved,bytes);
  receipt.saved={status:200,sha256:hash(bytes)};
  receipt.trusted=await b.js('r120Events');
  await saveReceipt();
})),fixture);

if(mode==='verify')await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  await open(b,base);
  const authored=await doc(base);
  assert.deepEqual([frame(authored,0).screen,frame(authored,1).screen],['/','/b']);
  receipt.steps.reopened=await play(b,base,file,'reopened-');
  receipt.reopenTrusted=await b.js('r120Events');
  await saveReceipt();
}),saved);
assert.equal(hash(await readFile(original)),sha);
assert.equal(hash(await readFile(binary)),digest);
console.log(JSON.stringify({mode,digest,steps:receipt.steps}));
