#!/usr/bin/env node
// Actual CanvasKit, real mouse/keys, PDFs downloaded from the app service.
import assert from 'node:assert/strict';
import {mkdir, readFile, readdir, writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get,railPixels,withDaemon} from './harness.mjs';

const [bundle, output, mode = 'verify'] = process.argv.slice(2);
assert(bundle && output && ['verify','before','compact'].includes(mode),'Usage: replay.mjs /bundle/pkg /output [verify|before|compact]');
const out=resolve(output), old=mode==='before';
await mkdir(out,{recursive:true});
const views=mode==='compact'?[[640,720]]:[[1298,1029],[820,900]];
const ids=['r48-a','r48-c','r48-b'];
const primary=process.platform==='darwin'?4:2;
const centre=r=>[(r[0]+r[2])/2,(r[1]+r[3])/2];
const size=b=>[b[0],b[1],b[2]-b[0],b[3]-b[1]];
const hash=p=>createHash('sha256').update(p).digest('hex');
const near=(a,b,tolerance=1)=>assert(a.length===b.length && a.every((v,i)=>Math.abs(v-b[i])<=tolerance),JSON.stringify({a,b,tolerance}));
const footprint=(nodes,name)=>nodes.find(e=>e.name===name);
const viewerZoom=ui=>ui.find(e=>/^\d+(?:\.\d+)?%$/.test(e.name||''))?.name;
const download=async (dir,pages,artifact) => {
  const file=await until(async()=> (await readdir(dir)).find(p=>p.endsWith('.pdf')),'real PDF download',13000);
  const bytes=await readFile(join(dir,file)), raw=bytes.toString('latin1');
  assert(raw.startsWith('%PDF-'));
  const count=[...raw.matchAll(/\/Type\s*\/Page\b/g)].length;
  assert.equal(count,pages,'PDF page objects');
  const mediaBoxes=[...raw.matchAll(/\/MediaBox\s*\[([^\]]+)\]/g)].map(match=>match[1].trim().split(/\s+/).map(Number));
  assert.equal(mediaBoxes.length,pages,'PDF page box');
  await writeFile(join(out,artifact),bytes);
  return {file,artifact,bytes:bytes.length,count,mediaBoxes,sha256:hash(bytes)};
};

async function run(b,base,file,scratch,view,longer) {
  const tag=mode==='compact'?'compact':(view[0]>1000?'wide':'narrow')+(longer?'-long':'');
  const report={view:[...view,2],mode,phases:{},pdf:[]};
  const list=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({name:e.getAttribute('aria-label'),
    id:e.dataset.opA11yId, role:e.getAttribute('role'), tab:e.tabIndex, selected:e.getAttribute('aria-selected'),
    expanded:e.getAttribute('aria-expanded'), disabled:e.getAttribute('aria-disabled'), pos:e.getAttribute('aria-posinset'),
    total:e.getAttribute('aria-setsize'), box:e.dataset.opBounds?.split(',').map(Number)}))`);
  const named=async name=>footprint(await list(),name);
  const selected=()=>get(base,'/api/mcp/selection');
  const document=async()=> (await get(base,'/api/mcp/document')).document;
  const rows=async()=> (await list()).filter(e=>e.role==='treeitem' && e.pos);
  const receipt=()=>b.js(`({focus:document.activeElement.getAttribute('aria-label'), id:document.activeElement.dataset.opA11yId,
    focusVisible:document.activeElement.matches(':focus-visible'), viewport:[innerWidth,innerHeight,devicePixelRatio]})`);
  const raster=async name=>{
    await delay(175); await b.stable();
    const png=await b.shot();
    await writeFile(join(out,tag+'-'+name+'.png'),Buffer.from(png,'base64'));
    return screenPng(png);
  };
  const hit=async name=>{
    const control=await until(()=>named(name),'control '+name);
    assert(control.box?.length===4,name+' has a real render rect');
    await b.click(centre(control.box));
    return control;
  };
  const note=async name=>report.phases[name]={focus:await receipt(),rows:await rows(),
    zoom:viewerZoom(await list()),selection:(await selected()).selectedIds,
    footer:(await list()).filter(e=>/^Present$|^Export PDF$|^Export .*slides/.test(e.name||''))};

  await b.cdp('Page.enable'); await b.cdp('Network.enable'); await b.size(...view,2);
  const target=base+'/?theme=dark&locale=en-US';
  const nav=await b.cdp('Page.navigate',{url:target}); assert(!nav.errorText,nav.errorText);
  await until(()=>named('Sidebar'),'genuine editor loaded',20000);
  await b.js(`window.r60Input=[];for(const k of ['focusin','keydown','mousedown','mouseup','wheel','pointerdown','pointerup'])
    addEventListener(k,e=>r60Input.push({kind:k,at:e.timeStamp,trusted:e.isTrusted,key:e.key,x:e.clientX,y:e.clientY,dy:e.deltaY,
      target:e.target.getAttribute?.('aria-label'),id:e.target.dataset?.opA11yId,focus:document.activeElement.getAttribute('aria-label')}),true)`);
  if (!await named('Layers')) await hit('Sidebar');
  await until(()=>named('Layers'),'Layers rail');
  await hit('R48 B');
  await until(async()=> (await selected()).selectedIds.includes('r48-b'),'real document selection B');
  await hit('Slides');
  await delay(270);
  if (old) {
    await b.click([196,440]);
  } else if (!longer) {
    await hit('R48 B');
  }
  await b.move([500,141]);
  const startDoc=await document();
  const stored=await readFile(file);

  if (mode==='compact') {
    await raster('default'); await note('default');
    const visible=await rows();
    assert(visible[0].box[2]-visible[0].box[0]<300,'actual pane capped by editor geometry');
    assert(visible.every(e=>e.box[1]>=143&&e.box[3]<=view[1]-155),'visible slide rows fit above the footer');
    const present=await named('Present'), pdf=await named('Export PDF');
    assert(present.box[2]<pdf.box[0]&&size(present.box)[2]>=44&&size(pdf.box)[2]>=44);
    await b.key('Tab');
    await until(async()=> (await receipt()).focus==='Present','small window Tab → Present');
    await b.key('Tab');
    await until(async()=> (await receipt()).focus==='Export PDF','small window Tab → PDF');
    await b.key('Enter');
    await until(()=>named('Export all slides'),'small window PDF menu');
    const menu=(await list()).find(e=>e.role==='menu'&&e.name==='Export PDF');
    assert(menu.box[0]>=0&&menu.box[2]<=view[0]&&menu.box[1]>=0&&menu.box[3]<=view[1]);
    await raster('menu'); await note('menu');
    await b.key('Escape');
    await until(async()=> (await receipt()).focus==='Export PDF'&&!(await named('Export all slides')),'small window Esc restores focus');
    await b.click(centre(present.box));
    await until(()=>named('Exit presentation'),'small window enters real stage');
    await b.key('Escape');
    await until(async()=>!(await named('Exit presentation'))&&await named('Slides'),'small window returns');
    await note('return');
    assert.deepEqual(await document(),startDoc);
  } else if (longer) {
    const first=await rows();
    assert(first.some(r=>r.name==='R48 A')&&first.every(r=>r.total==='11'),'visible top of eleven-slide list');
    await raster('start');
    await note('start');
    const x=180,y=439;
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY:670,modifiers:0});
    const mid=await until(async()=>{const r=await rows();return r[0]?.name!=='R48 A'&&r;},'row leaves the clip by wheel');
    assert(mid.every(r=>r.box[1]>=143));
    const wheelImage=await raster('wheel');await note('wheel');
    const footerPoint=centre(footprint(report.phases.wheel.footer,'Present').box);
    await b.cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:footerPoint[0],y:footerPoint[1],deltaX:0,deltaY:120,modifiers:0});
    await b.stable();
    assert.deepEqual(await rows(),report.phases.wheel.rows,'the fixed footer does not scroll the underlying list');
    const trackX=first[0].box[2]+17;
    const handle=[];
    for(let y=144;y<view[1]-155;y++) {
      const [r,g,b]=wheelImage.pixel(trackX*2,y*2);
      if(r>=85&&r<=100&&Math.abs(r-g)<=3&&Math.abs(r-b)<=4) handle.push(y);
    }
    assert(handle.length>50,'visible thumb run under the pointer');
    const handleCenter=(handle[0]+handle.at(-1))/2;
    await b.drag([trackX,handleCenter],[trackX,view[1]-154]);
    report.scrollbar={x:trackX,handle:[handle[0],handle.at(-1)],drag:[handleCenter,view[1]-154]};
    await until(async()=> (await rows()).some(r=>r.name==='Slide 11'),'last row by scrollbar');
    await raster('end');await note('end');
    assert.deepEqual(report.phases.start.footer,report.phases.end.footer);
    assert.equal(report.phases.start.zoom,report.phases.end.zoom);
    assert.deepEqual(await document(),startDoc);
  } else {
    const initial=await raster('default');
    report.boxes=railPixels(initial,2);
    report.samples=Object.fromEntries([[16,130],[18,142],[28,205],[28,385],[28,545],[20,view[1]-132]].map(([x,y])=>[x+','+y,[...initial.pixel(2*x,2*y).slice(0,3)]]));
    await note('initial');
    const play=old?[100,view[1]-123]:centre((await named('Present')).box);
    if(!old) {
      const r=await rows();
      assert.deepEqual(r.map(e=>e.name),['R48 A','R48 C','R48 B']);
      for(const [i,e] of r.entries()) near(size(e.box),[20,155+164*i,354,160],0.01);
      near(report.boxes.A,[83,159,228,152]);
      near(report.boxes.C,[51,323,292,152]);
      near(report.boxes.B,[131,487,132,152]);
      assert.deepEqual(r.filter(e=>e.tab===0).map(e=>e.name),['R48 B']);
      assert.deepEqual(r.filter(e=>e.selected==='true').map(e=>e.name),['R48 B']);
      await b.move(centre(r[0].box));
      const hover=await raster('hover');
      assert.notDeepEqual(hover.pixel(56,410),initial.pixel(56,410));
      assert.deepEqual(hover.pixel(56,1090),initial.pixel(56,1090));
      await b.key('Tab');
      await until(async()=> (await receipt()).focus==='Present','Tab row → Present');
      await raster('keyboard');
      await b.key('Tab');
      await until(async()=> (await receipt()).focus==='Export PDF','Tab Present → Export PDF');
      await b.key('Enter');
      await until(async()=> (await receipt()).focus==='Export all slides','Enter opens real menu focus').catch(async error=>{
        await raster('unexpected-menu');
        throw Error(error.message+' '+JSON.stringify({focus:await receipt(),nodes:(await list()).filter(e=>/Export|Present|Canvas/.test(e.name)),events:(await b.js('r60Input')).slice(-15)}));
      });
      await note('menu'); await raster('menu');
      const menu=(await list()).find(e=>e.role==='menu'&&e.name==='Export PDF');
      near(size(menu.box),[196,view[1]-111,176,73],1);
      await b.key('Tab');
      await until(async()=> (await receipt()).focus==='Export selected slides (1)','menu Tab goes to selected');
      await b.key('Escape');
      await until(async()=> (await receipt()).focus==='Export PDF'&&!(await named('Export all slides')),'Escape returns to Export');
      assert.deepEqual((await selected()).selectedIds,['r48-b']);
      await note('escape');
      const allDownloads=join(scratch,'pdf-all'), selectedDownloads=join(scratch,'pdf-selected');
      await mkdir(allDownloads); await mkdir(selectedDownloads);
      await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:allDownloads});
      await b.key('Enter'); await until(async()=> (await receipt()).focus==='Export all slides','keyboard PDF all');
      await b.key('Enter');
      report.pdf.push(await download(allDownloads,3,tag+"-all.pdf"));
      await b.cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:selectedDownloads});
      await hit('Export PDF');
      await hit('Export selected slides (1)'); // below the rail, over the composer
      report.pdf.push(await download(selectedDownloads,1,tag+"-selected.pdf"));
      assert.deepEqual(report.pdf[0].mediaBoxes,[[0,0,630,420],[0,0,500,260],[0,0,260,300]]);
      assert.deepEqual(report.pdf[1].mediaBoxes,[[0,0,260,300]]);
      report.pdfResponses=b.events.filter(e=>e.method==='Network.responseReceived'&&e.params.response.url===base+'/api/export/pdf')
        .map(e=>({route:'/api/export/pdf',status:e.params.response.status}));
      assert.deepEqual(report.pdfResponses.map(e=>e.status),[200,200]);
    }
    await b.click(play);
    await until(()=>named('Exit presentation'),'Present enters actual Play');
    const stage=await raster('present');
    const ink=[...stage.pixel(view[0],view[1]).slice(0,3)];
    assert.deepEqual(ink,[69,187,137],'B pixels at the centre of the real stage');
    await b.key('Escape');
    await until(async()=>!(await named('Exit presentation'))&&await named('Slides'),'Esc returns to actual editor');
    await raster('return'); await note('return');
    assert.deepEqual((await selected()).selectedIds,['r48-b']);
    assert.deepEqual(await document(),startDoc);
    if(!old) {
      const r=await rows(), before=await document();
      const from=centre(r[0].box), to=centre(r[1].box);to[1]+=38;
      await b.drag(from,to,{mid:()=>raster('drag')});
      const reordered=await until(async()=> {
        const d=await document();return d.pages[0].children[0].id==='r48-c'&&d;
      },'persisted stage document order after drag');
      assert.deepEqual(reordered.pages[0].children.map(n=>n.id),[ids[1],ids[0],ids[2]]);
      assert.deepEqual(reordered.pages[0].children,[before.pages[0].children[1],before.pages[0].children[0],before.pages[0].children[2]]);
      await note('reordered');
      await b.key('z','KeyZ',primary);
      await until(async()=> JSON.stringify((await document()).pages)===JSON.stringify(before.pages),'one actual Undo');
      await note('undo');
    }
  }
  assert.equal(hash(await readFile(file)),hash(stored),'original scratch file untouched');
  report.trusted=await b.js('r60Input');
  assert(report.trusted.some(e=>e.kind==='mousedown'&&e.trusted));
  assert(report.trusted.some(e=>e.trusted&&(e.kind==='keydown'||e.kind==='wheel')));
  await writeFile(join(out,tag+'.json'),JSON.stringify(report,null,2)+'\n');
}
for (const view of views) for (const longer of mode==='verify'?[false,true]:[false]) {
  await withDaemon(bundle,longer,(base,file,tmp)=>withChrome(b=>run(b,base,file,tmp,view,longer)));
}
