// Product CanvasKit, its real File chooser/download, and a fresh Chrome profile.
import assert from 'node:assert/strict';
import {mkdir,readdir,readFile,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';

const TRIGGER=2036, TEXT=2037, CAP=2025, LEFT=2030;
const ROOT='Root Horizontal', NESTED='Open Horizontal';
const rootNote='Root note\n第二行';
const childNote='>Nested note\nFrame context';
const point=({b:[x,y,r,d]})=>[(x+r)/2,(y+d)/2];

export async function replayOpenPathContext({b,trace,fixture,paths,out,work,tag,authored,ui,by,row,
  open,clear,fileChoice,paletteUndo,saveShot}){
  const {cdp,js,click,key,stable,shot}=b;
  const {width,height,dpr}=trace;
  const reduce=()=>cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:'dark'},
    {name:'prefers-reduced-motion',value:'reduce'}]});
  if(width===820)await reduce();
  const document=(root,child)=>{
    const doc=structuredClone(fixture);
    const [frame,rootPath]=doc.pages[0].children;
    if(root!==undefined)rootPath.explain=root;
    if(child!==undefined)frame.children.find(n=>n.id==='r56-path').explain=child;
    return doc;
  };
  const downloads=join(work,'context-downloads');await mkdir(downloads);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloads});
  const saved=async(root,child)=>{
    await fileChoice(/^Save$/);
    const f=await until(async()=>{
      const name=(await readdir(downloads)).find(n=>n.endsWith('.op'));
      if(!name)return null;
      const path=join(downloads,name);const bytes=await readFile(path).catch(()=>null);
      try{return {path,bytes,doc:JSON.parse(bytes)};}catch{return null;}
    },'real File Save result');
    assert.deepEqual(f.doc.pages,document(root,child).pages,'only the requested explain field differs');
    await rm(f.path);return f.bytes;
  };
  const screen=async(name)=>{await stable();await saveShot('r74-'+name,await shot());};
  const wheel=(dy,h=height)=>cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-95,y:h-99,deltaX:0,deltaY:dy});
  const select=async(label,modifiers=0)=>{
    await click(point(await row(label)),{modifiers});await stable();
    await until(async()=> (await row(label)).sel==='true',label+' selected');
    await wheel(-1600);await stable();
  };
  const trigger=async expanded=>{
    const button=await until(async()=>{const t=await by(TRIGGER);return t?.expanded===String(expanded)&&t;},'real Context disclosure');
    assert.equal(button.n,'Context');assert.equal(button.r,'button');assert.equal(button.b[1],127);
    assert.equal(button.b[3]-button.b[1],22);
    if(!expanded)assert.equal(await by(TEXT),undefined);
    return button;
  };
  const field=async value=>{
    const f=await until(async()=>{const e=await by(TEXT);return e&&(e.value??'')===value&&e;},'actual note value '+JSON.stringify(value));
    assert.equal(f.r,'textbox');assert.equal(f.multiline,'true');assert.equal(f.n,'Context information');
    assert.equal(f.b[1],155);assert.equal(f.b[3]-f.b[1],56);
    return f;
  };
  const ime=()=>until(()=>js('document.activeElement?.id==="op-ime-input"'),'real Context IME input');
  const focus=id=>until(()=>js('document.activeElement?.dataset?.opA11yId==='+JSON.stringify(String(id))),'real focus '+id);
  const type=async (head,second)=>{
    await cdp('Input.insertText',{text:head});await key('Enter');
    await cdp('Input.insertText',{text:second});
  };
  const measureStroke=async expanded=>{
    const expectedAlign=expanded?262:193;
    assert.equal((await by(LEFT)).b[1],expectedAlign);
    const before=(await by(CAP))?.b??null;
    if(width===820){assert.equal(before,null);await wheel(expanded?320:200);await stable();}
    const align=await until(()=>by(LEFT),'Alignment remains visible for the offset check');
    const cap=await until(()=>by(CAP),'the actual Cap bounds after scroll');
    const scroll=expectedAlign-align.b[1];
    const capTop=cap.b[1]+scroll, widthTop=capTop-46;
    const [x,y]=point(cap);
    await click([x,y-46]);await ime();
    const imeY=await js('document.activeElement.getBoundingClientRect().y');
    assert.equal(imeY+scroll,widthTop+24);
    assert.equal(capTop,expanded?776:707);
    await key('Escape');await wheel(-1600);await stable();
    await trigger(expanded);
    return {alignmentTop:expectedAlign,capTop,widthTop,scroll,capAtTop:before,visibleCap:cap.b,imeY};
  };

  if(authored){
    await open(join(authored,tag+'-context.op'));await clear();assert.equal(await paletteUndo(),false);
    for(const [label,note] of [[ROOT,rootNote],[NESTED,childNote]]){
      await select(label);await trigger(true);await field(note);
      assert.equal((await by(LEFT)).b[1],262);
      await screen(label===ROOT?'cold-root':'cold-nested');
    }
    const reopenedGeometry=await measureStroke(true);
    await saved(rootNote,childNote);
    return {freshProfile:true,rootNote,childNote,collapseIsUiOnly:true,reopenedGeometry};
  }

  await open(paths.none);await clear();
  await select(ROOT);const closed=await trigger(false);
  assert.equal((await by(LEFT)).disabled,'true');assert.equal((await by(LEFT)).b[1],193);
  await screen('root-closed');
  await click(point(closed));await focus(TRIGGER);await trigger(true);await field('');
  assert.equal((await by(LEFT)).b[1],262);
  await key('Tab');await ime();
  await type('Discard','不要');await field('Discard\n不要');await screen('root-draft');
  await key('Escape');await focus(TRIGGER);await field('');
  await saved();assert.equal(await paletteUndo(),false);

  await click(point(await field('')));await ime();await type('Root note','第二行');
  await field(rootNote);await key('Enter','Enter',2);await focus(TRIGGER);await field(rootNote);
  await saved(rootNote);await screen('root-saved');
  await key('z','KeyZ',2);await saved();
  await key('z','KeyZ',10);await saved(rootNote);

  await select(NESTED);await trigger(false);const collapsedGeometry=await measureStroke(false);
  await click(point(await trigger(false)));await focus(TRIGGER);
  const noteRect=await field('');assert.notEqual((await by(LEFT)).disabled,'true');
  await key('Tab');await ime();await type('Nested note','Frame context');
  await field('Nested note\nFrame context');
  await click([noteRect.b[0]+8,noteRect.b[1]+8]);await ime();
  await cdp('Input.insertText',{text:'>'});await field(childNote);
  await select(ROOT);await trigger(true);await field(rootNote);
  await saved(rootNote,childNote);
  await key('z','KeyZ',2);await saved(rootNote);
  await key('z','KeyZ',10);await saved(rootNote,childNote);
  await select(NESTED);await field(childNote);const expandedGeometry=await measureStroke(true);await screen('nested-saved');
  await click(point(await trigger(true)));await focus(TRIGGER);await trigger(false);
  assert.equal((await by(LEFT)).b[1],193);await screen('nested-collapsed');
  await key('Enter');await field(childNote);await trigger(true);
  await key('Tab');await ime();await key('Tab','Tab',8);await focus(TRIGGER);

  const short=width===820?578:null;
  let shortTab=null;
  if(short){
    await b.size(width,short,dpr);await reduce();await wheel(-1600,short);await stable();
    assert.equal(await by(CAP),undefined);
    await wheel(392,short);await stable();
    assert.equal(await by(CAP),undefined);
    assert.equal(await by(TRIGGER),undefined,'offscreen Context never steals the Width key');
    await click([730.75,546]);await ime();await key('Tab');await focus(CAP);
    const cap=await by(CAP);assert.deepEqual(cap.b,[691.5,542,770,566]);assert.equal(cap.value,'None');
    await screen('short-expanded-cap');shortTab={viewport:[width,short],cap:cap.b};
    await b.size(width,height,dpr);await reduce();await wheel(-1600);await stable();
  }

  for(const label of ['Filled Rectangle','Open Diagonal']){
    await select(label);assert.equal(await by(TRIGGER),undefined,'no standalone Path controls for '+label);
    await screen(label==='Filled Rectangle'?'rectangle':'line');
  }
  await select(NESTED);await select(ROOT,8);assert.equal(await by(TRIGGER),undefined);
  assert.ok((await ui()).filter(i=>i.r==='treeitem'&&i.sel==='true').length>1);
  await clear();assert.equal(await by(TRIGGER),undefined);
  await writeFile(join(out,tag+'-context.op'),await saved(rootNote,childNote));
  return {rootNote,childNote,exactUndoRedo:true,shortTab,closed:closed.b,noteRect:noteRect.b,collapsedGeometry,expandedGeometry};
}
