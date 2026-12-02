#!/usr/bin/env node
// Correlate the real browser text draw with the size the Inspector freezes.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {isDeepStrictEqual as equal} from 'node:util';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';

const [pkg,output]=process.argv.slice(2);
assert(pkg&&output,'Usage: node paint-advance.mjs PACKAGE OUT');
const out=resolve(output), fixture=fileURLToPath(new URL('fixture.op',import.meta.url));
const hash=createHash('sha256').update(await readFile(join(pkg,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out,{recursive:true});
await withDaemon(pkg,false,base=>withChrome(async b=>{
  await b.size(1298,1029,2);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(() => {
    window.r105=[];
    const tracked='Text for alignment';
    for(const kind of [globalThis.CanvasRenderingContext2D,globalThis.OffscreenCanvasRenderingContext2D].filter(Boolean)) {
      const proto=kind.prototype;
      const measure=proto.measureText,fill=proto.fillText;
      const emit=(owner,m,source)=>{
        const font=owner.font;
        const px=Number(font.match(/([0-9.]+)px/)?.[1]);
        if(px>0)window.r105.push({source,font,px,width:m.width,advance16:16*m.width/px,
          ink16:16*(m.actualBoundingBoxLeft+m.actualBoundingBoxRight)/px});
      };
      proto.measureText=function(text){const r=measure.call(this,text);if(text===tracked)emit(this,r,'measureText');return r;};
      proto.fillText=function(text,...args){if(text===tracked)emit(this,measure.call(this,text),'fillText');return fill.call(this,text,...args);};
    }
  })()`});
  await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
  const doc=async()=> (await get(base,'/api/mcp/document')).document;
  const row=await until(()=>b.js(`Array.from(document.querySelectorAll('[role=treeitem]')).find(e=>
    e.getAttribute('aria-label')==='R104 Text')?.dataset.opBounds`),'the scratch text layer',13000);
  const [x,y,r,t]=row.split(',').map(Number);
  await b.click([(x+r)/2,(y+t)/2]);
  const pane=await until(()=>b.js(`document.querySelector('[data-op-a11y-id="2000"]')?.dataset.opBounds`),'Text Inspector');
  const [left,top]=pane.split(',').map(Number);
  await delay(300);await b.stable();
  const paints=await until(()=>b.js(`r105.filter(e=>e.source==='fillText').length ? r105 : null`),'real text draw',14000);
  const original=await doc();
  await writeFile(join(out,'openpencil-auto-width.png'),Buffer.from(await b.shot(),'base64'));
  await b.click([left+16+2.5*191/3,top+394]);
  const frozen=await until(async()=>{const node=(await doc()).pages[0].children.find(n=>n.id==='t');
    return node.textGrowth==='fixed-width-height'&&node.width&&node.height&&node;},'frozen live size');
  await b.key('z','KeyZ',2);
  await until(async()=>equal(await doc(),original),'one Undo leaves the original automatic dimensions');
  const result={hash,layout:[frozen.width,frozen.height],paints:[...new Map(paints.map(row=>[JSON.stringify(row),row])).values()]};
  await writeFile(join(out,'font-advance.json'),JSON.stringify(result,null,2)+'\n');
  console.log(JSON.stringify(result));
}),fixture);
