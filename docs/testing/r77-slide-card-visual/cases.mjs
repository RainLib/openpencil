import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {evaluate} from '../r27-presentation/capture.mjs';
import {dispatchKey,observe} from '../r76-slides-keyboard/observe.mjs';

const primary=process.platform==='darwin'?4:2;
const digest=value=>createHash('sha256').update(JSON.stringify(value)).digest('hex');
const center=([l,t,r,b])=>[(l+r)/2,(t+b)/2];

function trackPointer() {
  const input=[];
  for(const kind of ['pointermove','pointerdown','pointerup','mousemove']) {
    addEventListener(kind,e=>input.push({kind,x:e.clientX,y:e.clientY,buttons:e.buttons,
      t:e.timeStamp,at:performance.now(),trusted:e.isTrusted,
      target:e.target?.id||e.target?.tagName}),{capture:true,passive:true});
  }
  window.r77Pointer=()=>input.splice(0);
}

function sample(png,view,rows) {
  const {pixel}=screenPng(png),[w,h,dpr]=view;
  const read=(x,y)=>[...pixel(Math.round(x*dpr),Math.round(y*dpr)).subarray(0,3)];
  const covers=Object.fromEntries(rows.flatMap(({label,rect:[l,t,r,b]})=>{
    if(!/^R48 [A-K]$/.test(label??''))return [];
    const [top,bottom]=[Math.max(146,t),Math.min(h-40,b)];
    if(bottom-top<22||r-l<60)return [];
    const x=r-14,y=Math.round((top+bottom)/2);
    const background=read(x,y);
    let ring=0;
    for(let q=top+15;q<bottom-15;q++)for(const dx of [.5,1,1.5]) {
      for(const u of [l+dx,r-dx]) {
        const [red,g,bl]=read(u,q);
        if(red===59&&g===130&&bl===246)ring++;
      }
    }
    return [[label.at(-1),{point:[x,y],background,ring}]];
  }));
  return {covers,root:read(383,432),point360x432:read(360,432),width:w*dpr,height:h*dpr};
}

export async function exercise({b,out,view,shape,spec,theme,record,select,control,hit,
  wheel,apiState,mirror}) {
  const web=!!apiState, [w,h]=view;
  const call=web?b.cdp:b.call.bind(b);
  const js=web?b.js:(expr)=>evaluate(b,expr);
  const trigger=web?hit:control;
  const key=(name,mods)=>dispatchKey(call,name,mods);
  const state=()=>js('r76(false)');
  const mouse=(type,[x,y],held=false)=>call('Input.dispatchMouseEvent',{type,x,y,
    button:type==='mouseMoved'?'none':'left', buttons:held?1:0,clickCount:type==='mouseMoved'?0:1});
  const move=(point,held)=>mouse('mouseMoved',point,held);
  const down=point=>mouse('mousePressed',point,true);
  const up=point=>mouse('mouseReleased',point);
  const away=[Math.round(w*.76),Math.round(h*.84)];
  const visibleRows=ui=>ui.rows.filter(row=>row.visible&&/^R48 [A-K]$/.test(row.label??''));
  const row=id=>until(async()=>visibleRows(await state()).find(e=>e.label==='R48 '+id),'visible row '+id);
  const phases={};
  await js(`(${observe})();(${trackPointer})();`);
  const original=web?digest((await apiState()).document):null;
  async function take(tag,{wait=250,stage=false}={}) {
    const trusted=await record(tag,undefined,{stage,shot:true,wait});
    const tree=await js('r76()'), motion=await js('r77Pointer()');
    const doc=web?await apiState():null;
    const rows=visibleRows(tree);
    const rgb=sample(await readFile(join(out,tag+'.png')),view,stage?[]:rows);
    const receipt={selected:trusted.selected,focus:tree.focus,zoom:trusted.zoom,plates:trusted.plates,mask:trusted.mask,
      rows,allRows:tree.rows.map(row=>row.label), scroll:tree.scroll, pointer:motion, events:tree.events, rgb,
      fields:trusted.fields?.map(e=>e.value)??null, mirror:web?await mirror():null,
      version:doc?.version??null, digest:doc?digest(doc.document):null,
      order:doc?.document.pages?.[0]?.children?.map(e=>e.id)??null,stage};
    assert(motion.every(e=>e.trusted)&&tree.events.every(e=>e.trusted),tag+' uses delivered trusted input');
    phases[tag]=receipt;
    await writeFile(join(out,'states.json'),JSON.stringify({view,theme,shape,spec,web,phases},null,2)+'\n');
    return receipt;
  }
  const choose=async(id,tag)=>{
    await select(id);
    const r=await take(tag,{wait:395});
    assert.deepEqual(r.selected,['R48 '+id]);
    return r;
  };
  const clear=async(tag)=>{await key('Escape');return await take(tag);};
  const wheelRail=dy=>call('Input.dispatchMouseEvent',{type:'mouseWheel',x:170,y:h*.51,deltaY:dy,deltaX:0});

  await move(away);await clear('initial-away');
  const c=center((await row('C')).rect);
  const a=center((await row('A')).rect);
  await move(c);await take('hover-c');
  await down(c);await take('held-c');await up(c);
  const picked=await take('selected-c-over',{wait:445});
  await move(away);await take('selected-c-away');
  await move(center((await row('B')).rect));await take('selected-c-hover-b');

  const world=id=>{const [x,y,w,h]=spec.boards[id];return [x+w/2,y+h/2];};
  const z=parseFloat(picked.zoom)/100;
  const [dx,dy]=world('A').map((v,i)=>(v-world('C')[i])*z);
  await wheel(dx/2,dy/2);await wheel(dx/2,dy/2);await move(away);
  await take('selected-c-camera-a',{wait:520});
  await clear('unselected-camera-a');
  await trigger('Present','button');await take('unselected-stage',{stage:true,wait:780});
  await key('Escape');await take('unselected-return',{wait:755});
  await clear('return-clear');

  await move(c);await take('hover-return-c');
  await down(c);await move([389,c[1]],true);await take('held-c-outside');
  await up([389,c[1]]);await move(away);await take('cancel-c-away');
  await trigger('Slides','button');
  for(let i=0;i<21;i++) {
    if((await state()).focus?.role==='treeitem')break;
    await key('Tab');await sleep(74);
  }
  await take('row-focus-only');
  await key('ArrowDown');await take('row-focus-selected',{wait:445});

  await choose('C','motion-seed');
  await wheel(56,-25);await wheel(31,-12);await wheel(0,-140,2);
  const panned=await take('motion-input',{wait:265});
  await select('C');await sleep(104);await key('Escape');
  const interrupted=await take('motion-esc-hover-c',{wait:455});
  assert.deepEqual(interrupted.selected,[]);
  assert.notDeepEqual(interrupted.plates.C?.bounds,panned.plates.C?.bounds);
  await move(away);await take('motion-esc-away');
  // A plain move off the rail may leave the last hover pixel until another
  // paint. Re-enter with real input, then separately cross the rail gutter.
  await move(a);await take('motion-esc-hover-a');
  const [left]=(await row('C')).rect;
  await move([left-5,c[1]]);await take('motion-esc-gutter');

  const beforeDrag=await choose('C','drag-seed');
  const [ax,ay]=center((await row('A')).rect);
  const [cx,cy]=center((await row('C')).rect);
  await move([ax,ay]);await down([ax,ay]);await take('drag-pressed-a');
  const end=[cx,cy+37];
  for(let i=1;i<=8;i++) {
    await move([ax+(end[0]-ax)*i/8,ay+(end[1]-ay)*i/8],true);await sleep(22);
  }
  await take('drag-held-a');await up(end);
  const drop=await take('drag-drop',{wait:430});
  const reordered=JSON.stringify(beforeDrag.allRows)!==JSON.stringify(drop.allRows);
  if(reordered) {
    // The visible order commits on release. The file actor can observe that
    // edit later than the screenshot, so wait for it before sending Undo.
    if(web) {
      await until(async()=>digest((await apiState()).document)!==original,'drag edit reaches actor',7000);
      const committed=await take('drag-actor');
      assert.deepEqual(committed.order?.slice(0,3),['r48-c','r48-a','r48-b']);
    }
    await key('z',primary);
    if(web)await until(async()=>digest((await apiState()).document)===original,'drag edit undone in actor',7000);
    const undone=await take('drag-undo');
    assert.deepEqual(undone.allRows,beforeDrag.allRows,'one Undo restores the visible order');
  }
  if(shape==='long') {
    await wheelRail(5000);await take('long-bottom');
    await choose('K','long-selected');await move(away);await take('long-away');
    await clear('long-clear');await move(center((await row('K')).rect));await take('long-hover');
    await wheelRail(-5000);await move(away);await take('long-top');
  }
  const reduced=await js("matchMedia('(prefers-reduced-motion: reduce)').matches");
  return {theme,shape,view,reduced,reordered,states:Object.keys(phases),
    proxyDark:await js("matchMedia('(prefers-color-scheme: dark)').matches")};
}
