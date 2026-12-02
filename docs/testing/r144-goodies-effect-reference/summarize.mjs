// Check trusted input, rich Copy ownership and registered DPR2 paint before
// producing a compact receipt and unscaled crops of the actual browser.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { deflateSync } from 'node:zlib';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';

const [wideRoot,narrowRoot,out]=process.argv.slice(2);
assert(wideRoot&&narrowRoot&&out,'Usage: node summarize.mjs WIDE_RAW NARROW_RAW OUT');
await mkdir(out,{recursive:true});
const sha=b=>createHash('sha256').update(b).digest('hex');
const source='ASCII Echo — Shader only';
const names=['Use Shader Example','Add Shader Fill','Apply Shader Effect','Copy Fill'];
const titles=names.map(n=>n+': '+source);
const parent='R144 Frame', ink='ECHO 144', rectangle='R144 Vector';
const route='/goodies/shader-library/assets/ascii-echo.glsl';
const colors={paper:[230,223,213],vector:[204,204,204]};
const dpr=2;
const stack=value=>value===undefined?[]:[value].flat();
const without=(n,key)=>Object.fromEntries(Object.entries(n).filter(([k])=>k!==key));
const chosen=packet=>packet.layers.filter(n=>n.selected==='true').map(n=>n.label);
const equals=(a,b)=>a.every((v,i)=>v===b[i]);
// Hide only the disposable project UUID. Keep the original full-packet hash
// as a stable pointer into the raw receipt. No shader source is included.
const packet=p=>({
  node:JSON.parse(JSON.stringify(p.node).replace(/file:\/\/\/[a-f0-9-]+\/shaders\//g,'file:///<scratch>/shaders/')),
  nodeSha256:sha(JSON.stringify(p.node)),layers:p.layers,
});

function actionGeometry(s) {
  const props=o=>({box:o.box,tag:o.tag,role:o.role,radius:o.radius,bg:o.bg,
    opacity:o.opacity,pointerEvents:o.pointerEvents,label:o.tag==='DIV'?undefined:o.label,
    tabIndex:o.tabIndex,hasHit:o.hasHit});
  return {dialog:s.dialog.box,trigger:s.buttons.find(n=>n.label==='Goodies')?.box,
    tile:props(s.tile),stack:props(s.menu),rows:s.actions.map(props),
    media:s.media.map(({tag,naturalWidth})=>({tag,naturalWidth})),
    focus:s.focus?.label??null,sha256:s.pngSha256};
}

function paintDiff(a,b,rect,accept=()=>true) {
  const [x,y,w,h]=rect.map(v=>v*dpr);
  let n=0,changed=0,max=0;
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
    const from=a.pixel(i,j);
    if(!accept(from))continue;
    const to=b.pixel(i,j);
    const d=Math.max(Math.abs(from[0]-to[0]),Math.abs(from[1]-to[1]),Math.abs(from[2]-to[2]));
    n++;changed+=d>2;max=Math.max(max,d);
  }
  return {devicePixels:n,changed,maxDelta:max};
}

// Fixed CSS positions are the actual trusted creation points at 100%. Both
// lanes register same device phase. Compare only interior points, never the
// layer label or blue selection border. Classify the masks from baseline RGB.
const probes={
  blackGlyph:[[169,266,225,58],p=>p.every(v=>v<4)],
  blankInsideTextBox:[[177,272,190,42],p=>equals(p,colors.paper)],
  solidVector:[[226,386,112,34],p=>equals(p,colors.vector)],
  framePaperAwayFromText:[[155,350,34,32],p=>equals(p,colors.paper)],
  outside:[[77,317,30,57]],
};
const changes=(a,b)=>Object.fromEntries(Object.entries(probes).map(([k,[box,accept]])=>[k,paintDiff(a,b,box,accept)]));
function badge(a,b) {
  const lo=[Infinity,Infinity],hi=[-Infinity,-Infinity];
  const [left,top,right,bottom]=[345,187,458,216].map(v=>v*dpr);
  let n=0;
  // Same canvas area before/after with parent still selected.
  for(let y=top;y<bottom;y++)for(let x=left;x<right;x++)
    if(equals(b.pixel(x,y),[61,153,255])&&!equals(a.pixel(x,y),[61,153,255])) {
      lo[0]=Math.min(lo[0],x);lo[1]=Math.min(lo[1],y);
      hi[0]=Math.max(hi[0],x+1);hi[1]=Math.max(hi[1],y+1);n++;
    }
  assert(n>2000);
  return {rgb:[61,153,255],cssBox:[...lo,...hi.map((v,i)=>v-lo[i])].map(v=>v/dpr),devicePixels:n};
}

function inspector(s,width) {
  const watched=s.buttons.filter(b=>b.box[0]>width-235&&(
    /^ascii-echo\.glsl$|^Drop Shadow$/.test(b.label)||['E6DFD5','000000'].includes(b.value)
  ));
  return {selectionName:s.name?.value,zoom:s.zoom,
    headings:Object.fromEntries(Object.entries(s.sections).map(([k,v])=>[k,v.heading.box])),
    visibleRows:watched.map(b=>[b.value??b.label,b.box]),focus:s.focus?.tag,sha256:s.pngSha256};
}

async function analyze(dir,lane) {
  const wide=lane==='wide',r=JSON.parse(await readFile(join(dir,'receipt.json'),'utf8'));
  assert(!r.error,r.error);
  assert.deepEqual(r.view,[...(wide?[1298,1029]:[760,760]),dpr]);
  const s=r.shots;
  const images=new Map();
  const load=async tag=>{
    if(!images.has(tag)) {
      const bytes=await readFile(join(dir,tag+'.png'));
      assert.equal(sha(bytes),s[tag].pngSha256,tag+' screenshot byte receipt');
      const img=screenPng(bytes.toString('base64'));
      assert.deepEqual([img.width,img.height],r.view.slice(0,2).map(v=>v*dpr));
      images.set(tag,img);
    }
    return images.get(tag);
  };
  const keyed=['idle','hover','row-hover','mouseleave','keyboard-focus'];
  for(const tag of keyed) {
    const o=s[tag];
    assert(o.dark&&o.dialog&&o.tile&&o.menu);
    assert.equal(o.menu.tag,'DIV');assert.equal(o.menu.role,null);
    assert.deepEqual(o.actions.map(a=>a.label),titles);
    assert(o.actions.every(a=>a.tag==='BUTTON'&&!a.disabled&&a.tabIndex===0));
    const on=['hover','row-hover','keyboard-focus'].includes(tag);
    assert.deepEqual([o.menu.opacity,o.menu.pointerEvents],on?['1','auto']:['0','none']);
    assert(o.actions.every(a=>a.hasHit===on));
    assert.deepEqual(o.actions.map(a=>a.box[3]),Array(4).fill(wide?20:16));
    assert.deepEqual(o.actions.slice(1).map((a,i)=>+(a.box[1]-o.actions[i].box[1]).toFixed(3)),
      Array(3).fill(wide?22:18));
    assert.equal(o.menu.box[3],wide?94:78);
    await load(tag);
  }
  assert(s['row-hover'].actions[2].bg!==s.idle.actions[2].bg);
  assert(s['keyboard-focus'].actions[2].bg!==s.idle.actions[2].bg);
  assert.equal(s['keyboard-focus'].focus.label,titles[2]);
  assert.equal(r.keyboard.at(-1)[0],titles[2]);
  assert.deepEqual(r.keyboard.slice(-4).map(x=>x[0]),['Use shader example: '+source,...titles.slice(0,3)]);
  assert(!s.escape.dialog&&s.escape.focus.tag==='BODY');
  assert.equal(s.escape.name.value,parent);
  assert.equal(r.network.serviceOrProviderResponses,0);
  assert(r.network.responses.some(x=>x[1]===route&&x[2]===200));
  const badgeAt=r.cases['frame-effect']?.badge?.point.map(Math.floor);
  const badgeClick=e=>e.kind==='click'&&badgeAt&&e.at&&equals(e.at,badgeAt);
  const input=r.events.filter(e=>
    e.kind==='keydown'&&['Tab','Escape','z'].includes(e.key)||
    e.kind==='click'&&titles.includes(e.command)||badgeClick(e));
  assert.equal(input.filter(e=>e.kind==='keydown'&&e.key==='Tab').length,r.keyboard.length-1);
  assert.equal(input.filter(e=>e.kind==='keydown'&&e.key==='z').length,wide?3:1);
  const lastTab=input.findLastIndex(e=>e.key==='Tab');
  assert.equal(input[lastTab+1]?.key,'Escape');
  assert.deepEqual(input.filter(e=>e.kind==='click'&&!badgeClick(e)).map(e=>e.command),
    wide?[titles[2],titles[1],titles[2]]:[titles[2]]);
  const badgeIndex=input.findIndex(badgeClick);
  assert(badgeIndex>lastTab&&input[badgeIndex+1]?.key==='Escape');

  const fixture=r.fixture.node;
  const listing=state=>state.layers.map(({label,level})=>[label,level]);
  assert.deepEqual(listing(r.fixture).map(([name])=>name).sort(),[ink,parent,rectangle].sort());
  assert.equal(fixture.type,'frame');
  assert.equal(fixture.name,parent);
  assert.equal(fixture.fill,'#e6dfd5');
  assert.equal(fixture.effect.type,'shadow');
  assert.deepEqual([fixture.width,fixture.height],[318,275]);
  assert.equal(fixture.children[0].fontSize,42);
  assert.equal(fixture.children[0].content,ink);
  assert.equal(fixture.children[1].name,rectangle);
  const cases={};
  for(const [key,c] of Object.entries(r.cases)) {
    const fill=key==='frame-fill-control',text=key==='text-effect';
    const target=text?ink:parent,changedField=fill?'fill':'effect';
    for(const state of [c.before,c.after,c.undo]) {
      assert.deepEqual(chosen(state),[target]);
      assert.deepEqual(listing(state),listing(r.fixture));
    }
    assert.deepEqual(c.before.node,text?fixture.children[0]:fixture);
    assert.deepEqual(c.undo.node,c.before.node);
    assert.deepEqual(without(c.after.node,changedField),without(c.before.node,changedField));
    const newStack=stack(c.after.node[changedField]);
    assert.deepEqual(newStack.slice(0,-1),stack(c.before.node[changedField]));
    const shader=newStack.at(-1);
    assert.equal(shader.type,'shader');
    assert.match(shader.url,/^file:\/\/\/[a-f0-9-]+\/shaders\/ascii-echo\.glsl$/);
    assert.equal(c.clicked.label,fill?titles[1]:titles[2]);
    assert.deepEqual(c.toast,['Applied '+source+' to 1 layer']);
    if(key==='frame-effect') {
      for(const [state,index,label] of [[c.childText,0,ink],[c.childVector,1,rectangle]]) {
        assert.deepEqual(chosen(state),[label]);
        assert.deepEqual(listing(state),listing(r.fixture));
        assert.deepEqual(state.node,fixture.children[index]);
      }
    }
    const steps=['before','after','moving','undo'].map(t=>t+'-'+key);
    for(const phase of steps) {
      assert.equal(s[phase].zoom,'100%');
      assert(!s[phase].dialog);
    }
    const [before,after,moving,undo]=await Promise.all(steps.map(load));
    const pixels={after:changes(before,after),later:changes(before,moving),undo:changes(before,undo),
      motion:paintDiff(after,moving,text?[179,273,185,40]:[147,232,297,243])};
    assert(pixels.after.blackGlyph.devicePixels>4000);
    assert(pixels.after.blankInsideTextBox.devicePixels>10000);
    assert(pixels.motion.changed>100);
    assert(Object.values(pixels.undo).every(p=>p.maxDelta===0),'Undo restores exact DPR2 sample pixels');
    for(const comparison of [pixels.after,pixels.later]) {
      const full=p=>assert(p.changed===p.devicePixels);
      const zero=p=>assert(p.maxDelta===0);
      zero(comparison.outside);
      if(fill) {
        zero(comparison.blackGlyph);zero(comparison.solidVector);
        full(comparison.framePaperAwayFromText);
      } else if(text) {
        full(comparison.blackGlyph);
        assert(comparison.blankInsideTextBox.changed>1000,'Text effect also changes blank pixels inside Text bounds');
        zero(comparison.solidVector);zero(comparison.framePaperAwayFromText);
      } else {
        full(comparison.blackGlyph);full(comparison.solidVector);full(comparison.framePaperAwayFromText);
      }
    }
    const applied=s[steps[1]],main=!text&&!fill;
    const chrome=inspector(applied,r.view[0]);
    if(main) {
      const rows=Object.fromEntries(chrome.visibleRows);
      assert(chrome.headings.Fill[1]<rows.E6DFD5[1]&&rows.E6DFD5[1]<chrome.headings.Effects[1]);
      assert(chrome.headings.Effects[1]<rows['ascii-echo.glsl'][1]);
      if(wide)assert(rows['ascii-echo.glsl'][1]<rows['Drop Shadow'][1]);
    }
    let canvasLabel;
    if(main) {
      const picker=s['frame-badge-click'],back=s['frame-badge-escape'];
      assert(picker.body.includes('Used in this file')&&picker.body.includes('ascii-echo.glsl'));
      for(const state of [picker,back])assert.equal(state.name.value,parent);
      assert(!picker.sections.Effects&&back.sections.Effects);
      assert.deepEqual(chosen(c.badge.copy),[target]);
      assert.deepEqual(c.badge.copy.node,c.after.node);
      await Promise.all(['frame-badge-click','frame-badge-escape'].map(load));
      canvasLabel={...badge(before,after),text:'ascii-echo.glsl',clickedAt:c.badge.point,
        fields:picker.buttons.filter(n=>n.box[0]>r.view[0]-235&&
          ['Rows','Key','Gain','Shimmer','Stars','Echo','Speed','Ink','Paper','Source colour','Use paper colour'].includes(n.label))
          .map(f=>[f.label,f.value??null,f.box]),
        bodySubset:picker.body.match(/(?:Used in this file|u_backdrop|Rows|Source colour)/g),
        openedInspector:picker.pngSha256,escapedInspector:back.pngSha256,
        effectsRestored:back.sections.Effects.heading.box,copyUnchanged:true};
    }
    cases[key]={
      clicked:c.clicked,toast:c.toast,before:packet(c.before),after:packet(c.after),undo:packet(c.undo),
      ...(main?{childText:packet(c.childText),childVector:packet(c.childVector),canvasLabel}:{}),
      inspector:chrome,pixels,
      pngSha256:Object.fromEntries(steps.map(p=>[p,s[p].pngSha256])),
    };
  }
  assert.deepEqual(Object.keys(cases),wide?['frame-effect','frame-fill-control','text-effect']:['frame-effect']);
  return {load,tile:s.hover.tile.box,receipt:{
    viewport:r.view,browser:r.browser,capturedUtc:r.capturedAt,theme:'dark',zoom:'100%',
    network:{allowlistedResponseEvents:r.network.responses.length,blocked:r.network.blockedCount,
      canceled:r.network.interceptionsCanceled,serviceOrProviderResponses:r.network.serviceOrProviderResponses,
      shader200:r.network.responses.filter(x=>x[1]===route&&x[2]===200).length},
    menu:Object.fromEntries(keyed.map(k=>[k,actionGeometry(s[k])])),
    keyboard:r.keyboard,escape:{dialogClosed:true,focus:s.escape.focus.tag,selection:s.escape.name.value},
    hoverPoint:r.hoverPoint,trustedInput:input.slice(input.findIndex(e=>e.key==='Tab')),cases,
  }};
}

function rgbPng(width,height,pixel) {
  const int=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n);return b;};
  function chunk(tag,data) {
    const bytes=Buffer.concat([Buffer.from(tag),data]);
    let crc=0xffffffff;
    for(const v of bytes) {
      crc^=v;
      for(let bit=0;bit<8;bit++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return Buffer.concat([int(data.length),bytes,int((~crc)>>>0)]);
  }
  const stride=width*3+1,raw=Buffer.alloc(stride*height);
  for(let y=0;y<height;y++)for(let x=0;x<width;x++) {
    const p=pixel(x,y),i=y*stride+x*3+1;
    raw[i]=p[0];raw[i+1]=p[1];raw[i+2]=p[2];
  }
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),
    chunk('IHDR',Buffer.concat([int(width),int(height),Buffer.from([8,2,0,0,0])])),
    chunk('IDAT',deflateSync(raw,{level:9})),chunk('IEND',Buffer.alloc(0))]);
}

async function sheet(filename,rows) {
  const gap=8,source=[];
  let top=0,width=0;
  for(const row of rows) {
    let left=0,height=0;
    for(const [lane,tag,css] of row) {
      const [x,y,w,h]=css.map(n=>n*dpr);
      const img=await lane.load(tag);
      assert(x>=0&&y>=0&&x+w<=img.width&&y+h<=img.height);
      source.push({left,top,w,h,x,y,img});
      left+=w+gap;height=Math.max(height,h);
    }
    width=Math.max(width,left-gap);top+=height+gap;
  }
  const png=rgbPng(width,top-gap,(x,y)=>{
    const t=source.find(t=>x>=t.left&&x<t.left+t.w&&y>=t.top&&y<t.top+t.h);
    return t?t.img.pixel(t.x+x-t.left,t.y+y-t.top):[65,65,71];
  });
  await writeFile(join(out,filename),png);
  return sha(png);
}

const wide=await analyze(wideRoot,'wide'),narrow=await analyze(narrowRoot,'narrow');
const lanes=[wide,narrow];
const artwork=[130,186,356,335];
const menuCrop=([x,y,w,h])=>[Math.floor(x)-3,Math.floor(y)-3,Math.ceil(w)+7,Math.ceil(h)+25];
const crops={
  'menus.png':await sheet('menus.png',lanes.map(lane=>
    ['mouseleave','row-hover','keyboard-focus'].map(k=>[lane,k,menuCrop(lane.tile)]))),
  'frame.png':await sheet('frame.png',lanes.map(lane=>
    ['before','after','undo'].map(k=>[lane,k+'-frame-effect',artwork]))),
  'controls.png':await sheet('controls.png',[
    [[wide,'after-frame-fill-control',artwork],[wide,'after-text-effect',artwork]],
  ]),
  'inspector.png':await sheet('inspector.png',[
    [[wide,'after-frame-effect',[1071,597,220,215]],
      [wide,'after-frame-fill-control',[1071,597,220,215]],
      [wide,'after-text-effect',[1071,844,220,92]]],
  ]),
  'badge.png':await sheet('badge.png',[
    [[wide,'frame-badge-click',[1071,52,220,430]],
      [wide,'frame-badge-escape',[1071,52,220,430]]],
  ]),
};
const result={wide:wide.receipt,narrow:narrow.receipt,crops,
  probes:Object.fromEntries(Object.entries(probes).map(([k,[box]])=>[k,box])),
  registration:{canvasFrameCss:[138,218,318,275],devicePixelRatio:dpr,
    rule:'CSS rectangles scaled once into the unscaled screenshot; RGB max delta > 2 marks change'}};
// Keep repeated objects on single lines while preserving readable top levels.
const compact=(value,depth=0)=>{
  if(!value||typeof value!=='object'||Array.isArray(value)||depth>=4)return JSON.stringify(value);
  const items=Object.entries(value);
  return '{\n'+items.map(([k,v])=>'  '.repeat(depth+1)+JSON.stringify(k)+': '+compact(v,depth+1)).join(',\n')
    +'\n'+'  '.repeat(depth)+'}';
};
await writeFile(join(out,'reference.json'),compact(result)+'\n');
console.log('Verified wide + narrow Pen receipts, trusted actions, exact Copy/Undo and DPR2 pixels.');
