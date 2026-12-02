// Real signed-out Pen gestures with the R147 offline, page-only clipboard fence.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until,withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {center,itemName,openGuest} from '../r147-paste-here-reference/session.mjs';
import {compact} from './model.mjs';

const [out,only]=process.argv.slice(2);
assert(out&&(!only||['1298','760'].includes(only)),'Usage: node pen.mjs OUT [1298|760]');
await mkdir(out,{recursive:true});
const designs=[
  {view:[1298,1029,2], ruler:[490,150,43,22], text:[558,227],
    frame:[520,300,123,107], child:[546,326,39,27], rotated:[610,480,92,47], clear:[482,566],
    points:{text:[835,235],frame:[830,433],rotated:[820,620],mixed:[820,430]}},
  {view:[760,760,2], ruler:[470,161,43,22], text:[476,224],
    frame:[466,302,69,87], child:[480,331,36,26], rotated:[468,435,58,41], clear:[476,594],
    points:{text:[622,223],frame:[634,316],rotated:[630,492],mixed:[638,465]}},
].filter(d=>!only||String(d.view[0])===only);
const round=v=>+v.toFixed(6);
const degrees=v=>((v%360)+360)%360;
const xy=n=>[n.x??0,n.y??0];
const sub=(a,b)=>a.map((x,i)=>round(x-b[i]));
const outline=ui=>ui.rows.map(({label,level,selected,expanded})=>({label,level,selected,expanded}));
const structure=rows=>rows.map(r=>[r.label,r.level]);
const selected=ui=>ui.rows.filter(r=>r.selected);
const shapeOrder=nodes=>nodes.map(n=>n.type);
const corners=([x,y,w,h])=>[[x,y],[x+w,y+h]];
const area=([x,y,w,h],p)=>[x-p,y-p,w+2*p,h+2*p];
const withoutIdPose=({id,x,y,children,...body})=>('rotation' in body?
  {...body,rotation:round(degrees(body.rotation))}:body);
const isInter=u=>u.origin==='https://fonts.gstatic.com'&&/^\/s\/inter\/v\d+\/[A-Za-z0-9_-]+\.(ttf|woff2)$/.test(u.pathname);

function sameClone(original,clone,isRoot=true){
  assert.notEqual(clone.id,original.id);
  assert.deepEqual(withoutIdPose(clone),withoutIdPose(original));
  if(!isRoot)assert.deepEqual(xy(clone),xy(original),'local child pose is unchanged');
  const [a,c]=[original.children??[],clone.children??[]];
  assert.equal(c.length,a.length);
  a.forEach((child,i)=>sameClone(child,c[i],false));
}

function pixels(img,[x,y,w,h],dpr,take) {
  const ends=[Infinity,Infinity,-1,-1];
  for(let v=Math.max(0,Math.floor(y*dpr));v<Math.min(img.height,Math.ceil((y+h)*dpr));v++){
    for(let u=Math.max(0,Math.floor(x*dpr));u<Math.min(img.width,Math.ceil((x+w)*dpr));u++){
      if(!take([...img.pixel(u,v)]))continue;
      ends[0]=Math.min(ends[0],u); ends[1]=Math.min(ends[1],v);
      ends[2]=Math.max(ends[2],u+1); ends[3]=Math.max(ends[3],v+1);
    }
  }
  return ends[2]>0?[ends[0],ends[1],ends[2]-ends[0],ends[3]-ends[1]].map(v=>v/dpr):null;
}

async function measure(b,d,r) {
  const [w,h,dpr]=d.view;
  const textLabel='R150 gj';
  const s=await openGuest(b,d.view,{
    extraPublicBoot:(u,method)=>method==='GET'&&isInter(u),
    beforeFreeze:async({button,settled})=>{
      // The cold offline guest reports W=1/H=0 for this same Text.
      // Warm through the actual Text tool, allowing only public Inter data.
      await b.click(d.clear);
      await b.key('t','KeyT');await b.click(d.text);
      await b.cdp('Input.insertText',{text:textLabel});
      await b.key('Escape','Escape');
      await b.click(center((await button('Move')).box));
      const font=await until(()=>b.events.find(e=>e.method==='Network.responseReceived'
        &&e.params.response.status===200&&isInter(new URL(e.params.response.url))
        &&b.events.some(done=>done.method==='Network.loadingFinished'
          &&done.params.requestId===e.params.requestId)), 'public Inter response',15000);
      const {body,base64Encoded}=await b.cdp('Network.getResponseBody',{requestId:font.params.requestId});
      assert(base64Encoded);
      r.font={url:font.params.response.url,sha256:createHash('sha256').update(Buffer.from(body,'base64')).digest('hex')};
      await settled();
    },
  });
  r.browser=s.browser;
  const push=async label=>b.click(center((await s.button(label)).box));
  const clear=async()=>{await b.click(d.clear); await s.settled(); assert.equal(selected(await s.read()).length,0);};
  const rawIo=()=>b.js('r147.io');
  const image=async()=>screenPng(await b.shot());
  const shot=async(name,rect)=>{
    const [x,y,width,height]=rect.map(Math.floor);
    const data=await b.cdp('Page.captureScreenshot',{format:'png',
      clip:{x,y,width:Math.min(width,w-x),height:Math.min(height,h-y),scale:1}});
    await writeFile(join(out,w+'-'+name+'.png'),Buffer.from(data.data,'base64'));
  };
  const edit=async(box,value)=>{
    await b.click(center(box));
    const key={key:'a',code:'KeyA',modifiers:s.modifier,windowsVirtualKeyCode:65};
    await b.cdp('Input.dispatchKeyEvent',{...key,type:'rawKeyDown',commands:['selectAll']});
    await b.cdp('Input.dispatchKeyEvent',{...key,type:'keyUp'});
    await b.cdp('Input.insertText',{text:value});
    await b.key('Enter','Enter');
    await s.settled();
  };
  const findField=name=>until(()=>b.js(`[...document.querySelectorAll('input')]
    .find(e=>e.getBoundingClientRect().width&&e.getBoundingClientRect().left>innerWidth-240&&
     (e.parentElement?.textContent?.trim()===${JSON.stringify(name)}||e.value===${JSON.stringify(name)}))
    ?.getBoundingClientRect().toJSON()`),'Inspector field '+name).then(r=>[r.x,r.y,r.width,r.height]);
  const discloseCompact=async()=>{
    await push('Sidebar'); await s.settled();
    const header=await until(()=>b.js(`document.querySelector('button:has(svg.lucide-panel-right-open)')
      ?.getBoundingClientRect().toJSON()`),'compact Inspector disclosure');
    await b.click(center([header.x,header.y,header.width,header.height]));
    await s.settled();
  };
  const pick=async(label,{last=false}={})=>{
    const matches=(await s.read()).rows.filter(row=>row.label===label&&row.level===1);
    assert(matches.length,'missing root '+label);
    await b.click(center(last?matches.at(-1).box:matches[0].box));
    await s.settled(100);
    return selected(await s.read());
  };
  const copy=async(p)=>{
    const start=(await rawIo()).length;
    await b.click(p,{button:'right'});
    const row=await s.item('Copy');
    await b.click(center(row.box));
    const nodes=await until(async()=>{
      const io=(await rawIo()).slice(start);
      if(!io.some(e=>e.method==='write'&&e.activation))return false;
      return s.copyWire();
    },'real Copy wrote the page-local node wire');
    await until(async()=>!(await s.read()).menus.length,'Copy closed');
    return nodes;
  };
  const copySelection=async()=>{
    const rows=selected(await s.read());
    assert(rows.length);
    return copy(center(rows[0].box));
  };
  const draw=async(tool,box)=>{
    const count=(await s.read()).rows.length;
    await push(tool);
    await s.settled(140);
    await b.drag(...corners(box));
    await until(async()=>(await s.read()).rows.length===count+1,'draw '+tool);
    await push('Move');
    await s.settled(100);
  };
  const labelAt=(ui,level)=>ui.rows.find(q=>q.level===level&&q.selected)?.label;
  const asInk=fill=>{
    if(typeof fill==='string'&&/^#[0-9A-F]{6}$/i.test(fill)){
      const c=[1,3,5].map(i=>parseInt(fill.slice(i,i+2),16));
      return rgb=>rgb.every((v,i)=>v===c[i]);
    }
    return rgb=>rgb.every(v=>v>120);
  };
  const result=async(mode,labels)=>{
    if(mode==='mixed'){
      // Shift-clicking Layers selects a range, and a Frame's body need not
      // pick the Frame. Select that layer, then Shift-click the two leaves.
      await clear();
      await pick(labels[1]);
      await b.click([d.text[0]+6,d.text[1]+7],{modifiers:8});
      await b.click(center(d.rotated),{modifiers:8});
      await s.settled();
      assert.deepEqual(selected(await s.read()).map(r=>r.label).sort(),[...labels].sort());
    }else for(const label of labels)await pick(label);
    const beforeWire=await copySelection();
    await clear();
    const beforeUi=await s.read();
    const beforeImg=await image();
    const rulerInk=pixels(beforeImg,area(d.ruler,3),dpr,asInk(r.ruler.wire.fill));
    assert.deepEqual(rulerInk.slice(2),[r.ruler.wire.width,r.ruler.wire.height]);
    const origin=sub(rulerInk,xy(r.ruler.wire)).slice(0,2);
    assert.equal(beforeUi.zoom,'100%');
    const point=d.points[mode];
    assert((await s.target(point)).insideCanvas);
    const start=(await rawIo()).length;
    await b.click(point,{button:'right'});
    await s.item('Paste here');
    await s.settled();
    const menu=(await s.read()).menus.find(m=>m.items.map(itemName).join(',')==='Paste here,Settings');
    assert(menu,'blank menu, not a node action');
    await b.click(center(menu.items[0].box));
    await until(async()=>selected(await s.read()).filter(row=>row.level===1).length===beforeWire.length,'new selected roots');
    await s.settled(300);
    const pastedUi=await s.read();
    const pasted=await copySelection();
    assert.deepEqual(shapeOrder(pasted),shapeOrder(beforeWire));
    assert(pasted.every(p=>!beforeWire.some(n=>n.id===p.id)));
    for(const [i,n] of pasted.entries())sameClone(beforeWire[i],n);
    const order=[];
    for(const row of selected(pastedUi).filter(row=>row.level===1)){
      await b.click(center(row.box)); await s.settled(85);
      const node=await copy(center(row.box));
      assert.equal(node.length,1);
      order.push(node[0].id);
    }
    // Settle the unselected canvas for pixel geometry without Inspector or selection paint.
    await clear();
    const afterImg=await image();
    const afterRuler=pixels(afterImg,area(d.ruler,3),dpr,asInk(r.ruler.wire.fill));
    assert.deepEqual(afterRuler,rulerInk,'camera does not change');
    const afterInk={};
    const scans={
      text:[area([d.text[0],d.text[1],92,23],2),area([point[0],point[1],92,26],4)],
      frame:[area(d.frame,4),area([point[0],point[1],...d.frame.slice(2)],4)],
      rotated:[area(d.rotated,37),area([point[0],point[1],d.rotated[2]+28,d.rotated[3]+32],50)],
    };
    if(mode!=='mixed'){
      const [a,c]=scans[mode], match=asInk(beforeWire[0].fill);
      afterInk[mode]={before:pixels(beforeImg,a,dpr,match),after:pixels(afterImg,c,dpr,match)};
      if(mode==='rotated')await shot('rotated-pasted',c);
      if(mode==='text')await shot('text-pasted',c);
    }
    // Read each original root while the clones still exist; duplicate labels
    // have their original row last because Paste here inserts at the front.
    const originals=[];
    for(const label of labels){await pick(label,{last:true}); originals.push((await copySelection())[0]);}
    assert.deepEqual(beforeWire.map(n=>originals.find(original=>original.id===n.id)),beforeWire);
    const clonedRows=selected(pastedUi).filter(row=>row.level===1);
    await b.click(center(clonedRows[0].box));
    if(clonedRows.length>1)await b.click(center(clonedRows.at(-1).box),{modifiers:8});
    await until(async()=>selected(await s.read()).filter(row=>row.level===1).length===clonedRows.length,
      'restore clone selection before Undo');
    await b.key('z','KeyZ',s.modifier);
    const undo=await until(async()=>{
      const ui=await s.read();
      return JSON.stringify(structure(outline(ui)))===JSON.stringify(structure(outline(beforeUi)))&&ui;
    },'one Undo restored original outline');
    return {point,cursor:sub(point,origin),menu:menu.box,origin,rulerInk,
      before:beforeWire,after:pasted,rootOrder:order,afterOutline:outline(pastedUi),selection:pasted.map(n=>n.id),
      offsets:pasted.map((n,i)=>sub(xy(n),xy(beforeWire[i]))),ink:afterInk,
      close:[pastedUi.menus.length,pastedUi.active.tag,pastedUi.active.role,pastedUi.active.label],
      pasteIo:(await rawIo()).slice(start,start+1),undo:outline(undo),beforeOutline:outline(beforeUi)};
  };

  try{
    await push('Sidebar');await s.settled();
    await push('Layers');await s.settled();
    await clear();
    await draw('Rectangle',d.ruler);
    const [ruler]=await copySelection();
    r.ruler={wire:ruler,draw:d.ruler};
    await clear();

    await pick(textLabel);
    r.textFields=(await s.read()).fields;

    await clear();await draw('Frame',d.frame);
    const frameLabel=labelAt(await s.read(),1);assert(frameLabel);
    await draw('Rectangle',d.child);
    assert(labelAt(await s.read(),2),'real child is nested in the frame');

    await clear();await draw('Rectangle',d.rotated);
    if(w===760)await discloseCompact();
    await edit(await findField('0°'),'30');
    await findField('30°');
    // Give the rotated root a unique layer label through the real name input.
    await edit(await findField('Rectangle'),'R150 rotate');
    if(w===760){await push('Sidebar');await s.settled();}
    await pick('R150 rotate');
    const [rotated]=await copySelection();
    r.setupRotation=rotated;
    assert(Math.abs(degrees(rotated.rotation)-30)<1e-5,'trusted inspector rotated the root');

    r.cases={};
    for(const [kind,labels] of [
      ['text',[textLabel]],['frame',[frameLabel]],['rotated',['R150 rotate']],
      ['mixed',[textLabel,frameLabel,'R150 rotate']],
    ]){
      r.cases[kind]=await result(kind,labels);
      console.log(w,kind,r.cases[kind].cursor,r.cases[kind].after.map(xy));
    }
  }finally{
    r.network=s.network();
    r.trusted=await b.js(`r147.input.filter(e=>e.type==='contextmenu'||e.type==='keydown'&&e.key==='z'
      ||e.type==='click'&&['Paste here','Copy'].includes(e.label?.split('\\n')[0]))`);
  }
}

for(const d of designs){
  const receipt={view:d.view};
  try{
    await withChrome(b=>measure(b,d,receipt));
  }catch(error){
    receipt.failure=error.message;
    console.error(d.view[0],error);
    process.exitCode=1;
  }finally{
    await writeFile(join(out,'pen-'+d.view[0]+'.json'),compact(receipt)+'\n');
  }
}
