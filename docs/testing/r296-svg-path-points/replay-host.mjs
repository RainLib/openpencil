import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';

const dpr = 2;
export function waitFor(read, accept, label) {
  return until(async()=>{const value=await read();return accept(value)&&value;},label,10000);
}

function artwork(img) {
  const ink = (x,y) => img.pixel(x,y).every((c,i)=>Math.abs(c-[55,56,50][i])<=1);
  let left=Infinity,top=Infinity,right=-1,bottom=-1;
  for (let y=160;y<img.height-100;y++) for (let x=650;x<img.width-500;x++) {
    if (!ink(x,y)) continue;
    left=Math.min(left,x);top=Math.min(top,y);right=Math.max(right,x);bottom=Math.max(bottom,y);
  }
  assert(right-left>=80 && bottom-top>=90, 'vector artwork is visible');
  let point=null;
  for (let y=top+18;y<bottom-18&&!point;y++) for (let x=left+18;x<right-18&&!point;x++) {
    if (ink(x,y)&&ink(x-4,y-4)&&ink(x+4,y+4)&&ink(x-4,y+4)&&ink(x+4,y-4)) point=[x/dpr,y/dpr];
  }
  assert(point,'an interior canvas hit lies on the actual ink');
  return {box:[left,top,right,bottom],hit:point};
}

function anchors(img,[left,top,right,bottom]) {
  const marked = new Set();
  const margin = 16;
  for(let y=top-margin;y<=bottom+margin;y++) for(let x=left-margin;x<=right+margin;x++){
    const [r,g,b]=img.pixel(x,y);
    if(r<80&&g>=95&&g<=175&&b>=225&&b-g>=65) marked.add(y*img.width+x);
  }
  const points=[];
  while(marked.size){
    const first=marked.values().next().value, queue=[first];
    marked.delete(first);
    let minX=Infinity,minY=Infinity,maxX=-1,maxY=-1;
    while(queue.length){
      const p=queue.pop(), x=p%img.width, y=Math.floor(p/img.width);
      minX=Math.min(minX,x);minY=Math.min(minY,y);
      maxX=Math.max(maxX,x);maxY=Math.max(maxY,y);
      for(const diff of [-1,1,-img.width,img.width,
        -img.width-1,-img.width+1,img.width-1,img.width+1]){
        if(marked.delete(p+diff)) queue.push(p+diff);
      }
    }
    const w=maxX-minX+1,h=maxY-minY+1;
    if (w>=9&&h>=9&&w<=26&&h<=26) {
      points.push([(minX+maxX)/2/dpr,(minY+maxY)/2/dpr]);
    }
  }
  return points;
}

export async function withEditor(base,out,run) {
  return withChrome(async b=>{
    const shot = async name => {
      await b.stable();
      const png=await b.shot();
      await writeFile(join(out,name+'.png'),Buffer.from(png,'base64'));
      return screenPng(png);
    };
    await b.size(1440,960,dpr);
    await b.cdp('Emulation.setFocusEmulationEnabled',{enabled:true});
    const permit=localBoot(base);
    await guardNetwork(b,(u,m)=>permit(u,m)||(m==='POST'&&u.origin===base&&
      ['/api/mcp/document','/api/file/save'].includes(u.pathname)));
    const rows = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [l,t,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
      return {id:e.dataset.opA11yId,name:e.getAttribute('aria-label'),
        role:e.getAttribute('role'),expanded:e.getAttribute('aria-expanded'),
        box:[l,t,r,b]};}).filter(e=>e.box[2]>e.box[0]&&e.box[3]>e.box[1])`);
    const find = async (name,role) => (await rows()).find(e=>(e.id===name||e.name===name)&&(!role||e.role===role));
    const click = async (name,role) => {
      const [l,t,r,bt]=(await until(()=>find(name,role),name,13000)).box;
      await b.click([(l+r)/2,(t+bt)/2]);
    };
    await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
    try {
      await until(()=>find('4000'),'Design viewport',16000);
      if (!await find('RainLib SVG witness','treeitem')) {
        if ((await find('1022'))?.name==='Show layers') await click('1022');
        if (!await find('RainLib SVG witness','treeitem') && await find('1011')) await click('1011');
      }
      await until(()=>find('RainLib SVG witness','treeitem'),'managed startup document',16000);
      for (const name of ['RainLib SVG witness','img']) {
        const row = await until(()=>find(name,'treeitem'),name,12000);
        if (row.expanded==='false') {
          const [l,t,,bt]=row.box;
          await b.click([l+14,(t+bt)/2]);
        }
      }
      await until(()=>find('Path','treeitem'),'Path layer',12000);
      await b.key('1','Digit1',8);
      const modifier=await b.js('navigator.platform.includes("Mac")?4:2');
      await run({b,find,click,modifier,shot,artwork,anchors});
    } catch(error) {
      await shot('failure').catch(()=>{});
      await writeFile(join(out,'failure-controls.json'),JSON.stringify(await rows().catch(()=>[]),null,2));
      throw error;
    }
  });
}
