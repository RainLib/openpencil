#!/usr/bin/env node
// Fresh guest scratch. Block all network except public Inter on the first
// ordinary Text insertion, then exercise the entire matrix offline.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {fontHash,matrix} from './matrix.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen.mjs OUTPUT');
await mkdir(out,{recursive:true});

function raster(png, width, height) {
  const image=screenPng(png), dpr=2;
  const blue=p=>p[0]<130&&p[1]>100&&p[2]>180&&p[2]-p[0]>95;
  const ink=p=>Math.min(...p)>152&&Math.max(...p)-Math.min(...p)<23;
  const seed=8*dpr;
  const sequence=(from,through)=>Array.from({length:through-from+1},(_,i)=>from+i);
  // The crop starts 8 px before the pointer. Find the blue left and right
  // strokes independently of the Inspector field values, which can be stale.
  const edge=guess=>sequence(guess-8,guess+8).map(x=>({x,
    count:sequence(seed+8,seed+28).filter(y=>blue(image.pixel(x,y))).length,
  })).sort((a,b)=>b.count-a.count)[0];
  const left=edge(seed), right=edge(seed+width*dpr);
  assert(left.count>=17&&right.count>=17,'left and right selection strokes present');
  const fill=sequence(left.x+7*dpr,right.x-7*dpr);
  const rowsOfOutline=sequence(seed-4,seed+(height+1)*dpr).filter(y=>
    fill.filter(x=>blue(image.pixel(x,y))).length>=fill.length*.92);
  // Top and bottom are the first and last full-width groups.
  const begins=rowsOfOutline.filter((row,i)=>i===0||row!==rowsOfOutline[i-1]+1);
  assert(begins.length>=2,'top and bottom selection strokes present');
  const y0=begins[0],x0=left.x+1;
  const actual={width:(right.x-left.x)/dpr,height:(begins.at(-1)-y0)/dpr};
  const rows=[], guides=[];
  for(let y=y0+4*dpr;y<=y0+actual.height*dpr-2*dpr;y++){
    let count=0, edges=[Infinity,-Infinity], blueCount=0;
    for(let x=x0+1;x<Math.min(image.width-3,x0+(width+18)*dpr);x++){
      if(y>y0+(actual.height-4)*dpr&&Math.min(Math.abs(x-left.x),Math.abs(x-right.x))<4*dpr)continue;
      const p=image.pixel(x,y);
      if(ink(p)){count++;edges[0]=Math.min(edges[0],x);edges[1]=Math.max(edges[1],x);}
      if(x>x0+dpr&&x<x0+(width-4)*dpr&&blue(p))blueCount++;
    }
    if(blueCount>=4)guides.push((y-y0)/dpr);
    if(count>=3)rows.push({y:(y-y0)/dpr,right:(edges[1]+1-x0)/dpr});
  }
  const bands=[];
  for(const row of rows){
    const last=bands.at(-1);
    if(last&&row.y-last.bottom<=1){last.bottom=row.y;last.right=Math.max(last.right,row.right);}
    else bands.push({top:row.y,bottom:row.y,right:row.right});
  }
  return {dpr, originRelativeToClip:[x0/dpr,y0/dpr], outline:actual,
    bands:bands.filter(b=>b.bottom-b.top>=2), guides};
}

await withChrome(async b=>{
  await b.size(1298,1029,2);
  await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
  const scratch=await until(()=>b.js(`location.origin==='https://app.pen.dev' &&
    /Sign In/.test(document.body.innerText) && /untitled\.pen/i.test(document.body.innerText) &&
    Boolean(document.querySelector('[aria-label="Move"]')) && !document.querySelector('[role=treeitem]') && location.href`
  ).catch(()=>false),'fresh untitled anonymous Pen',30000);
  const settle=async()=>{await delay(95);await b.stable();};
  const guest=()=>b.js(`location.href===${JSON.stringify(scratch)} && /Sign In/.test(document.body.innerText)`);
  let offline=false;
  const guard=async()=>{
    assert(await guest(),'only the verified guest scratch may receive input');
    if(offline)assert.equal(await b.js('navigator.onLine'),false,'scratch remains offline');
  };
  const publicInter=raw=>{
    const u=new URL(raw);
    return u.protocol==='https:'&&u.hostname==='fonts.gstatic.com' &&
      u.pathname.startsWith('/s/inter/')&&/\.(ttf|woff2)$/.test(u.pathname);
  };
  await b.js(`(() => {
    window.r108Inputs=[];
    for(const type of ['pointerdown','keydown','beforeinput','input'])document.addEventListener(type,e=>{
      if(e.isTrusted)window.r108Inputs.push({type,key:e.key??null,data:e.data??null,meta:e.metaKey??null,
        at:e.clientX?[e.clientX,e.clientY]:null,input:e.target instanceof HTMLInputElement});
    },true);
  })()`);
  let inspected=b.events.length,denied=0;
  const errors=[];
  const pump=setInterval(()=>{
    while(inspected<b.events.length){
      const e=b.events[inspected++];
      if(e.method!=='Fetch.requestPaused')continue;
      const {request,requestId}=e.params;
      const allowed=request.method==='GET'&&publicInter(request.url);
      if(!allowed)denied++;
      void b.cdp(allowed?'Fetch.continueRequest':'Fetch.failRequest',
        allowed?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>errors.push(error.message));
    }
  },10);
  const create=async(spec,anchor)=>{
    await guard();
    await b.click(anchor);
    await b.key('t','KeyT');
    await b.click(anchor);await settle();
    await b.cdp('Input.insertText',{text:spec.text});
    await b.key('Escape');await b.key('v','KeyV');await settle();
  };
  let font;
  const anchors=matrix.map((_,i)=>[550,190+i*133]);
  try{
    await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
    await create(matrix[0],anchors[0]);
    const receipt=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.status===200&&
      publicInter(e.params.response.url)&&new URL(e.params.response.url).pathname.endsWith('.ttf')&&
      b.events.some(done=>done.method==='Network.loadingFinished'&&done.params.requestId===e.params.requestId)),
    'public Inter TTF completed',20000);
    const body=await b.cdp('Network.getResponseBody',{requestId:receipt.params.requestId});
    assert(body.base64Encoded);
    const bytes=Buffer.from(body.body,'base64');
    font={url:receipt.params.response.url,bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')};
    assert.equal(font.sha256,fontHash,'the matched public Inter response');
    await writeFile(join(out,'inter.ttf'),bytes);
    await settle();
    await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    offline=true;await guard();
  }finally{
    clearInterval(pump);
    await b.cdp('Fetch.disable');
  }
  assert.deepEqual(errors,[]);

  const field=name=>until(()=>b.js(`(() => {
    const e=Array.from(document.querySelectorAll('input')).find(input=>{
      const r=input.getBoundingClientRect();
      return r.x>innerWidth-230&&r.y>=52&&r.width>0&&input.parentElement.innerText.trim()===${JSON.stringify(name)};
    });
    if(!e)return null;const r=e.getBoundingClientRect();
    return {value:Number(e.value.replaceAll(',','')),at:[r.x+r.width/2,r.y+r.height/2],
      readOnly:e.disabled||e.readOnly||e.getAttribute('aria-disabled')==='true',focused:document.activeElement===e};
  })()`),`Pen ${name}`);
  const pressMode=async label=>{
    const at=await until(()=>b.js(`(() => {
      const e=Array.from(document.querySelectorAll('button')).find(e=>[e.getAttribute('aria-label'),e.title].includes(${JSON.stringify(label)}));
      if(!e)return null; const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
    })()`),label);
    await guard();await b.click(at);await settle();
  };
  const result={font,environment:{dpr:2,offline,postLoadRequestsDenied:denied},cases:[]};
  let lastInput=0;
  const capture=async(spec,anchor,width)=>{
    await guard();await settle();
    const w=await field('W'),h=await field('H');
    assert.equal(w.readOnly,width===null);
    assert.equal(h.readOnly,true);
    if(width!==null)assert.equal(w.value,width);
    const screenshot=spec.id+'-'+(width??'auto')+'.png';
    const clip={x:anchor[0]-8,y:anchor[1]-8,width:Math.max(104,w.value+36),height:h.value+24,scale:1};
    const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip});
    await writeFile(join(out,screenshot),Buffer.from(data,'base64'));
    const trusted=await b.js(`window.r108Inputs.slice(${lastInput})`);
    lastInput+=trusted.length;
    const row={id:spec.id,content:spec.text,request:width,width:w.value,height:h.value,
      widthReadOnly:w.readOnly,heightReadOnly:h.readOnly,anchor,screenshot,clip,
      pixels:raster(data,w.value,h.value),trusted};
    if(width!==null)assert.deepEqual(row.pixels.outline,{width,height:h.value});
    result.cases.push(row);
    await writeFile(join(out,'pen.json'),JSON.stringify(result,null,2)+'\n');
    console.log(spec.id,width??'Auto',row.width,row.height,JSON.stringify(row.pixels.bands));
  };
  for(const [i,spec] of matrix.entries()){
    if(i>0)await create(spec,anchors[i]);
    await capture(spec,anchors[i],null);
    await pressMode('Auto height');
    for(const width of spec.widths){
      await guard();
      const w=await field('W');assert.equal(w.readOnly,false);
      await b.click(w.at);assert((await field('W')).focused,'real editable Width field');
      await b.key('a','KeyA',4);
      await b.cdp('Input.insertText',{text:String(width)});
      await b.key('Enter');
      await until(async()=>(await field('W')).value===width,'authored W='+width);
      await capture(spec,anchors[i],width);
    }
  }
  const warmSentence={...matrix[0],id:'sentence-warm'};
  const warmAnchor=[550,855];
  await create(warmSentence,warmAnchor);
  await capture(warmSentence,warmAnchor,null);
});
