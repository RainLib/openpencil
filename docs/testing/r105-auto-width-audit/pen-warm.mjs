#!/usr/bin/env node
// New anonymous scratch. Permit the public font response, no scene writes.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen-warm.mjs OUT');
await mkdir(out,{recursive:true});
await withChrome(async b=>{
  await b.size(1298,1029,2);
  assert(!(await b.cdp('Page.navigate',{url:'https://app.pen.dev/'})).errorText);
  await until(()=>b.js(`location.origin==='https://app.pen.dev'&&/Sign In/.test(document.body.innerText)&&
    /untitled\\.pen/i.test(document.body.innerText)&&Boolean(document.querySelector('[aria-label="Move"]'))&&
    !document.querySelector('[role=treeitem]')`).catch(()=>false),'fresh Pen surface',30000);
  const settle=async()=>{await delay(210);await b.stable();};
  const inter=raw=>{const u=new URL(raw);return u.protocol==='https:'&&u.hostname==='fonts.gstatic.com'&&
    u.pathname.startsWith('/s/inter/')&&/\.(ttf|woff2)$/.test(u.pathname);};
  let i=b.events.length,denied=0;
  const errors=[];
  const pump=setInterval(()=>{
    while(i<b.events.length){
      const event=b.events[i++];
      if(event.method!=='Fetch.requestPaused')continue;
      const {request,requestId}=event.params;
      const allowed=request.method==='GET'&&inter(request.url);
      if(!allowed)denied++;
      void b.cdp(allowed?'Fetch.continueRequest':'Fetch.failRequest',
        allowed?{requestId}:{requestId,errorReason:'BlockedByClient'}).catch(error=>errors.push(error.message));
    }
  },10);
  let font;
  try{
    await b.cdp('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]});
    await b.click([550,410]);await b.key('t','KeyT');await b.click([550,410]);await settle();
    await b.cdp('Input.insertText',{text:'Text for alignment'});await settle();
    await b.key('Escape','Escape');await b.key('v','KeyV');
    const receipt=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'&&e.params.response.status===200&&
      inter(e.params.response.url)&&new URL(e.params.response.url).pathname.endsWith('.ttf')&&
      b.events.some(done=>done.method==='Network.loadingFinished'&&done.params.requestId===e.params.requestId)),
    'public Inter TTF completed',18000);
    const body=await b.cdp('Network.getResponseBody',{requestId:receipt.params.requestId});
    assert(body.base64Encoded);
    const bytes=Buffer.from(body.body,'base64');
    font={url:receipt.params.response.url,bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')};
    await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
    assert.equal(await b.js('navigator.onLine'),false);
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
    if(!e)return null;const r=e.getBoundingClientRect();return {value:Number(e.value.replaceAll(',','')),at:[r.x+r.width/2,r.y+r.height/2]};
  })()`),`Pen ${name}`);
  const boxes=async()=>[(await field('W')).value,(await field('H')).value];
  await settle();
  const autoWidth=await boxes();
  await writeFile(join(out,'warm-auto-width.png'),Buffer.from(await b.shot(),'base64'));
  const mode=await until(()=>b.js(`(() => {
    const e=document.querySelector('[aria-label="Auto height"]')||Array.from(document.querySelectorAll('button')).find(e=>e.title==='Auto height');
    if(!e)return null;const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2];
  })()`),'Auto height button');
  await b.click(mode);await settle();
  await b.click((await field('W')).at);await b.key('a','KeyA',4);
  await b.cdp('Input.insertText',{text:'68'});await b.key('Enter','Enter');await settle();
  const autoHeight=await boxes();
  assert.equal(autoHeight[0],68);
  assert(autoWidth.every(n=>n>0)&&autoHeight[1]>autoWidth[1]);
  const result={font,postLoadRequestsDenied:denied,autoWidth,autoHeight};
  await writeFile(join(out,'pen-warm.json'),JSON.stringify(result,null,2)+'\n');
  await writeFile(join(out,'warm-auto-height.png'),Buffer.from(await b.shot(),'base64'));
  console.log(JSON.stringify(result));
});
