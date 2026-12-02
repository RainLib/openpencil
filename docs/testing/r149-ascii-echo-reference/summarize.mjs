// Reduce the trusted UI receipts and their actual screenshots. No external
// files, browser state or shader programs are needed for this verification.
import assert from 'node:assert/strict';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {png} from './png.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {sha} from '../r124-gradient-inspector/browser.mjs';

const [wideDir,narrowDir,out,imageDir]=process.argv.slice(2);
assert(wideDir&&narrowDir&&out,'Usage: node summarize.mjs WIDE NARROW OUT [IMAGE]');
await mkdir(out,{recursive:true});
const dpr=2;
const frame=[147,232,297,243],outside=[77,317,30,57];
const rgb=[0,74,37];
const distance=(a,b)=>Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1]),Math.abs(a[2]-b[2]));
const uniforms=node=>Array.isArray(node?.effect)?node.effect.at(-1).uniforms??{}:null;
const sel=rows=>rows.filter(x=>x.selected==='true').map(x=>x.label);
const selectedMode=p=>Object.entries(p?.modes??{}).find(([,m])=>m.attrs['aria-pressed']==='true')?.[0]??null;
const meta=raw=>!raw?null:({
  tag:raw.tag,box:raw.box,value:raw.value,selection:raw.selection,label:raw.label||null,
  attrs:raw.attrs,tab:raw.tab,hasHit:raw.hasHit,pointerEvents:raw.pointerEvents,
});
const field=(p,n)=>p?.inputs[n]?.field??p?.swatches[n]?.input??null;
const clip=(p,n)=>{const input=field(p,n);return input&&meta(input);};
const safe=value=>JSON.parse(JSON.stringify(value).replace(/file:\/\/\/[a-f0-9-]+\//g,'file:///<scratch>/'));
const rawNode=n=>({sha256:sha(JSON.stringify(n)),node:safe(n)});
const tags=['rows-low','rows-high','rows-escape','speed-zero','source-object','source-background'];

function compare(a,b,box) {
  const [x,y,w,h]=box.map(v=>v*dpr);
  let changed=0,max=0;
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++){
    const diff=distance(a.pixel(i,j),b.pixel(i,j));
    changed+=diff>2;max=Math.max(max,diff);
  }
  return {changed,max};
}

function features(img) {
  // Only the default cyan-on-green scratch output. Count
  // 4-connected non-paper clusters, not logical glyphs or shader cells.
  const [x,y,w,h]=frame.map(v=>v*dpr);
  const mask=new Uint8Array(w*h);
  let accentPixels=0;
  for(let j=0;j<h;j++)for(let i=0;i<w;i++) {
    const v=distance(img.pixel(x+i,y+j),rgb)>8;
    mask[j*w+i]=Number(v);accentPixels+=v;
  }
  const widths=[],heights=[],areas=[];
  for(let k=0;k<mask.length;k++){
    if(!mask[k])continue;
    const pending=[k], lo=[k%w,Math.floor(k/w)],hi=[...lo];
    mask[k]=0;
    for(let i=0;i<pending.length;i++){
      const p=pending[i],px=p%w,py=Math.floor(p/w);
      lo[0]=Math.min(lo[0],px);lo[1]=Math.min(lo[1],py);
      hi[0]=Math.max(hi[0],px);hi[1]=Math.max(hi[1],py);
      for(const q of [px>0?p-1:-1,px+1<w?p+1:-1,py>0?p-w:-1,py+1<h?p+w:-1]){
        if(q<0||!mask[q])continue;
        mask[q]=0;pending.push(q);
      }
    }
    if(pending.length>=4){
      widths.push(hi[0]-lo[0]+1);heights.push(hi[1]-lo[1]+1);areas.push(pending.length);
    }
  }
  const median=v=>v.length?v.sort((a,b)=>a-b)[Math.floor(v.length/2)]:null;
  return {accentPixels,clusters:areas.length,
    medianDeviceWidth:median(widths),medianDeviceHeight:median(heights),medianDeviceArea:median(areas)};
}

async function lane(root,name){
  const r=JSON.parse(await readFile(join(root,'raw.json'),'utf8'));
  assert(!r.error,r.error);
  assert.deepEqual(r.view,name==='wide'?[1298,1029,2]:[760,760,2]);
  assert.equal(r.network.serviceOrProviderResponses,0);
  assert(r.network.responses.some(([,p,status])=>p.endsWith('/ascii-echo.glsl')&&status===200));
  const original=r.fixture.node, base=r.baseline.node;
  assert.deepEqual(sel(r.baseline.layers),['R144 Frame']);
  assert.deepEqual(base.children,original.children);
  assert.deepEqual(base.effect[0],original.effect);
  assert.equal(base.fill,original.fill);
  assert.deepEqual(base.effect.map(e=>e.type),['shadow','shader']);
  assert.deepEqual(r.final,base);
  assert.deepEqual(r.text.node,base.children.find(n=>n.type==='text'));
  assert.deepEqual(r.vector.node,base.children.find(n=>n.type==='rectangle'));
  assert.deepEqual(sel(r.text.layers),['ECHO 144']);
  assert.deepEqual(sel(r.vector.layers),['R144 Vector']);
  assert.equal(r.shots.open.zoom,'100%');
  const {open, ...panes}=r.pane, byTag=Object.fromEntries(r.trials.map(t=>[t.tag,t]));
  assert.equal(open.inputs.Rows.field.attrs.type,'text');
  assert(!open.inputs.Rows.field.hasHit);
  assert.deepEqual(open.inputs.Rows.row.box.slice(2),[191,24]);
  assert.equal(selectedMode(open),'Background');
  assert.equal(byTag['rows-low'].focus.clicked.label,'Rows');
  assert.deepEqual(byTag['rows-low'].focus.clicked.selection,[0,2]);
  for(const tag of tags)assert(byTag[tag],tag);
  const value=tag=>uniforms(byTag[tag].node);
  assert.equal(uniforms(base).u_rows,68.08);
  for(const [tag,rows] of [['rows-low',24],['rows-high',112],['rows-escape',112]])
    assert.deepEqual(value(tag),{...uniforms(base),u_rows:rows});
  assert.equal(panes['rows-low'].focus.tag,'BODY');
  assert.equal(panes['rows-high'].focus.label,'Key');
  assert.deepEqual(panes['rows-high'].focus.selection,[0,4]);
  assert.equal(panes['rows-escape-draft'].focus.value,'39');
  assert(panes['rows-escape'].open&&panes['rows-escape'].inputs.Rows.field.value==='112');
  assert(!panes['pane-escape'].open);
  assert.equal(value('speed-zero').u_speed,0);
  assert.equal(value('source-object').u_backdrop,'pencil:object');
  assert.deepEqual(value('source-background'),value('speed-zero'));
  if(r.undos)for(const [tag,node] of [['undo-high',byTag['rows-low'].node],['undo-low',base],
    ['undo-background',byTag['source-object'].node],['undo-object',byTag['speed-zero'].node],['undo-speed',base]])
    assert.deepEqual(r.undos[tag],node);
  if(name==='wide'){
    for(const [tag,v,display] of [['rows-no-typing',68.08,'68'],['rows-fractional',42.75,'43'],
      ['rows-below',16,'16'],['rows-above',140,'140'],['rows-invalid',68.08,'68']]){
      assert.equal(value(tag).u_rows,v);
      assert.equal(panes[tag].inputs.Rows.field.value,display);
    }
  }
  const trusted=r.events.filter(e=>e.kind==='keydown'&&['Escape','z','Z','Tab','Enter'].includes(e.key)
    ||e.kind==='beforeinput'&&e.data!=null||e.kind==='click'&&['Image','Object','Background'].includes(e.command));
  for(const v of ['24','112','39','0'])assert(trusted.some(e=>e.kind==='beforeinput'&&e.data===v));
  const images=new Map();
  const read=async(tag,hash=r.shots[tag]?.pngSha256)=>{
    if(images.has(tag))return images.get(tag);
    const bytes=await readFile(join(root,tag+'.png'));
    assert.equal(sha(bytes),hash,tag+' original screenshot digest');
    const image=screenPng(bytes.toString('base64'));
    assert.deepEqual([image.width,image.height],r.view.slice(0,2).map(v=>v*dpr));
    images.set(tag,image);return image;
  };
  const motion={},batches={};
  for(const [tag,shots] of Object.entries(r.motion)){
    const images=await Promise.all(shots.map(s=>read(s.file.slice(0,-4),s.sha)));
    batches[tag]=images;
    motion[tag]={elapsedMs:shots.map(s=>s.elapsedMs),hashes:shots.map(s=>s.sha),
      within:images.slice(0,-1).map((p,i)=>compare(p,images[i+1],frame)),
      outside:images.slice(0,-1).map((p,i)=>compare(p,images[i+1],outside)),
      ...(['base','rows-low','rows-high'].includes(tag)?{clusters:images.map(features)}:{})};
    assert(motion[tag].outside.every(m=>m.max===0),'outside region is stable during sampling');
  }
  const cross={};
  for(const [a,b] of [['base','rows-low'],['rows-low','rows-high'],['base','speed-zero'],
    ['speed-zero','source-object'],['source-object','source-background'],['speed-zero','source-background']]){
    const pairs=batches[a].flatMap(p=>batches[b].map(q=>compare(p,q,frame).changed)).sort((x,y)=>x-y);
    cross[a+' → '+b]={min:pairs[0],median:pairs[4],max:pairs[8]};
    assert(batches[a].every(p=>batches[b].every(q=>compare(p,q,outside).max===0)));
  }
  assert(motion['speed-zero'].within.every(x=>x.changed>0),'observed Speed zero is not a total pause');
  assert(cross['speed-zero → source-object'].min>cross['speed-zero → source-background'].max,
    'sampler mode produces a larger visible change than returning to Background');
  const draftPaint={};
  for(const [tag,prior] of [['rows-low','base'],['rows-high','rows-low'],['rows-escape','rows-high']]){
    const img=await read(tag+'-draft');
    draftPaint[tag]={clusters:features(img),vsPrior:Math.min(...batches[prior].map(p=>compare(p,img,frame).changed)),
      outside:compare(batches[prior][0],img,outside)};
  }
  const otherPaint={};
  for(const tag of ['key','gain','shimmer','stars','echo','use-paper','source-color','ink','paper','speed-fast','rows-scrub-held','rows-scrub-up','undo-scrub']){
    if(!r.shots[tag])continue;
    const img=await read(tag);
    const changes=batches.base.map(p=>compare(p,img,frame).changed).sort((a,b)=>a-b);
    otherPaint[tag]={vsDefault:[changes[0],changes[2]],outside:compare(batches.base[0],img,outside)};
  }

  const entry=t=>{
    const d=panes[t.tag+'-draft'], p=t.after??panes[t.tag];
    const a=uniforms(t.node), before=t.before;
    const delta=Object.fromEntries([...new Set([...Object.keys(a),...Object.keys(before)])]
      .filter(k=>!Object.is(a[k],before[k])).map(k=>[k,a[k]??null]));
    return {
      input:t.input,value:t.value,key:t.key,point:t.point??t.focus?.point,
      clickedFocus:meta(t.focus?.clicked??t.focus),draft:meta(d?.focus),
      field:clip(p,t.input),afterFocus:meta(p?.focus),open:p?.open,
      mode:t.mode,fromMode:t.beforeMode,currentMode:t.afterMode,
      gesture:t.gesture,held:t.held,released:t.released,
      delta,afterUniforms:a,rawSha:sha(JSON.stringify(t.node)),
      ...(t.undo?{undo:rawNode(t.undo.node),redo:rawNode(t.redo.node)}:{}),
      ...(t.file?{file:t.file}:{}),
    };
  };
  const receipt={viewport:r.view,whenUtc:r.capturedAt,browser:r.browser,zoom:r.shots.open.zoom,
    base:rawNode(base),finalSha256:sha(JSON.stringify(r.final)),
    children:{text:rawNode(r.text.node),vector:rawNode(r.vector.node)},
    network:{staticResponses:r.network.responses.length,blocked:r.network.blockedCount,
      serviceOrProviderResponses:r.network.serviceOrProviderResponses},
    pane:{scrollBox:open.pane.box,scrollHeight:open.pane.scrollHeight,visibleHeight:open.pane.clientHeight,
      openingFocus:meta(open.focus),fileField:meta(open.fields.find(f=>f.attrs.placeholder==='Shader path or URL')),
      initialMode:selectedMode(open),modes:Object.fromEntries(Object.entries(open.modes).map(([k,v])=>[k,meta(v)])),
      numberRows:Object.fromEntries(Object.entries(open.inputs).map(([k,v])=>[k,{box:v.row.box,field:meta(v.field),idleHit:meta(v.hit[2])}])),
      colors:Object.fromEntries(Object.entries(open.swatches).map(([k,v])=>[k,{box:v.row.box,hex:meta(v.input),swatch:meta(v.button)}])),
      imageMode:panes['source-image']&&{selection:selectedMode(panes['source-image']),
        caption:panes['source-image'].panelCaption,fields:panes['source-image'].fields.map(meta)},
    },
    trials:r.trials.map(entry),escapes:{draft:{open:true,rows:112},pane:{open:false,selection:r.shots['pane-escape'].name.value}},
    undo:r.undos&&Object.fromEntries(Object.entries(r.undos).map(([k,v])=>[k,{uniforms:uniforms(v),sha256:sha(JSON.stringify(v))}])),
    motion,cross,draftPaint,otherPaint,
    sampledScreens:Object.fromEntries(Object.entries(r.shots).map(([tag,o])=>[tag,o.pngSha256])),
    trustedInput:trusted.filter(e=>['24','112','39','0'].includes(e.data)||e.key==='Tab'),
  };
  return {receipt,read};
}

async function sheet(name,rows) {
  const gap=8,tiles=[];
  let top=0,width=0;
  for(const row of rows){
    let left=0,height=0;
    for(const [lane,tag,box] of row){
      const [sx,sy,w,h]=box.map(v=>v*dpr),image=await lane.read(tag);
      assert(sx>=0&&sy>=0&&sx+w<=image.width&&sy+h<=image.height);
      tiles.push({left,top,sx,sy,w,h,image});
      left+=w+gap;height=Math.max(height,h);
    }
    width=Math.max(width,left-gap);top+=height+gap;
  }
  const bytes=png(width,top-gap,(x,y)=>{
    const t=tiles.find(t=>x>=t.left&&x<t.left+t.w&&y>=t.top&&y<t.top+t.h);
    return t?t.image.pixel(t.sx+x-t.left,t.sy+y-t.top):[64,65,70];
  });
  await writeFile(join(out,name+'.png'),bytes);
  return sha(bytes);
}

async function imageProof(dir) {
  const r=JSON.parse(await readFile(join(dir,'raw.json'),'utf8'));
  assert(!r.error,r.error);
  assert.equal(r.network.serviceOrProviderResponses,0);
  const a=r.image;
  assert.deepEqual(a.picker.events.map(e=>[e.kind,e.trusted,e.files[0][0]]),
    [['input',true,'r149-checker.png'],['change',true,'r149-checker.png']]);
  const bytes=await readFile(join(dir,a.generated.name));
  assert.equal(sha(bytes),a.generated.sha256);
  assert.match(uniforms(a.after).u_backdrop,/\/images\/r149-checker\.png$/);
  assert.deepEqual(a.undo,a.imageMode,'one Undo restores empty Image binding');
  assert.equal(uniforms(a.undo).u_backdrop,'');
  const shot=async tag=>{
    const bytes=await readFile(join(dir,tag+'.png'));
    assert.equal(sha(bytes),r.shots[tag].pngSha256);
    return screenPng(bytes.toString('base64'));
  };
  const [empty,picked,undone]=await Promise.all(['image-mode-empty','image-after-choose','image-undo'].map(shot));
  const paint={applied:compare(empty,picked,frame),undo:compare(picked,undone,frame),
    outside:compare(empty,picked,outside)};
  assert(paint.applied.changed>1000&&paint.outside.max===0);
  return {read:shot,receipt:{viewport:r.view,whenUtc:r.capturedAt,generated:a.generated,picker:a.picker,
    pathField:meta(a.pathField),upload:meta(a.acceptor),images:[rawNode(a.imageMode),rawNode(a.after),rawNode(a.undo)],
    paint,network:{staticResponses:r.network.responses.length,serviceOrProviderResponses:0}}};
}

const wide=await lane(wideDir,'wide'),narrow=await lane(narrowDir,'narrow');
const pair=[wide,narrow], canvas=[130,187,344,325];
const crops={
  rows:await sheet('rows',pair.map(l=>['open','rows-low','rows-high'].map(tag=>[l,tag,canvas]))),
  focus:await sheet('focus',pair.map(l=>{
    const x=l.receipt.pane.scrollBox[0]+9;
    return ['open','rows-low-draft','rows-high','rows-escape'].map(tag=>[l,tag,[x,401,205,72]]);
  })),
  source:await sheet('source',[
    ['speed-zero','source-object','source-background'].map(tag=>[wide,tag,canvas]),
    ['speed-zero','source-object','source-background'].map(tag=>[wide,tag,[1070,223,218,167]]),
  ]),
  pane:await sheet('pane',[[[wide,'open',[1068,52,223,759]],[narrow,'open',[530,52,223,700]]]]),
};
const image=imageDir&&await imageProof(imageDir);
if(image)crops.image=await sheet('image',[
  ['image-mode-empty','image-after-choose','image-undo'].map(tag=>[image,tag,canvas]),
  ['image-mode-empty','image-after-choose','image-undo'].map(tag=>[image,tag,[1070,223,218,181]]),
]);
const data={wide:wide.receipt,narrow:narrow.receipt,crops,pixels:{
  frame,outside,devicePixelRatio:dpr,changedThreshold:'maximum absolute per-channel RGB difference > 2',
  clusters:'4-connected RGB deviation > 8 from #004a25, ignoring groups smaller than 4 device pixels',
},...(image?{image:image.receipt}:{})};
const packed=(v,d=0)=>v!=null&&typeof v==='object'&&!Array.isArray(v)&&d<4
  ?'{\n'+Object.entries(v).filter(([,u])=>u!==undefined).map(([k,u])=>'  '.repeat(d+1)+JSON.stringify(k)+': '+packed(u,d+1)).join(',\n')+'\n'+'  '.repeat(d)+'}'
  :JSON.stringify(v);
await writeFile(join(out,'reference.json'),packed(data)+'\n');
console.log('Verified real Pen Copy fields, controls, still crops and captured motion on both viewports.');
