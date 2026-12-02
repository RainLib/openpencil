#!/usr/bin/env node
// Compare the pinned bundle's live advances with isolated SkFont, SkParagraph
// and browser font probes. None of the isolated probes paints the document.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {bridgeResponses,readBridgeGraph,readPackageBridge,tapBridge} from '../../../tools/canvaskit-bridge-sources.mjs';
import {get,withDaemon} from '../r60-slides-rail/harness.mjs';
import {fontHash} from '../r108-long-word-wrap/matrix.mjs';
import {probes} from './probes.mjs';
import {sfnt} from './sfnt.mjs';

const [bundle,fontPath,output,bridgeSource]=process.argv.slice(2);
assert(bundle&&fontPath&&output,'Usage: node op-metrics.mjs PACKAGE PUBLIC_TTF OUT [BRIDGE_JS]');
const out=resolve(output), wasm=join(bundle,'op_host_web_bg.wasm');
const sha=b=>createHash('sha256').update(b).digest('hex');
const wasmSha256=sha(await readFile(wasm));
assert.equal(wasmSha256,'037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0');
const bytes=await readFile(fontPath);
assert.equal(sha(bytes),fontHash);
const shipped=await readPackageBridge(bundle);
const graph=bridgeSource?await readBridgeGraph(bridgeSource,shipped.entry.route):shipped;
const install="      bundledTypefaces.set(key, { tf, family: String(family || '') });";
tapBridge(graph,install,seam=>seam+`
      if(key==='inter'){
        const bytes=Uint8Array.from(arguments[1]);
        queueMicrotask(async()=>{
          try{
            const digest=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
            const sha256=Array.from(digest,b=>b.toString(16).padStart(2,'0')).join('');
            const cases=${JSON.stringify(probes)};
            const p=CK.TypefaceFontProvider.Make();
            p.registerFont(bytes,'R112 diagnostic');
            const api=Object.getOwnPropertyNames(CK.Font.prototype);
            const cssFaces=[];
            for(const opsz of [null,14,16,24,32]){
              const alias='R112 metrics '+(opsz??'auto');
              const face=new FontFace(alias,bytes,opsz===null?{}:{variationSettings:'"opsz" '+opsz});
              document.fonts.add(await face.load());
              cssFaces.push({alias,opsz,variationSettings:face.variationSettings});
            }
            const ctx=document.createElement('canvas').getContext('2d');
            const sf=(font,text)=>{
              const ids=font.getGlyphIDs(text), advances=Array.from(font.getGlyphWidths(ids)),
                b=font.getGlyphBounds(ids);
              const caret=[0];
              let right=0;
              for(const [i,w] of advances.entries()){
                right=Math.max(right,caret.at(-1)+b[i*4+2]);
                caret.push(caret.at(-1)+w);
              }
              return {advance:caret.at(-1),inkRight:right,caret};
            };
            const passage=(spec,opts)=>{
              const style=new CK.ParagraphStyle({
                disableHinting:opts.disableHinting,
                applyRoundingHack:opts.applyRoundingHack,
                textStyle:{fontFamilies:['R112 diagnostic'],fontSize:spec.size,letterSpacing:spec.tracking??0},
              });
              const builder=CK.ParagraphBuilder.MakeFromFontProvider(style,p);
              builder.addText(spec.text);
              const paragraph=builder.build();builder.delete();
              try{
                paragraph.layout(2048);
                const api=Object.getOwnPropertyNames(CK.Paragraph.prototype);
                const shapes=typeof paragraph.getShapedLines==='function'?paragraph.getShapedLines():null;
                const glyphs=Array.from(spec.text,(_,i)=>{
                  const g=paragraph.getGlyphInfoAt?.(i);
                  return g&&{range:g.graphemeClusterTextRange,box:Array.from(g.graphemeLayoutBounds??[])};
                });
                const result={intrinsic:paragraph.getMaxIntrinsicWidth(),longest:paragraph.getLongestLine(),
                  glyphs,api,shapes,wrap:[]};
                const layout=width=>{
                  paragraph.layout(width);
                  const metrics=paragraph.getLineMetrics();
                  const ranges=metrics.map(l=>[l.startIndex,l.endIndex]);
                  return {width,ranges,lines:ranges.map(([a,b])=>spec.text.slice(a,b)),h:paragraph.getHeight()};
                };
                for(const width of spec.widths??[]){
                  const raw=layout(width);
                  result.wrap.push({...raw,snapped:Number.isInteger(width)?raw:layout(Math.ceil(width))});
                }
                return result;
              }finally{paragraph.delete();}
            };
            const rows=cases.map(spec=>{
              const f=new CK.Font(tf,spec.size), skFont={default:sf(f,spec.text)};
              if(typeof f.setHinting==='function'&&CK.FontHinting?.None!==undefined){
                f.setHinting(CK.FontHinting.None);
                skFont.noHint=sf(f,spec.text);
              }
              if(typeof f.setLinearMetrics==='function'){
                f.setLinearMetrics(true);
                skFont.linear=sf(f,spec.text);
              }
              f.delete();
              const css=cssFaces.map(({alias,opsz,variationSettings})=>{
                ctx.font=spec.size+'px "'+alias+'"';
                ctx.letterSpacing=(spec.tracking??0)+'px';
                const measured=ctx.measureText(spec.text);
                return {opsz,variationSettings,advance:measured.width,inkRight:measured.actualBoundingBoxRight,
                  prefixes:Array.from(spec.text,(_,i)=>ctx.measureText(spec.text.slice(0,i+1)).width)};
              });
              const paragraph=Object.fromEntries([['default',false,true],['noHint',true,true],['unrounded',true,false]]
                .map(([id,disableHinting,applyRoundingHack])=>{
                  try{return [id,passage(spec,{disableHinting,applyRoundingHack})];}
                  catch(e){return [id,{error:String(e)}];}
                }));
              const bridgeRanges=typeof this.measureCanvasEmergencyRanges==='function'&&!spec.tracking
                ? (spec.widths??[]).map(w=>Array.from(this.measureCanvasEmergencyRanges(spec.text,'Inter',spec.size,Math.ceil(w))))
                : null;
              return {...spec,active:this.measureTextFamilyStyled(spec.text,'Inter',spec.size,400,false),skFont,css,paragraph,bridgeRanges};
            });
            p.delete();
            window.r112Metrics={sha256,api,rows};
          }catch(e){window.r112Metrics={error:String(e),stack:e.stack};}
        });
      }`);

await mkdir(out,{recursive:true});
const fixture=join(out,'fixture.op');
await writeFile(fixture,JSON.stringify({version:'1.0.0',pages:[{id:'r112',name:'Metric probe',children:[
  {type:'text',id:'t',name:'R112 fixture',x:30,y:60,content:'alignment',fontFamily:'Inter',fontSize:16,textGrowth:'auto'},
]}]},null,2)+'\n');
const font=sfnt(bytes);
const result={wasmSha256,bridgeSha256:sha(shipped.entry.original),...(bridgeSource?{
  inMemoryBridgeSha256:sha(graph.entry.original),
  inMemoryModulesSha256:Object.fromEntries(graph.files.map(file=>[file.route,sha(file.original)])),
}:{}),
  font:{sha256:fontHash,axes:font.axes,unitsPerEm:font.unitsPerEm},
  table:probes.map(s=>({id:s.id,...font.measure(s.text,s.size,s.tracking)}))};
await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
  assert.notEqual(new URL(base).port,'4310');
  await b.size(1298,1029,2);
  const jsResponses=bridgeResponses(graph,base,{overlay:Boolean(bridgeSource)});
  const fontUrl=new URL('/pkg/assets/fonts/Inter-VF.ttf',base).href;
  let cursor=b.events.length;
  const errors=[];
  const pump=setInterval(()=>{
    while(cursor<b.events.length){
      const e=b.events[cursor++];
      if(e.method!=='Fetch.requestPaused')continue;
      const {request,requestId}=e.params;
      const [body,type]=request.url===fontUrl?[bytes,'font/ttf']:[jsResponses.get(request.url),'application/javascript'];
      void b.cdp('Fetch.fulfillRequest',{requestId,responseCode:200,responseHeaders:[{name:'Content-Type',value:type}],
        body:Buffer.from(body).toString('base64')}).catch(e=>errors.push(e.message));
    }
  },10);
  try{
    await b.cdp('Fetch.enable',{patterns:[...jsResponses.keys(),fontUrl].map(urlPattern=>({urlPattern,requestStage:'Request'}))});
    await b.cdp('Page.navigate',{url:base+'/?locale=en-US&theme=dark'});
    result.active=await until(()=>b.js('window.r112Metrics').catch(()=>null),'registered-face metric probe',22000);
    assert.equal(result.active.error,undefined,result.active.stack);
    assert.equal(result.active.sha256,fontHash);
    if(bridgeSource)for(const spec of result.active.rows.filter(s=>!s.tracking)){
      assert.deepEqual(spec.bridgeRanges,spec.paragraph.unrounded.wrap.map(w=>w.snapped.ranges.flat()),
        spec.id+' uses the same ranges via the product bridge');
    }
    const {document}=await get(base,'/api/mcp/document');
    assert.equal(document.pages[0].children[0].content,'alignment');
    assert.equal(JSON.parse(await readFile(file,'utf8')).pages[0].children[0].textGrowth,'auto');
    assert.deepEqual(errors,[]);
    assert.equal(sha(await readFile(wasm)),wasmSha256,'read-only bundle remained unchanged');
  }finally{
    clearInterval(pump);
    await b.cdp('Fetch.disable');
  }
}),fixture);
await writeFile(join(out,'op-metrics.json'),JSON.stringify(result,null,2)+'\n');
console.log(JSON.stringify({wasmSha256,sizes:result.active.rows.length,fontApi:result.active.api}));
