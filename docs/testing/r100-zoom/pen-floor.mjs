#!/usr/bin/env node
// Resolve the rounded "2%" label using the dimensions of a trusted drag.
import assert from 'node:assert/strict';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const [out]=process.argv.slice(2);
assert(out,'Usage: node pen-floor.mjs OUT');
await mkdir(out,{recursive:true});
await withChrome(async b=>{
  await b.size(1024,768,2);
  await b.cdp('Page.navigate',{url:'https://app.pen.dev/'});
  await until(()=>b.js(`location.origin==='https://app.pen.dev' && document.body.innerText.includes('Sign In')
    && document.querySelector('[aria-label="Zoom level"]') && !document.querySelector('[role="treeitem"]')`).catch(()=>false),
  'fresh anonymous canvas',30000);
  await b.cdp('Network.emulateNetworkConditions',{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
  assert.equal(await b.js('navigator.onLine'),false);
  const percent=()=>b.js(`document.querySelector('[aria-label="Zoom level"]').textContent`);
  assert.equal(await percent(),'100%');
  const minus=await b.js(`(()=>{const r=document.querySelector('[aria-label="Zoom Out"]').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  for(let i=0;i<8;i++){await b.click(minus);await delay(200);}
  assert.equal(await percent(),'2%');
  await b.click([480,390]);
  await b.key('r','KeyR');
  await b.drag([480,390],[510,410]);
  await delay(320);await b.stable();
  const fields=await b.js(`Array.from(document.querySelectorAll('input')).filter(e=>{
    const r=e.getBoundingClientRect();return r.x>innerWidth-235&&r.width>0&&r.height>0;
  }).map(e=>({value:e.value, name:e.getAttribute('aria-label'), title:e.title,
      nearby:e.parentElement.innerText, label:e.parentElement.parentElement.innerText.slice(0,70)}))`);
  const values=fields.map(e=>Number(e.value.replaceAll(',','')));
  assert(values.includes(1500)&&values.includes(1000),JSON.stringify(fields));
  await writeFile(join(out,'floor.png'),Buffer.from(await b.shot(),'base64'));
  await writeFile(join(out,'floor.json'),JSON.stringify({label:await percent(),dragCss:[30,20],size:[1500,1000],
    scale:[30/1500,20/1000],fields},null,2)+'\n');
});
