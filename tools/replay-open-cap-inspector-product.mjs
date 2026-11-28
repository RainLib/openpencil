// Actual CanvasKit authoring, File download and cold document reopen.
import assert from 'node:assert/strict';
import {mkdir,readdir,readFile,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {rasterizeDownloadedSvg} from './replay-file-image-download.mjs';

const CAP='2025', LIST='2026', NONE='2027', ROUND='2028', SQUARE='2029';
const PATH='Open Horizontal', LINE='Open Diagonal';
const point=({b:[x,y,r,d]})=>[(x+r)/2,(y+d)/2];
const children=d=>d.pages[0].children[0].children;
const shaped=(doc,index,cap)=>{
  const next=structuredClone(doc);
  children(next)[index].stroke.cap=cap;
  return next;
};

export async function replayOpenCapInspector({b,trace,fixture,out,work,tag,paths,ui,by,row,clear,
  fileChoice,open,saveShot,capture,download,paletteUndo,expected,raw,negatives,sample,probes}){
  const {width,height,dpr,stages}=trace;
  const {cdp,js,click,key,stable,shot}=b;
  const records=trace.authoring={};
  const reduce=width===820;
  const reduceMotion=()=>cdp('Emulation.setEmulatedMedia',{features:[
    {name:'prefers-color-scheme',value:'dark'}, {name:'prefers-reduced-motion',value:'reduce'},
  ]});
  if(reduce)await reduceMotion();
  trace.reducedMotion=await js('matchMedia("(prefers-reduced-motion: reduce)").matches');
  assert.equal(trace.reducedMotion,reduce);
  await open(paths.none);
  await clear();
  const selected=()=>ui().then(elements=>elements.filter(e=>e.r==='treeitem'&&e.sel==='true').map(e=>e.n).sort());
  const select=async(label,modifiers=0)=>{
    await click(point(await row(label)),{modifiers});await stable();
    await until(async()=> (await selected()).includes(label),'selected '+label);
  };
  const wheel=async (dy,viewHeight=height)=>cdp('Input.dispatchMouseEvent',
    {type:'mouseWheel',x:width-100,y:viewHeight-110,deltaX:0,deltaY:dy});
  const showCap=async value=>{
    for(let i=0;i<6;i++){
      await stable();
      const node=await by(CAP);
      if(node?.b[3]+32<height-8){
        assert.equal(node.value,value);
        assert.equal(node.n,'Cap');
        assert.equal(await by(2020),undefined,'no inert Join on a single open segment');
        return node;
      }
      await wheel(176);
    }
    throw Error('Cannot show single Cap '+value+' '+JSON.stringify(await by(CAP)));
  };
  const active=()=>js(`(()=>{const e=document.activeElement,r=e.getBoundingClientRect();
    return {id:e.id||e.tagName,a11y:e.dataset?.opA11yId??null,box:[r.x,r.y,r.width,r.height],value:e.value??null};})()`);
  const focus=async id=>until(async()=>{const a=await active();return a.a11y===id&&a;},'real focus '+id);
  const ime=()=>until(async()=>{const a=await active();return a.id==='op-ime-input'&&a;},'actual Width text input');
  const screen=async stage=>{await stable();await saveShot(stage,await shot());};
  const confirmMenu=async chosen=>{
    await until(()=>by(LIST),'Cap popup exposed');
    const options=await Promise.all([NONE,ROUND,SQUARE].map(id=>by(id)));
    assert.deepEqual(options.map(e=>e.n),['None','Round','Square']);
    assert.deepEqual(options.filter(e=>e.sel==='true').map(e=>e.n),chosen?[chosen]:[]);
    return options;
  };
  const choose=async (old,value)=>{
    await click(point(await showCap(old)));
    const options=await confirmMenu(old==='Default'?null:old);
    await click(point(options.find(e=>e.n===value)));
    const trigger=await until(async()=>{const n=await by(CAP);return n?.value===value&&n.expanded==='false'&&n;},'committed '+value);
    assert.equal(await by(LIST),undefined);
    await focus(CAP);
    return trigger;
  };
  const docsDir=join(work,'authored-docs');await mkdir(docsDir);
  const saved=async (stage,doc)=>{
    await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:docsDir});
    await fileChoice(/^Save$/);
    const file=await until(async()=>{
      const name=(await readdir(docsDir)).find(n=>n.endsWith('.op'));
      if(!name)return null;
      const path=join(docsDir,name);
      const bytes=await readFile(path).catch(()=>null);
      try{return {path,bytes,doc:JSON.parse(bytes)};}catch{return null;}
    },'actual File Save '+stage);
    assert.deepEqual(file.doc.pages,doc.pages,'precise authored page data '+stage);
    await rm(file.path);
    if(stage==='authored'){
      const path=join(out,tag+'-authored.op');await writeFile(path,file.bytes);
      return path;
    }
  };
  const doProbes=(pixels,path,line)=>{
    for(const [name,style] of [['path',path],['line',line]])for(const {probes:p} of pixels.measured[name]){
      assert.deepEqual([p.extension,p.corner,p.body,p.normal,p.white],[...expected[style],255,0,0]);
    }
  };
  const ctrl=(value,shift=false)=>key(value,value==='z'?'KeyZ':value,2|(shift?8:0));
  const view=async stage=>{await clear();return capture(stage);};

  // Distinguish the split form from empty padding: both fields must still
  // author their real channels, and Tab must travel from colour to Width.
  await select(PATH);
  const split=await showCap('None');
  const splitRail=await by(2000);
  await click([splitRail.b[0]+56,split.b[1]-92+12]);
  const paintFocus=await ime();
  await key('a','KeyA',2);await cdp('Input.insertText',{text:'A9234F'});
  await key('Tab');
  const widthFocus=await until(async()=>{
    const next=await active();
    return next.id==='op-ime-input'&&next.box[1]>paintFocus.box[1]+32&&next;
  },'real Colour to Width tab');
  await key('a','KeyA',2);await cdp('Input.insertText',{text:'18'});await key('Enter');
  const tinted=structuredClone(fixture);
  children(tinted)[0].stroke.fill[0].color='#A9234F';
  const recoloured=structuredClone(tinted);
  children(recoloured)[0].stroke.thickness=18;
  await saved('split-colour-and-width',recoloured);
  const tintedPixels=await view('r70-colour-and-width');
  assert.equal(tintedPixels.measured.path[0].probes.body,86,'the chosen RGB reaches the real canvas');
  await ctrl('z');await saved('split-undo-width',tinted);
  await ctrl('z');await saved('split-undo-colour',fixture);
  records.splitEdit={paintFocus,widthFocus,bodyCoverage:tintedPixels.measured.path[0].probes.body,
    colour:'#A9234F',width:18,exactUndo:true};
  await open(paths.none);await clear();
  assert.equal(await paletteUndo(),false);

  assert.equal(await by(CAP),undefined);
  stages.original=await capture('r64-original');doProbes(stages.original,'none','none');
  await select(PATH);
  const trigger=await showCap('None');
  await screen('r64-path-inspector');
  records.capBox=trigger.b;
  const rail=await by(2000);assert.ok(rail,'named Inspector bounds');
  assert.equal(trigger.b[0],rail.b[0]+100.5);
  assert.equal(trigger.b[2]-trigger.b[0],78.5);
  assert.equal(trigger.b[3]-trigger.b[1],24);
  const widthTop=trigger.b[1]-46;
  const widthPoint=[point(trigger)[0],widthTop+12];
  const paintTop=widthTop-46;
  records.geometry={widthTop,widthPoint,paintTop,sectionTop:paintTop-24,capBottom:trigger.b[3]};
  await click([point(trigger)[0],paintTop-13]);await stable();
  assert.equal(await by(LIST),undefined,'the old Stroke header no longer opens Cap');
  if(reduce){
    const short=578;
    await b.size(width,short,dpr);await reduceMotion();
    await wheel(-1600,short);
    await until(async()=>await js('innerHeight')===short&&!(await by(CAP)),'Cap below the short rail fold');
    await screen('r67-below-fold');
    // Real short rail: scroll only as far as Width. Cap still cannot
    // receive a pointer press until the host moves it into view.
    const shortWidthScroll=122;
    await wheel(shortWidthScroll*2,short);
    assert.equal(await by(CAP),undefined,'scroll Width into view before Cap');
    await click([widthPoint[0],546]);await ime();
    await key('Tab');await focus(CAP);
    const tabBox=(await by(CAP)).b;
    assert.ok(tabBox[1]<trigger.b[1]&&tabBox[3]<=short-8);
    await screen('r67-tab-into-view');
    await key(' ','Space');await confirmMenu('None');await focus(NONE);
    await key('Escape');await focus(CAP);
    await wheel(-1600,short);
    await until(async()=>!await by(CAP),'back at the top of the short rail');
    await wheel(342,short);
    const wheelBox=(await until(()=>by(CAP),'wheel exposes the clipped Cap')).b;
    assert.equal(wheelBox[2]-wheelBox[0],78.5);
    assert.equal(wheelBox[3]-wheelBox[1],24);
    await click(point({b:wheelBox}));await confirmMenu('None');
    await screen('r67-wheel-into-view');
    await key('Escape');await focus(CAP);
    records.moreCompact={viewport:[width,short],hiddenAtStart:true,wheelToWidth:shortWidthScroll,tabBox,wheelBox};
    await b.size(width,height,dpr);await reduceMotion();
    await stable();
    await wheel(-1600);
    assert.equal((await showCap('None')).b[1],trigger.b[1],'return to normal measured narrow window');
    await wheel(160);
    records.scrolled=await until(async()=>{
      const n=await by(CAP);return n&&n.b[1]<trigger.b[1]&&n.b;
    },'narrow Inspector scroll moves real Cap');
    await screen('r64-scrolled');
    await wheel(-1600);
    assert.equal((await showCap('None')).b[1],trigger.b[1],'narrow Inspector scroll resets');
  }
  await click(widthPoint);
  records.from=await ime();
  assert.ok(records.from.box[1]>widthPoint[1]&&records.from.box[1]<widthPoint[1]+32);
  await key('Tab');
  records.tab=await focus(CAP);
  await key(' ','Space');
  records.options=await confirmMenu('None');
  await focus(NONE);
  await key('ArrowDown');await focus(ROUND);
  await screen('r64-key-menu');
  await key('Escape');await focus(CAP);assert.equal(await by(LIST),undefined);
  assert.deepEqual(await selected(),[PATH]);
  await key(' ','Space');await focus(NONE);
  await key('Tab','Tab',8);records.back=await ime();
  assert.equal(await by(LIST),undefined);
  assert.equal(records.back.box[1],records.from.box[1]);
  await key('Tab');await focus(CAP);
  await key(' ','Space');await focus(NONE);
  await key('ArrowDown');await focus(ROUND);
  await key('Enter');await focus(CAP);
  await until(async()=> (await by(CAP))?.value==='Round','committed with Enter');
  stages.roundSelected=await capture('r64-round-selected');
  const tip=stages.roundSelected.measured.path[0].probes;
  assert.deepEqual([tip.extension,tip.corner],expected.round);
  stages.round=await view('r64-round');doProbes(stages.round,'round','none');
  assert.deepEqual(raw(stages.round).line,raw(stages.original).line);

  await select(PATH);await choose('Round','Square');
  await choose('Square','Square'); // no redundant history entry
  await screen('r64-pointer-committed');
  stages.square=await view('r64-square');doProbes(stages.square,'square','none');
  await ctrl('z');
  stages.undo=await view('r64-undo');assert.deepEqual(raw(stages.undo),raw(stages.round));
  await ctrl('z',true);
  stages.redo=await view('r64-redo');assert.deepEqual(raw(stages.redo),raw(stages.square));
  records.undoRedoExact=true;

  await select(LINE);await choose('None','Square');
  stages.both=await view('r64-both');probes(stages.both,'square');
  assert.deepEqual(negatives(stages.both),negatives(stages.original));
  const both=shaped(shaped(fixture,0,'square'),1,'square');
  await select('Unset Cap');await choose('Default','None');
  await saved('explicit-none',shaped(both,2,'none'));
  await ctrl('z');await clear();
  stages.undoUnset=await capture('r64-undo-unset');
  assert.deepEqual(negatives(stages.undoUnset),negatives(stages.both));
  records.unsetUndoRestoredAbsence=true;

  for(const label of ['Closed Control','Multi Control','Curve Control']){
    await select(label);assert.deepEqual(await selected(),[label]);assert.equal(await by(CAP),undefined);
  }
  await screen('r64-ineligible');
  await select(PATH);await select(LINE,8);
  assert.deepEqual(await selected(),[LINE,PATH].sort());
  assert.equal(await by(CAP),undefined);
  await screen('r64-mixed');
  await clear();assert.equal(await by(CAP),undefined);
  records.negative=['closed path','multiple segments','curve','open/open mixed','no selection'];
  const savedPath=await saved('authored',both);
  await open(savedPath);
  assert.equal(await paletteUndo(),false,'cold source open starts clean history');
  stages.reopened=await view('r64-reopened');
  assert.deepEqual(raw(stages.reopened),raw(stages.both));
  await select(PATH);await showCap('Square');await screen('r64-reopened-rail');
  await clear();

  // Save changes the download target, so restore it before actual File Export.
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:join(work,'image-downloads')});
  const png=await download('authored', 'png',{inspectDocument:d=>assert.deepEqual(d.pages,both.pages)});
  stages.png={...sample(screenPng(png.raw),dpr,[0,0]),request:png.request};
  assert.deepEqual(stages.png.dimensions,[252*dpr,240*dpr]);
  const svg=(await download('authored','svg')).raw.toString();
  assert.match(svg,/<path id="r56-line"/);assert.doesNotMatch(svg,/<image\b|data:image\//);
  stages.svg=sample(await rasterizeDownloadedSvg(js,svg,dpr),dpr,[16,16]);
  assert.deepEqual(stages.svg.dimensions,[284*dpr,272*dpr]);
  probes(stages.png,'square');probes(stages.svg,'square');
}
