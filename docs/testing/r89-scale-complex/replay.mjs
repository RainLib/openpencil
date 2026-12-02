#!/usr/bin/env node
// Actual CanvasKit pixels, trusted inputs and persisted authored values.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isDeepStrictEqual as same} from 'node:util';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [bundle, output, mode='verify'] = process.argv.slice(2);
assert(bundle && output && ['verify','baseline'].includes(mode), 'Usage: node replay.mjs /web-package /evidence [baseline]');
const fixture=fileURLToPath(new URL('fixture.op',import.meta.url));
const out=resolve(output), dpr=2;
const digest=createHash('sha256').update(await readFile(join(bundle,'op_host_web_bg.wasm'))).digest('hex');
await mkdir(out,{recursive:true});
const ids={panel:2000,width:2070,height:2071,factor:2072,preset:2074,center:2084,zoom:43510};
const colors={rotated:[209,107,165],first:[234,153,80],second:[56,173,121],witness:[146,129,247]};
const midpoint=([x,y,w,h])=>[x+w/2,y+h/2];
const plus=([x,y],[dx,dy])=>[x+dx,y+dy];
const geom=n=>[n.x,n.y,n.width,n.height,n.rotation??0,n.stroke?.thickness??0];
const signature=nodes=>Object.fromEntries(nodes.map(n=>[n.id,geom(n)]));
const close=(actual,expected,eps,label)=>{
  assert(actual && actual.length===expected.length,label);
  actual.forEach((v,i)=>assert(Math.abs(v-expected[i])<=eps,`${label}: ${actual} vs ${expected}`));
};
function projected([x,y,w,h,angle]) {
  const a=angle*Math.PI/180;
  const width=w*Math.abs(Math.cos(a))+h*Math.abs(Math.sin(a));
  const height=w*Math.abs(Math.sin(a))+h*Math.abs(Math.cos(a));
  return [x+(w-width)/2,y+(h-height)/2,width,height];
}
const axes=(x,y)=>[x*Math.cos(Math.PI/6)+y*Math.sin(Math.PI/6),-x*Math.sin(Math.PI/6)+y*Math.cos(Math.PI/6)];

for(const [lane,w,h] of [['wide',1298,1029],['narrow',820,900]]) {
  await withDaemon(bundle,false,(base,file)=>withChrome(async b=>{
    const receipt={view:[w,h,dpr],digest,mode,rotated:{},group:{}};
    const save=()=>writeFile(join(out,lane+'.json'),JSON.stringify(receipt,null,2)+'\n');
    const controls=()=>b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>{
      const [x,y,r,b]=(e.dataset.opBounds??'').split(',').map(Number);
      return {id:Number(e.dataset.opA11yId),label:e.getAttribute('aria-label'),role:e.getAttribute('role'),
        pressed:e.getAttribute('aria-pressed'),value:e.getAttribute('aria-description'),box:[x,y,r-x,b-y]};
    })`);
    const find=async (id,role)=>(await controls()).find(c=>(c.id===id||c.label===id)&&(!role||c.role===role));
    const by=async id=>until(()=>find(id),'control '+id);
    const active=name=>until(async()=> (await find(name,'button'))?.pressed==='true',name+' active');
    const focus=()=>b.js('document.activeElement.id');
    const input=text=>b.cdp('Input.insertText',{text});
    const readNodes=async()=> (await get(base,'/api/mcp/document')).document.pages[0].children;
    const authored=async()=>signature(await readNodes());
    const original=await authored();
    const model=async (expect,label,eps=0.005)=>until(async()=>{
      const g=await authored();
      return Object.entries({...original,...expect}).every(([k,vs])=>vs.every((v,i)=>Math.abs(v-g[k][i])<=eps))&&g;
    },label,6500);
    const field=async id=>(await by(id)).value;
    const fields=async()=>Promise.all([field(ids.width),field(ids.height),field(ids.factor)]);
    const fieldsAre=values=>until(async()=>same(await fields(),values),'Scale fields '+values);
    const screenshot=async tag=>{
      await b.stable();
      const data=await b.shot();
      await writeFile(join(out,lane+'-'+tag+'.png'),Buffer.from(data,'base64'));
      return screenPng(data);
    };
    const shapes=async tag=>scan(await screenshot(tag),w,h);
    const undo=async()=>{
      await b.key('z','KeyZ',2);
      return model({},'one Undo restores the complete document');
    };
    const k=async (w,h)=>{
      await b.key('k','KeyK');
      await active('Scale');
      await until(async()=>await focus()==='op-ime-input','actual K input focus');
      await fieldsAre([w,h,'1x']);
      // The browser's hidden IME sink does not mirror Rust's selection range.
      // Actual typed replacement of 1x below tests the visible editor state.
    };
    const enter=async()=>{
      await b.key('Enter','Enter');
      await active('Move');
      await until(async()=>!await find(ids.factor),'Scale rows leave after Enter');
    };
    const cursor=async point=>{
      await b.move(point);
      await b.stable();
      return b.js(`getComputedStyle(document.elementFromPoint(${point[0]},${point[1]})).cursor`);
    };
    const fileChoice=async label=>{
      await b.click(midpoint((await by(43540)).box));
      const item=await until(async()=> (await controls()).find(c=>c.role==='menuitem'&&label.test(c.label??'')),String(label));
      await b.click(midpoint(item.box));
    };
    const fit=async()=>{
      await b.key('1','Digit1',8);
      await until(async()=> (await by(ids.zoom)).label.includes('100%'),'1:1 camera');
      await b.stable();
    };
    try {
      await b.size(w,h,dpr);
      const nav=await b.cdp('Page.navigate',{url:base+'/?theme=dark&locale=en-US'});
      assert(!nav.errorText,nav.errorText);
      await until(()=>find('Rotated 30 degrees','treeitem'),'fixture loaded in editor',20000);
      if ((await by(3000)).box[0]>40) await b.click(midpoint((await by('Sidebar')).box));
      await until(async()=> (await by(3000)).box[0]===8,'sidebar is closed');
      await fit();
      await b.js(`window.r89Input=[];for(const t of ['pointerdown','pointerup','pointermove','mousedown','mouseup','mousemove','keydown','beforeinput'])
        addEventListener(t,e=>window.r89Input.push({type:t,key:e.key??null,trusted:e.isTrusted,
          x:e.clientX,y:e.clientY,ox:e.offsetX,oy:e.offsetY,time:e.timeStamp}),true);`);
      const inView=await shapes('seed');
      receipt.inView=inView;
      const at=midpoint(inView.rotated);
      await b.click(at);
      if(mode==='baseline') {
        await b.key('k','KeyK');
        await active('Scale');
        await screenshot('rotated-baseline');
        receipt.rotated.exposed=Boolean(await find(ids.factor));
        await b.key('v','KeyV');
        await active('Move');
        await b.click(midpoint(inView.first));
        await b.click(midpoint(inView.second),{modifiers:8});
        await b.key('k','KeyK');
        await active('Scale');
        await screenshot('group-baseline');
        receipt.group.exposed=Boolean(await find(ids.factor));
        assert(!receipt.rotated.exposed && !receipt.group.exposed);
        return;
      }
      await k('116.6','101.96');
      receipt.rotated.display=await fields();
      receipt.rotated.original=projected(original.rotated);
      const br=plus(at,axes(50,30));
      const tl=plus(at,axes(-50,-30));
      const outerBr=plus(at,[116.60/2,101.96/2]);
      receipt.rotated.cursor=[await cursor(outerBr),await cursor(br)];
      assert.notEqual(receipt.rotated.cursor[0],'nwse-resize');
      assert.equal(receipt.rotated.cursor[1],'nwse-resize');
      await screenshot('rotated');
      await input('2x');
      await until(async()=>await field(ids.factor)==='2x','literal replaced selected factor');
      assert.deepEqual(await authored(),original);
      await enter();
      const twice=await model({rotated:[-190,-135,200,120,-30,4]},'rotate 2x around the visual center');
      receipt.rotated.numeric={authored:twice.rotated,projected:projected(twice.rotated)};
      const painted=await shapes('rotated-2x');
      close(midpoint(painted.rotated),at,1,'rotated numeric pivot stays fixed in pixels');
      close(painted.rotated.slice(2),inView.rotated.slice(2).map(v=>v*2),2,'scaled rotated interior pixels');
      await undo();

      await k('116.6','101.96');
      const dragOffset=[58,1];
      const [localX,localY]=axes(-dragOffset[0],dragOffset[1]).map((v,i)=>i===0?-v:v);
      const scale=1+Math.max(localX/100,localY/60);
      const dragFields=[...receipt.rotated.original.slice(2).map(v=>String(Number((v*scale).toFixed(2)))),`${Number(scale.toFixed(2))}x`];
      receipt.rotated.dragOffset=dragOffset;
      const end=plus(br,dragOffset);
      await b.drag(br,end,{mid:async()=>{
        const held=await shapes('rotated-held');
        close(held.rotated.slice(2),inView.rotated.slice(2).map(v=>v*scale),2,'painted rotated drag draft');
        await fieldsAre(dragFields);
        receipt.rotated.held={fields:await fields(),painted:held.rotated};
        assert.deepEqual(await authored(),original);
      }});
      const newAt=plus(tl,axes(50*scale,30*scale));
      const delta=[newAt[0]-at[0]-50*(scale-1),newAt[1]-at[1]-30*(scale-1)];
      const expected=[original.rotated[0]+delta[0],original.rotated[1]+delta[1],100*scale,60*scale,-30,2*scale];
      receipt.rotated.expectedRelease=expected;
      const dragged=await model({rotated:expected},'oriented corner preserved on release');
      receipt.rotated.dragged={authored:dragged.rotated,projected:projected(dragged.rotated)};
      const final=await shapes('rotated-dragged');
      close(midpoint(final.rotated),newAt,1,'painted opposite grip stationary');
      await active('Scale');
      await fieldsAre(dragFields);
      receipt.rotated.releasedFields=await fields();
      await undo();
      await b.key('v','KeyV');
      await active('Move');

      const pickGroup=async()=>{
        await b.click(midpoint(inView.first));
        await b.click(midpoint(inView.second),{modifiers:8});
        await b.stable();
      };
      await pickGroup();
      await k('189','120');
      const right=w-229;
      for(const [id,box] of [[ids.panel,[right,52,221,190]],
        [ids.width,[right+16,129,92.5,24]],[ids.height,[right+114.5,129,92.5,24]],
        [ids.factor,[right+16,159,78,24]],[ids.preset,[right+95,159,20,24]]]) {
        const control=await by(id);
        assert.deepEqual(control.box,box,'match Pen group rail for '+id);
        receipt.group[id]=control.box;
      }
      const a=midpoint(inView.first);
      const topLeft=plus(a,[-50,-30]);
      const bottomRight=plus(topLeft,[189,120]);
      const groupImg=await screenshot('group');
      for(const p of [topLeft,bottomRight,plus(topLeft,[189,0]),plus(topLeft,[0,120])]) {
        const sample=groupImg.pixel(Math.round(p[0]*dpr),Math.round(p[1]*dpr));
        assert(sample.slice(0,3).every(v=>v>224),'painted white group grip '+p+' '+sample);
      }
      const chip=coloredRegion(groupImg,[topLeft[0]+94.5-48,bottomRight[1]+4,96,23],[61,153,255]);
      close(chip.slice(1,2),[bottomRight[1]+6],0.5,'scale badge is placed six CSS pixels below the box');
      close(chip.slice(3),[20],0.5,'scale badge matches the 20 px Pen height');
      receipt.group.chip=chip;
      await input('2x');
      await until(async()=>await field(ids.factor)==='2x','multi literal in IME');
      assert.deepEqual(await authored(),original);
      await enter();
      const united=await model({first:[-314.5,0,200,120,0,8],second:[-52.5,160,116,80,0,0]},'group numeric around common pivot');
      receipt.group.numeric={first:united.first,second:united.second};
      await screenshot('group-2x');
      await undo();
      await k('189','120');
      assert.equal(await cursor(bottomRight),'nwse-resize');
      const groupEnd=plus(bottomRight,[94,60]);
      await b.drag(bottomRight,groupEnd,{mid:async()=>{
        const held=await shapes('group-cancel-held');
        assert.deepEqual(await authored(),original);
        close(held.second.slice(2),[87,60],2,'held overlay scales both nodes');
        await b.key('Escape','Escape');
      }});
      assert.deepEqual(await authored(),original);
      await fieldsAre(['189','120','1x']);
      await b.drag(bottomRight,groupEnd,{mid:async()=>{
        await fieldsAre(['283.5','180','1.5x']);
        receipt.group.held=await fields();
        assert.deepEqual(await authored(),original);
      }});
      const scaled=await model({first:[-220,60,150,90,0,6],second:[-23.5,180,87,60,0,0]},'group handle applies one joint scale');
      receipt.group.dragged={first:scaled.first,second:scaled.second};
      await screenshot('group-dragged');
      await undo();
      assert.deepEqual(await authored(),original);
      receipt.unchangedWitness=original.witness;
      await b.drag(bottomRight,groupEnd);
      await model(scaled,'edit to persist');
      const fromSave=b.events.length;
      await fileChoice(/^Save$/);
      const reply=await until(()=>b.events.slice(fromSave).find(e=>e.method==='Network.responseReceived'&&
        new URL(e.params.response.url).pathname==='/api/file/save'),'bound Save response');
      assert.equal(reply.params.response.status,200);
      await until(async()=>{
        const disk=JSON.parse(await readFile(file,'utf8'));
        return same(signature(disk.pages[0].children),await authored());
      },'managed file stores transformed selection',7000);
      await b.cdp('Page.setInterceptFileChooserDialog',{enabled:true});
      const fromOpen=b.events.length;
      await fileChoice(/^Open file/i);
      const chooser=await until(()=>b.events.slice(fromOpen).find(e=>e.method==='Page.fileChooserOpened'),'native browser chooser');
      await b.cdp('DOM.setFileInputFiles',{backendNodeId:chooser.params.backendNodeId,files:[file]});
      await until(async()=>!await find(ids.panel),'reopened design has no selection');
      await fit();
      const reopenedPaint=await shapes('reopened');
      const zoom=Number((await by(ids.zoom)).label.match(/([0-9.]+)%/)?.[1])/100;
      close(reopenedPaint.second.slice(2),[87*zoom,60*zoom],2,'saved group pixels after reopen');
      receipt.reopened={second:reopenedPaint.second,zoom,saveStatus:reply.params.response.status};
      const trace=await b.js('window.r89Input');
      assert(trace.some(e=>e.key==='k') && trace.some(e=>e.type==='pointerdown') && trace.every(e=>e.trusted));
      receipt.input={count:trace.length,allTrusted:true};
    } catch(error) {
      receipt.error=String(error);
      receipt.actual=await authored().catch(()=>null);
      receipt.dragEvents=await b.js('window.r89Input?.slice(-22) ?? []').catch(()=>[]);
      receipt.controls=await controls().catch(()=>[]);
      await screenshot('failure').catch(()=>{});
      throw error;
    } finally {
      await save();
    }
    console.log(lane,JSON.stringify(receipt));
  }),fixture);
}

function scan(image,w,h) {
  assert.deepEqual([image.width,image.height],[w*dpr,h*dpr]);
  return Object.fromEntries(Object.entries(colors).map(([key,rgb])=>[key,coloredRegion(image,[52,54,w-281,h-121],rgb)]));
}

function coloredRegion(image,[left,top,width,height],[r,g,b]) {
  let x0=Infinity,y0=Infinity,x1=0,y1=0;
  for(let y=Math.floor(top*dpr);y<(top+height)*dpr;y++) for(let x=Math.floor(left*dpr);x<(left+width)*dpr;x++) {
    const p=image.pixel(x,y);
    if(p[0]!==r||p[1]!==g||p[2]!==b) continue;
    x0=Math.min(x0,x); y0=Math.min(y0,y);
    x1=Math.max(x1,x+1); y1=Math.max(y1,y+1);
  }
  return x1>x0?[x0,y0,x1-x0,y1-y0].map(v=>v/dpr):null;
}
