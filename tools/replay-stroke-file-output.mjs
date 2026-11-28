// Optional R52 phase of replay-stroke-geometry-canvas.mjs. Measure actual
// downloads through the product File menu, not separately constructed HTTP.
import assert from 'node:assert/strict';
import {copyFile,mkdir,readFile,readdir,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {corners,strokePixels} from './replay-stroke-geometry-pixels.mjs';

export async function strokeFileOutputs({b,width,height,dpr,tag,work,out,fileChoice,inEditor,calibrate},mode){
  assert.ok(['observe','verify'].includes(mode));
  const {click,cdp,events,stable,shot,js,key,move}=b;
  const receipts={mode,pages:{}};
  const downloads=join(work,'r52-downloads');
  await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  const baseline=process.env.OPENPENCIL_R52_BASELINE;

  async function download(stage,fmt,local){
    const since=events.length;
    await fileChoice(/^Export image/);
    await stable();
    // ExportDialog is CanvasKit-painted and does not expose DOM buttons.
    // Center positions follow its static 392x236 CSS layout for this fixture.
    const x=(width-392)/2,y=(height-236)/2;
    await click([x+(fmt==='png'?52:268),y+84]);
    if(fmt==='png')await click([x+52+72*(dpr-1),y+152]);
    if(stage==='miter'&&fmt==='png'){
      await stable();
      await writeFile(join(out,tag+'-file-dialog.png'),Buffer.from(await shot(),'base64'));
    }
    await click([x+328,y+199]);
    const {name,path,raw}=await until(async()=>{
      const name=(await readdir(downloads)).find(n=>n.endsWith('.'+fmt));
      if(!name)return null;
      const path=join(downloads,name);
      // Chrome may expose its final filename before the bytes land.
      const raw=await readFile(path).catch(error=>{
        if(error.code==='ENOENT')return Buffer.alloc(0);
        throw error;
      });
      const complete=fmt==='png'?raw.length>=20&&raw.subarray(-8,-4).toString()==='IEND'
        :raw.toString().endsWith('</svg>');
      return complete?{name,path,raw}:null;
    },'actual '+fmt+' File download: '+stage,12000);
    await copyFile(path,join(out,`${tag}-file-${stage}.${fmt}`));
    await rm(path);
    let request=null;
    if(fmt==='png'){
      const call=events.slice(since).find(e=>e.method==='Network.requestWillBeSent'&&
        new URL(e.params.request.url).pathname==='/api/export/raster');
      const response=events.slice(since).find(e=>e.method==='Network.responseReceived'&&
        e.params.requestId===call?.params.requestId);
      assert.equal(response?.params.response.status,200);
      const post=JSON.parse(call.params.request.postData);
      assert.equal(post.format,'png');assert.equal(post.scale,dpr);
      assert.equal(post.selectedNodeId,local?'r50-join':undefined);
      request={status:200,format:post.format,scale:post.scale,node:post.selectedNodeId??null};
    }
    return {raw,name,request};
  }

  const sample=(decoded,offset,kind)=>{
    const d=kind==='local'? [12,12]:[42+offset,58+offset];
    // The local File PNG starts at outer top-left, so only page samples
    // include the two-pixel strip outside the Join's known bounding box.
    const p=corners(...d);
    const joinSample=kind==='local'
      ? strokePixels(decoded,dpr,[0,0,12,12],{})
      : strokePixels(decoded,dpr,p.box,p.points);
    const center=[d[0]+58,d[1]+45].map(n=>n*dpr);
    const interior=[...decoded.pixel(...center)];
    assert.deepEqual(interior,[204,204,204],'original fill remains inside the ring');
    return {join:joinSample,interior,dimensions:[decoded.width,decoded.height]};
  };

  async function renderSvg(bytes){
    const svg=bytes.toString();
    assert.ok(!/<image\b|data:image\//.test(svg),'pure vector fixture stays vector');
    assert.equal((svg.match(/fill-rule="evenodd"/g)??[]).length,mode==='verify'?1:0);
    assert.ok(svg.endsWith('</svg>'),'completed File SVG bytes');
    const data=await until(()=>js(`(async()=>{
      const img=new Image();const url=URL.createObjectURL(new Blob([${JSON.stringify(svg)}],{type:'image/svg+xml'}));
      try {
        await new Promise((resolve,reject)=>{img.onload=resolve;img.onerror=reject;img.src=url;});
        const canvas=document.createElement('canvas');canvas.width=img.naturalWidth*${dpr};canvas.height=img.naturalHeight*${dpr};
        canvas.getContext('2d').drawImage(img,0,0,canvas.width,canvas.height);return canvas.toDataURL().split(',')[1];
      } catch{return null;} finally{URL.revokeObjectURL(url);}
    })()`),'Chrome rasterizes the actual vector download');
    return screenPng(data);
  }

  const expected={miter:[255,255],round:[0,255],bevel:[0,0],reopened:[0,0]};
  async function documentedPlay(stage,stageProbes){
    const deck=process.env.OPENPENCIL_R52_PLAY==='deck';
    await key('Enter','Enter',2);
    await until(async()=>!await inEditor(),'Play takes over from the editor');
    await delay(320);
    if(deck){
      await key('1','Digit1'); // Deck actual size, after the entry handoff.
      await delay(320);
    }else{
      // Pick the painted Canvas segment, not the inferred Phone frame.
      await click([width/2+72,22]);
    }
    await move([25,45]);await stable();
    const data=await shot(),decoded=screenPng(data);
    await writeFile(join(out,`${tag}-play-${stage}.png`),Buffer.from(data,'base64'));
    const cal=calibrate(decoded),[x,y]=cal.origin;
    const p=corners(x+42,y+58);
    const joinSample=strokePixels(decoded,dpr,p.box,p.points);
    const {miterOnly,roundNotBevel,band,white}=joinSample.probes;
    assert.deepEqual([miterOnly,roundNotBevel,band,white],[...stageProbes,255,0]);
    const interior=[...decoded.pixel(Math.floor((x+100)*dpr),Math.floor((y+103)*dpr))];
    assert.deepEqual(interior,[204,204,204]);
    await key('Escape');
    await until(inEditor,'Escape restores the live editor');await stable();
    if(deck){
      // Deck returns to the actual selected board. Continue the File replay
      // in page scope and the editor's usual fitted posture.
      await key('Escape');await key('1','Digit1',8);await stable();
    }
    return {mode:deck?'Deck actual size':'Canvas',cal,join:joinSample,interior,escapeReturns:true};
  }
  return {receipts,
    async page(stage,canvas){
      const png=await download(stage,'png',false);
      const pngPixels=sample(screenPng(png.raw),0,'page');
      assert.deepEqual(pngPixels.dimensions,[252*dpr,240*dpr]);
      const svg=await download(stage,'svg',false);
      // Existing File SVG viewBox adds a 16px margin around the board.
      const svgPixels=sample(await renderSvg(svg.raw),16,'page');
      assert.deepEqual(svgPixels.dimensions,[284*dpr,272*dpr]);
      const stageProbes=mode==='verify'?expected[stage]:[255,255];
      for(const [fmt,data] of [['png',pngPixels],['svg',svgPixels]]){
        const {miterOnly,roundNotBevel,band,white}=data.join.probes;
        assert.deepEqual([miterOnly,roundNotBevel,band,white],[...stageProbes,255,0],fmt+' '+stage);
        assert.deepEqual(data.interior,canvas.interior);
      }
      if(mode==='verify'){
        assert.deepEqual(pngPixels.join.probes,canvas.primary.probes,'same independent corner probes');
        // Pixel phase at DPR1 need not align between CanvasKit and Skia.
        // At DPR2 this fixture is aligned. Compare the entire AA quadrant.
        if(dpr===2){
          const canvasRegion=canvas.primary.rows.flat();
          const aa=pngPixels.join.rows.flat().reduce((n,v,i)=>n+Math.abs(v-canvasRegion[i]),0);
          assert.ok(aa<=100,'device-aligned AA region difference '+aa);
          pngPixels.aaL1ToCanvas=aa;
        }
      }
      receipts.pages[stage]={png:{name:png.name,request:png.request,...pngPixels},svg:{name:svg.name,...svgPixels}};
      if(process.env.OPENPENCIL_R52_PLAY)receipts.pages[stage].play=
        await documentedPlay(stage,mode==='observe'?[0,255]:stageProbes);
    },
    async local(){
      const png=await download('round-local','png',true);
      const measured=sample(screenPng(png.raw),0,'local');
      assert.deepEqual(measured.dimensions,[168*dpr,122*dpr]);
      const svg=await download('round-local','svg',true);
      assert.ok(!/fill-rule="evenodd"|<image\b/.test(svg.raw.toString()));
      if(baseline){
        for(const [fmt,file] of [['png',png],['svg',svg]])assert.deepEqual(file.raw,
          await readFile(join(baseline,`${tag}-file-round-local.${fmt}`)),'selected original '+fmt+' bytes');
      }
      receipts.local={name:png.name,request:png.request,...measured,
        checkedExactBaseline:!!baseline};
    },
  };
}
