#!/usr/bin/env node
// The R105 trace seam, with fixed-width input across the Pen matrix. Nothing
// in the actual package, daemon binary or original document is rewritten.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {bridgeResponses,bridgeSeamOwner,readPackageBridge,tapBridge,traceCanvas} from '../../../tools/canvaskit-bridge-sources.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {fontHash,matrix} from './matrix.mjs';
import {candidateLines} from './expectations.mjs';
import {inkToRight} from './raster.mjs';
import {r112Matrix} from '../r112-wrap-metric/candidate-specs.mjs';

const [pkg,fontPath,output,...flags]=process.argv.slice(2);
assert(pkg&&fontPath&&output&&flags.every(flag=>['--observe','--r112'].includes(flag)),
  'Usage: node openpencil.mjs PACKAGE PEN_INTER_TTF OUTPUT [--observe] [--r112]');
const observe=flags.includes('--observe'), r112=flags.includes('--r112'), out=resolve(output);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const font=await readFile(fontPath);
assert.equal(sha(font),fontHash,'verify the Pen response used for the matched control');
const wasm=join(pkg,'op_host_web_bg.wasm');
const wasmSha256=sha(await readFile(wasm));
const graph=await readPackageBridge(pkg);
const replace=(source,seam,edit)=>{
  assert.equal(source.split(seam).length,2,`trace seam ${seam}`);
  return source.replace(seam,()=>edit(seam));
};
const normal=r112?r112Matrix.map(s=>({...s,widths:s.widths.filter(Number.isInteger)})):matrix;
// The current web W input filters its decimal point. Seed these rows in the
// disposable .op so the replay can verify the actual fractional geometry.
const decimals=r112?r112Matrix.flatMap(s=>s.widths.filter(w=>!Number.isInteger(w)).map(w=>({
  ...s,id:s.id+'-seed-'+w,originId:s.id,seeded:w,widths:[w],
}))):[];
const specs=[...normal,...decimals].map((spec,i)=>({size:16,...spec,x:32+(i%2)*325,y:65+Math.floor(i/2)*112}));
const probes=['Text for','Text for ','Text for a','alignment','alignme','alignmen','nt','t',
  'X alignm','X alignme','re-','re-align','re-alignment','Studio notes','Studio notes ',...specs.map(s=>s.text)];
const drawStart='    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {';
const drawEnd='    drawShapedText(t, family, x, y, sz, weight, italic, r, g, b, a) {';
const install="      bundledTypefaces.set(key, { tf, family: String(family || '') });";
tapBridge(graph,install,seam=>seam+`
      if (key==='inter') {
        const copied=Uint8Array.from(bytes);
        queueMicrotask(async()=>{
          const bytes=new Uint8Array(await crypto.subtle.digest('SHA-256',copied));
          const sha256=Array.from(bytes,b=>b.toString(16).padStart(2,'0')).join('');
          const strings=${JSON.stringify(probes)};
          const measure=advance=>Object.fromEntries(strings.map(t=>[t,advance(t)]));
          const advance=measure(t=>this.measureTextFamilyStyled(t,'Inter',16,400,false));
          // Isolated diagnostics only. Keep the actual draw/measure face untouched.
          const face=new FontFace('R108 matched bytes',copied,{weight:'400',style:'normal'});
          document.fonts.add(await face.load());
          const ctx=document.createElement('canvas').getContext('2d');
          ctx.font='16px "R108 matched bytes"';
          const css=measure(t=>ctx.measureText(t).width);
          const diagnostic=new CK.Font(tf,16);
          let subpixel=null;
          if (diagnostic.setSubpixel) {
            diagnostic.setSubpixel(true);
            subpixel=measure(t=>runWidth(diagnostic,t));
          }
          diagnostic.delete();
          window.r108Font={sha256,advance,css,subpixel};
        });
      }`);
tapBridge(graph,'    beginFrame() {',seam=>seam+'\n      window.r108Frame=[];');
tapBridge(graph,'      surface.flush();',seam=>seam+'\n      window.r108Paint=window.r108Frame;');
const textModule=bridgeSeamOwner(graph,drawStart), bridge=textModule.source;
const start=bridge.indexOf(drawStart),end=bridge.indexOf(drawEnd);
const trace=replace(bridge.slice(start,end),'      }\n    },\n',()=>`      }
      if (family==='Inter' && familyEntry.key==='bundled:inter' && (sz===16||sz===24)) {
        const m=${traceCanvas}.getTotalMatrix(), dpr=window.devicePixelRatio;
        const screen=[(m[0]*x+m[1]*y+m[2])/dpr,(m[3]*x+m[4]*y+m[5])/dpr];
        const list=window.r108Frame;
        if(list&&list.length<9000)list.push({text:t,x,y,advance:cx-x,screen,scale:Math.hypot(m[0],m[3])/dpr});
      }
    },\n`);
textModule.source=bridge.slice(0,start)+trace+bridge.slice(end);

const fixture={version:'1.0.0',pages:[{id:'r108-page',name:'Wrap matrix',children:specs.map(({id,x,y,text,size,seeded})=>({
  type:'text',id,name:'R108 '+id,x,y,content:text,textGrowth:seeded===undefined?'auto':'fixed-width',fontFamily:'Inter',fontSize:size,
  ...(seeded===undefined?{}:{width:seeded}),
  fill:[{type:'solid',color:'#FFFFFF'}],
}))}]};
await mkdir(out,{recursive:true});
const source=join(out,'fixture.op');
await writeFile(source,JSON.stringify(fixture,null,2)+'\n');
const result={wasmSha256,bridgeSha256:sha(graph.entry.original),textBridgeSha256:sha(textModule.original),
  mode:observe?'observe':'verify',matrix:r112?'r112':'r108',cases:[]};
const write=()=>writeFile(join(out,'openpencil.json'),JSON.stringify(result,null,2)+'\n');
const close=(a,b,label)=>assert.ok(Math.abs(a-b)<0.003,`${label}: ${a} != ${b}`);

await withDaemon(pkg,false,(base,file)=>withChrome(async b=>{
  assert.notEqual(new URL(base).port,'4310');
  await b.size(1298,1029,2);
  const jsResponses=bridgeResponses(graph,base);
  const fontUrl=new URL('/pkg/assets/fonts/Inter-VF.ttf',base).href;
  let inspected=b.events.length;
  const errors=[];
  const requests=setInterval(()=>{
    while(inspected<b.events.length){
      const e=b.events[inspected++];
      if(e.method!=='Fetch.requestPaused')continue;
      const {request,requestId}=e.params;
      const [body,type]=request.url===fontUrl?[font,'font/ttf']:[jsResponses.get(request.url),'application/javascript'];
      void b.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,responseHeaders:[{name:'Content-Type',value:type}],
        body:Buffer.from(body).toString('base64')}).catch(e=>errors.push(e.message));
    }
  },10);
  try{
    await b.cdp('Fetch.enable',{patterns:[...jsResponses.keys(),fontUrl].map(urlPattern=>({urlPattern,requestStage:'Request'}))});
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(()=>{
      window.r108Inputs=[];
      for(const type of ['pointerdown','keydown','beforeinput'])document.addEventListener(type,e=>{
        if(e.isTrusted)window.r108Inputs.push({type,key:e.key??null,data:e.data??null,
          at:e.clientX?[e.clientX,e.clientY]:null,target:e.target.id||e.target.tagName});
      },true);
    })()`});
    await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
    const doc=async()=> (await get(base,'/api/mcp/document')).document;
    const node=(d,id)=>d.pages[0].children.find(n=>n.id===id);
    const when=(id,pred,label)=>until(async()=>{
      const n=node(await doc(),id);return n&&pred(n)&&n;
    },label,9000);
    const ui=()=>b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'),e=>({
      id:e.dataset.opA11yId, label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      selected:e.getAttribute('aria-selected'),box:e.dataset.opBounds.split(',').map(Number)
    }))`);
    const by=async id=>(await ui()).find(e=>e.id===String(id));
    const mid=({box:[l,t,r,d]})=>[(l+r)/2,(t+d)/2];
    const row=async id=>(await ui()).find(e=>e.role==='treeitem'&&e.label==='R108 '+id);
    const select=async id=>{
      const e=await until(()=>row(id).catch(()=>null),'actual layer '+id,20000);
      await b.click(mid(e));
      await until(async()=> (await row(id))?.selected==='true',id+' is selected');
    };
    const pane=()=>until(()=>by(2000),'live Text inspector');
    const modes=async index=>{
      const {box:[x,y]}=await pane();return [x+16+(index+.5)*191/3,y+394];
    };
    const undo=()=>b.key('z','KeyZ',2);
    const clearPaint=()=>b.js('window.r108Paint=[]');
    const painted=async spec=>{
      await b.stable();
      const rows=await until(async()=>{
        const list=(await b.js('window.r108Paint||[]')).filter(r=>r.x===spec.x&&r.y>spec.y&&r.y<spec.y+98);
        return list.length&&[...new Map(list.map(r=>[r.y,r])).values()].sort((a,b)=>a.y-b.y);
      },spec.id+' actual draw');
      assert(rows.every(r=>r.scale===1),'the comparison uses 100% zoom');
      return rows;
    };
    const assure=async(spec,width)=>when(spec.id,n=>n.content===spec.text&&n.fontFamily==='Inter'&&
      n.fontSize===spec.size&&!Object.hasOwn(n,'height')&&(width===null?n.textGrowth==='auto'&&!Object.hasOwn(n,'width'):
        n.textGrowth==='fixed-width'&&typeof n.width==='number'&&Math.fround(n.width)===Math.fround(width)),
      spec.id+' authored axes at W'+width).catch(async error=>{
        throw new Error(error.message+': '+JSON.stringify(node(await doc(),spec.id)),{cause:error});
      });
    const freeze=async(spec,width,rows)=>{
      const before=await assure(spec,width);
      await b.click(await modes(2));
      const fixed=await when(spec.id,n=>n.textGrowth==='fixed-width-height',spec.id+' Fixed size');
      await undo();
      const after=await assure(spec,width);
      assert.deepEqual(after,before,'one Undo restores the original automatic axes and text');
      const [baseline,linePitch]=spec.size===24?[23,29]:[16,19];
      const legacyFraction=r112&&observe&&width!==null&&!Number.isInteger(width);
      if(!legacyFraction)close(fixed.height,linePitch*rows.length,spec.id+' measured height versus painted lines');
      if(width===null)close(fixed.width,rows[0].advance,spec.id+' R105 intrinsic width');
      else close(fixed.width,width,spec.id+' Fixed size width in scene precision');
      if(!legacyFraction)for(const [i,line] of rows.entries()){
        close(line.y-spec.y,baseline+i*linePitch,spec.id+' actual paint baseline');
      }
      return {width:fixed.width,height:fixed.height,authored:{width:before.width??null,height:before.height??null}};
    };
    let lastInput=0;
    const sample=async(spec,width,phase)=>{
      const rows=await painted(spec);
      const name=spec.id+'-'+(phase??width??'auto');
      const [x,y]=rows[0].screen;
      const captureWidth=width??Math.ceil(rows[0].advance);
      const pitch=spec.size===24?29:19;
      const {data}=await b.cdp('Page.captureScreenshot',{format:'png',clip:{x:x-8,y:y-24,
        width:Math.max(105,captureWidth+34),height:rows.length*pitch+24,scale:1}});
      await writeFile(join(out,name+'.png'),Buffer.from(data,'base64'));
      const measured=await freeze(spec,width,rows);
      const trusted=await b.js(`window.r108Inputs.slice(${lastInput})`);
      lastInput+=trusted.length;
      result.cases.push({id:spec.originId??spec.id,request:width,measured,rows,screenshot:name+'.png',
        ...(spec.seeded===undefined?{}:{widthSource:'fixture'}),
        ...(phase?{phase}:{}),ink:spec.size===16?inkToRight(data,captureWidth,rows.length):null,trusted});
      await write();
      console.log(name,measured.width,measured.height,rows.map(r=>r.text).join('|'));
    };
    await select(specs[0].id);
    result.font=await until(()=>b.js('window.r108Font'),'the actual registered Inter bytes and backend advances',16000);
    assert.equal(result.font.sha256,fontHash);
    for(const [i,spec] of specs.entries()){
      if(i>0)await select(spec.id);
      if(spec.seeded!==undefined){
        await sample(spec,spec.seeded);
        continue;
      }
      await sample(spec,null);
      await b.click(await modes(1));
      await when(spec.id,n=>n.textGrowth==='fixed-width',spec.id+' Auto height');
      const {box:[left,top]}=await pane();
      for(const width of spec.widths){
        await clearPaint();
        await b.click([left+67,top+326]);
        await until(()=>b.js('document.activeElement.id==="op-ime-input"'),'live W input');
        await b.key('a','KeyA',2);
        await b.cdp('Input.insertText',{text:String(width)});
        await b.key('Enter');
        await assure(spec,width);
        await sample(spec,width);
      }
    }
    const edited=r112?{...specs.find(s=>s.id==='alignment16'),text:'alignmen'}:null;
    if(edited){
      const width=edited.widths.at(-1);
      await select(edited.id);
      const [line]=await painted(edited);
      const point=[line.screen[0]+10,line.screen[1]-7];
      await b.click(point);
      await b.click(point,{clicks:2});
      await until(()=>b.js('document.activeElement.id==="op-ime-input"'),'inline edit via real double-click');
      await clearPaint();
      await b.key('a','KeyA',2);
      await b.cdp('Input.insertText',{text:edited.text});
      await assure(edited,width);
      await select(edited.id);
      await sample(edited,width,'after-edit');
      assert(result.cases.at(-1).trusted.some(e=>e.type==='beforeinput'&&e.data===edited.text));
    }
    const since=b.events.length;
    await b.click(mid(await until(()=>by(43540),'real File menu')));
    await b.click(mid(await until(async()=> (await ui()).find(e=>e.role==='menuitem'&&e.label==='Save'),'real Save')));
    const saved=await until(()=>b.events.slice(since).find(e=>e.method==='Network.responseReceived'&&
      new URL(e.params.response.url).pathname==='/api/file/save'),'Save receipt');
    assert.equal(saved.params.response.status,200);
    const disk=JSON.parse(await readFile(file,'utf8'));
    result.saved=specs.map(spec=>{
      const n=node(disk,spec.id);
      assert.equal(n.content,edited?.id===spec.id?edited.text:spec.text);
      assert.equal(n.fontFamily,'Inter');
      assert.equal(n.width,spec.widths.at(-1),'Save keeps the authored number, including decimal fixtures');
      assert.equal(n.textGrowth,'fixed-width');
      assert.ok(!Object.hasOwn(n,'height'),'Save must leave H automatic');
      return {id:n.id,width:n.width,autoHeight:true};
    });
    assert.deepEqual(errors,[]);
    result.finalWasmSha256=sha(await readFile(wasm));
    await write();
    assert.equal(result.finalWasmSha256,wasmSha256,'the read-only package stayed fixed');
    if(!observe){
      for(const row of result.cases){
        const spec=specs.find(s=>s.id===row.id);
        const expected=r112?(row.phase==='after-edit'?[edited.text]:row.request===null?[spec.text]:spec.ranges[row.request]):
          candidateLines(row.id,row.request);
        if(expected)assert.deepEqual(row.rows.map(line=>r112?line.text:line.text.trimEnd()),expected,
          `${row.id} W${row.request??'Auto'} actual painted lines (not just H)`);
      }
    }
  }finally{
    clearInterval(requests);
    await b.cdp('Fetch.disable');
  }
}),source);
