#!/usr/bin/env node
// Runnable target for a supplied OpenPencil package, with a missing-row baseline lane.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';

const [outArg, bundleArg, daemonArg, mode='candidate']=process.argv.slice(2);
assert(outArg&&bundleArg&&daemonArg&&['candidate','baseline'].includes(mode),
  'Usage: node openpencil.mjs NEW_OUT PACKAGE WEB_SERVER [candidate|baseline]');
const out=resolve(outArg), bundle=await realpath(bundleArg), daemon=await realpath(daemonArg);
process.env.OPENPENCIL_REPLAY_DAEMON=daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
await mkdir(out);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const wasm=sha(await readFile(join(bundle,'op_host_web_bg.wasm')));
const fixture=join(out,'blank.op');
await writeFile(fixture,JSON.stringify({version:'1.1',children:[],pages:[{
  id:'r147-page',name:'R147 scratch',backgroundColor:'#18181B',children:[
    {type:'rectangle',id:'r147-seed',name:'R147 scratch anchor',x:0,y:0,width:10,height:10,visible:false},
  ],
}]}));
const MASTER=71003, CANVAS=4000, ZOOM=43510;
const report={mode,artifacts:{wasm,daemon:sha(await readFile(daemon))},lanes:{}};
const center=([x,y,w,h])=>[Math.round(x+w/2),Math.round(y+h/2)];
const shape=n=>[n.x,n.y,n.width,n.height];
const payload=({id,x,y,...body})=>body;
const roots=doc=>doc.pages?.[0]?.children??doc.children;
const same=(a,b)=>a.length===b.length&&a.every(v=>b.includes(v));
const delta=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));

function clipboardFence() {
  const calls=window.r147ExternalClipboard=[];
  Object.defineProperty(navigator,'clipboard',{value:{
    async read(){calls.push('read');return [];}, async readText(){calls.push('readText');return '';},
    async write(){calls.push('write');}, async writeText(){calls.push('writeText');},
  }});
  const real=document.execCommand.bind(document);
  document.execCommand=(name,...args)=>{
    if(/^(copy|cut|paste)$/i.test(name)){calls.push('blocked '+name);return false;}
    return real(name,...args);
  };
  for(const name of ['copy','cut','paste'])addEventListener(name,e=>{
    if(e.isTrusted){calls.push('blocked native '+name);e.stopImmediatePropagation();e.preventDefault();}
  },true);
}
function az() {
  return [...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
    const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
    return {id:Number(e.dataset.opA11yId),name:e.getAttribute('aria-label'),role:e.getAttribute('role'),
      disabled:e.getAttribute('aria-disabled')==='true',box:[x,y,r-x,b-y]};
  });
}

// Use the original rectangle's actual unselected paint to register the camera.
// Sample a tiny neighborhood of the trusted draw instead of guessing canvas origin.
function ruler(bytes,[start,end],node,dpr) {
  const img=screenPng(bytes), cx=(start[0]+end[0])/2, cy=(start[1]+end[1])/2;
  const rgb=[...img.pixel(Math.floor(cx*dpr),Math.floor(cy*dpr))];
  const box=[Infinity,Infinity,-1,-1];
  for(let y=(start[1]-4)*dpr;y<(end[1]+4)*dpr;y++)for(let x=(start[0]-4)*dpr;x<(end[0]+4)*dpr;x++){
    if(delta([...img.pixel(x,y)],rgb)!==0)continue;
    box[0]=Math.min(box[0],x);box[1]=Math.min(box[1],y);
    box[2]=Math.max(box[2],x+1);box[3]=Math.max(box[3],y+1);
  }
  assert(delta([(box[2]-box[0])/dpr,(box[3]-box[1])/dpr],[node.width,node.height])<=1,
    'register the actual unselected ruler at 100%');
  return [box[0]/dpr-node.x,box[1]/dpr-node.y];
}

async function observe(b,base,reference,r) {
  const [w,h,dpr]=reference.view;
  const nodes=()=>b.js('('+az+')()');
  const lookup=async (key,role)=>(await nodes()).find(n=>(n.id===key||n.name===key)&&(!role||n.role===role));
  const find=(key,role)=>until(()=>lookup(key,role),String(key),8500);
  const click=async key=>b.click(center((await find(key)).box));
  const focus=()=>b.js('Number(document.activeElement?.dataset.opA11yId)');
  const focused=id=>until(async()=>await focus()===id,'focus '+id);
  const settle=async()=>{await b.stable();await delay(260);};
  const doc=async()=>(await get(base,'/api/mcp/document')).document;
  const selected=async()=>(await get(base,'/api/mcp/selection')).selectedIds;
  const sel=(ids,label)=>until(async()=>same(await selected(),ids),label);
  const absent=()=>until(async()=>!await lookup(MASTER),'canvas menu closes');
  const returnsToCanvas=()=>focused(CANVAS);
  const shot=async tag=>{
    const data=await b.shot();
    await writeFile(join(out,w+'-'+tag+'.png'),Buffer.from(data,'base64'));
    return data;
  };
  const swatch=async row=>{
    const [x,y,width,height]=row.box;
    return [...screenPng(await b.shot()).pixel(
      Math.floor((x+width-13)*dpr),Math.floor((y+height/2)*dpr))];
  };
  const openCanvas=async(oracle)=>{
    await b.click(oracle.point,{button:'right'});
    await find(MASTER).catch(async error=>{
      r.openFailure={point:oracle.point,visible:(await nodes()).filter(n=>
        [CANVAS,3010,1011,1000].includes(n.id)||['menu','menuitem','dialog'].includes(n.role))};
      await shot('context-unexpected');
      throw error;
    });
    await settle();
    const master=await find(MASTER), settings=await find('Settings','menuitem');
    const row=await lookup('Paste here','menuitem');
    if(mode==='candidate'){
      assert(row,'blank canvas Paste here is missing');
      assert(!row.disabled,'the observed row is enabled even with an empty clipboard');
      assert(delta(master.box,oracle.box)<0.75,'menu placement including narrow left flip');
      assert(delta(row.box,oracle.items[0].box)<0.75,'first 152px × 28px row inset');
      assert(delta(settings.box,oracle.items[1].box)<0.75,'Settings stays after the 9px group gap');
    }
    return {master,row,settings};
  };

  await b.size(w,h,dpr);
  const local=localBoot(base);
  const gate=await guardNetwork(b,(url,method)=>local(url,method)||
    url.origin===base&&method==='POST'&&url.pathname==='/api/mcp/document');
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:'('+clipboardFence+')()'});
  assert(!(await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'})).errorText);
  const module=await fetch(base+'/pkg/op_host_web_bg.wasm',{cache:'no-store',redirect:'error'});
  assert(module.ok&&sha(Buffer.from(await module.arrayBuffer()))===wasm,'use the supplied exact bundle');
  await find(CANVAS);
  if((await find(CANVAS)).box[0]===0){await click(3010);await settle();}
  if(!await lookup(1000)&&await lookup(1011)){await click(1011);await settle();}
  await find('R147 scratch anchor','treeitem');
  await find(ZOOM);
  const mod=(await b.js('navigator.platform.includes("Mac")'))?4:2;
  if((await find(ZOOM)).name!=='100%') {
    await b.key('0','Digit0',mod);
    await until(async()=>(await find(ZOOM)).name==='100%','100% editor zoom');
  }
  assert.deepEqual(await b.js('[innerWidth,innerHeight,devicePixelRatio]'),reference.view);
  const beforeEmpty=await doc();
  const empty=await openCanvas(reference.empty.menu);
  if(mode==='baseline'){
    assert(!empty.row,'the supplied baseline already has Paste here');
    const rows=(await nodes()).filter(e=>e.role==='menuitem').map(e=>e.name);
    assert.deepEqual(rows,['Settings']);
    await shot('missing-row');
    await b.key('Escape');
    await absent();
    assert.deepEqual(await doc(),beforeEmpty);
    assert.deepEqual(await b.js('r147ExternalClipboard'),[],'no system clipboard access');
    r.baseline={root:empty.master,rows,unchanged:true};
    assert(gate.result().delivered.every(e=>e[1]===base));
    return;
  }
  await focused(MASTER);
  const idle=await swatch(empty.row);
  assert(delta(idle,reference.empty.idle.swatch)<=1,'idle canvas row');
  await b.move(center(empty.row.box));
  await settle();
  await focused(empty.row.id);
  const hover=await swatch(empty.row);
  assert(delta(hover,reference.empty.hover.swatch)<=1,'hovered canvas row');
  if(w===760)await shot('empty-hover');
  await b.click(center(empty.row.box));
  await absent();
  await returnsToCanvas();
  assert.deepEqual(await doc(),beforeEmpty,'empty clipboard closes but does not mutate');
  r.empty=true;
  r.menu={box:empty.master.box,row:empty.row.box,settings:empty.settings.box,idle,hover};

  const drawn=[];
  for(const {tool,drag} of reference.drawn){
    const ids=roots(await doc()).map(n=>n.id);
    await b.click([drag[1][0]+15,drag[1][1]+12]);
    await b.key(tool==='Frame'?'f':'r',tool==='Frame'?'KeyF':'KeyR');
    await b.drag(...drag);
    const node=await until(async()=>{
      const added=roots(await doc()).filter(n=>!ids.includes(n.id));
      return added.length===1&&added[0].type===tool.toLowerCase()&&added[0];
    },'trusted '+tool+' draw',11000);
    drawn.push(node);
    await b.key('v','KeyV');
  }
  for(const [name,trial] of Object.entries(reference.cases)){
    if(!trial.placement)continue;
    const reversed=name==='multiReverse';
    const sources=name.startsWith('multi')?
      (reversed?[drawn[1],drawn[0]]:drawn.slice(0,2)):drawn.slice(0,1);
    const [a,c]=reference.drawn;
    const at=({drag:[p,q]})=>center([...p,q[0]-p[0],q[1]-p[1]]);
    await b.click(at(reversed?c:a));
    if(sources.length===2)await b.click(at(reversed?a:c),{modifiers:8});
    await sel(sources.map(n=>n.id),'selected clipboard source');
    await b.key('c','KeyC',mod);
    if(name==='selectedContainer'){
      const frame=drawn[2];
      await b.click(at(reference.drawn[2]));
      await sel([frame.id],'container selected before outside right click');
    }else{
      await b.click(trial.menu.point);
      await sel([],'no selection before blank open');
    }
    await settle();
    const origin=ruler(await b.shot(),a.drag,drawn[0],dpr);
    const cursor=trial.menu.point.map((v,i)=>v-origin[i]);
    const minimum=[Math.min(...sources.map(n=>n.x)),Math.min(...sources.map(n=>n.y))];
    const before=await doc(), keep=roots(before).map(n=>n.id);
    if(name==='single'){
      const {row}=await openCanvas(trial.menu);
      await focused(MASTER);
      await b.key('ArrowDown');
      await focused(row.id);
      await settle();
      assert(delta(await swatch(row),reference.empty.hover.swatch)<=1,'keyboard-focused row paint');
      const afterBlankSelection=await selected();
      await b.key('Escape');
      await absent();
      await returnsToCanvas();
      assert.deepEqual(await selected(),afterBlankSelection,'Escape leaves the post-open selection alone');
      assert.deepEqual(await doc(),before,'Escape does not consume the copied payload or write');
      r.escape={row:row.id,focus:CANVAS,selection:afterBlankSelection,unchanged:true};
    }
    const {row,master}=await openCanvas(trial.menu);
    await sel([],'blank right click clears selection, including frame');
    const leftFlip=master.box[0]<trial.menu.point[0];
    if(leftFlip)await shot(name+'-left-flip');
    if(name==='keyboard'){
      await b.key('ArrowDown');
      await until(async()=>await focus()===row.id,'arrow focuses Paste here');
      await b.key('Enter');
    }else await b.click(center(row.box));
    await absent();
    const after=await until(async()=>{
      const d=await doc();
      return roots(d).length===keep.length+sources.length&&d;
    },'fresh top-level clones',11000);
    const all=roots(after), clones=all.slice(0,sources.length);
    assert(clones.every(n=>!keep.includes(n.id)));
    assert.equal(new Set(clones.map(n=>n.id)).size,clones.length);
    assert.deepEqual(all.slice(sources.length),roots(before),'originals and stacking unchanged');
    if(trial.stacking) {
      const expected=trial.stacking.map(id=>{
        const witness=trial.selectedCopy.nodes.find(n=>n.id===id);
        return trial.seed.nodes.findIndex(n=>n.width===witness.width&&n.height===witness.height);
      });
      const actual=clones.map(node=>sources.findIndex(n=>n.width===node.width&&n.height===node.height));
      assert.deepEqual(actual,expected,'frontmost order matches the two actual clipboard orders');
    }
    let maximumOffsetError=0;
    for(const node of clones) {
      const original=sources.find(n=>n.width===node.width&&n.height===node.height);
      assert(original&&original.type===node.type,'editable copy with original size');
      assert.deepEqual(payload(node),payload(original),'copy preserves authored content');
      const error=delta(shape(node),[cursor[0]+original.x-minimum[0],cursor[1]+original.y-minimum[1],
        original.width,original.height]);
      assert(error<=0.51,'root box follows the original context point, not the menu row');
      maximumOffsetError=Math.max(maximumOffsetError,error);
    }
    await sel(clones.map(n=>n.id),'new clones selected');
    await returnsToCanvas();
    await shot(name+'-pasted');
    await b.key('z','KeyZ',mod);
    await until(async()=>{
      try{assert.deepEqual(await doc(),before);return true;}catch{return false;}
    },'one Undo removes the complete paste batch');
    r[name]={cursor,origin,menu:master.box,leftFlip,maximumOffsetError,
      clones:clones.map(shape),ids:clones.map(n=>n.id),undo:true};
  }
  assert.deepEqual(await b.js('r147ExternalClipboard'),[],'no system clipboard path for internal Copy and Paste here');
  assert(gate.result().delivered.every(e=>e[1]===base));
}

try{
  for(const w of [1298,760]){
    const reference=JSON.parse(await readFile(new URL('pen-'+w+'.json',import.meta.url)));
    const r=report.lanes[w]={view:reference.view};
    await withDaemon(bundle,false,base=>withChrome(b=>observe(b,base,reference,r)),fixture);
    console.log(mode,w,'passed');
  }
}catch(error){report.failure=error.message;throw error;}
finally{await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');}
