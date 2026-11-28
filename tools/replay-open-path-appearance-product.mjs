// CanvasKit input, real File commands, isolated cold reopen and paint sampling.
import assert from 'node:assert/strict';
import {mkdir,readdir,readFile,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';

const EYE=2038, OPACITY=2039, BLEND_MASK=2040, CONTEXT=2036, NOTE=2037, CAP=2025, LEFT=2030;
const ROOT='Root Horizontal', CHILD='Open Horizontal';
const alpha43=Math.fround(0.43), point=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const draft='R75 note\n保存后再打开';

export async function observeOpenPathAppearance({b,trace,paths,ui,by,row,open,clear,saveShot}){
  const {width,height}=trace,{cdp,click,shot,stable,move}=b;
  await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:'dark'},
    {name:'prefers-reduced-motion',value:'reduce'}]});
  await open(paths.none);await clear();
  const wheel=async deltaY=>{
    await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-88,y:height-96,deltaY,deltaX:0});
    await stable();
  };
  const settle=async()=>{await move([30,45]);await stable();await new Promise(r=>setTimeout(r,250));};
  const select=async(label,modifiers=0)=>{
    const node=await row(label);await click(point(node.b),{modifiers});await stable();
    await until(async()=> (await row(label)).sel==='true',label);
    await wheel(-1600);await settle();
  };
  const evidence={};
  for(const [label,kind] of [[ROOT,'root'],[CHILD,'frame']]){
    await select(label);evidence[kind]={};
    for(const open of [false,true]){
      const button=await by(CONTEXT);
      if(button.expanded!==String(open)){await click(point(button.b));await settle();}
      const state=open?'expanded':'closed';
      await saveShot('r75-inspect-'+kind+'-'+state,await shot());
      const [top,alpha,details]=await Promise.all([by(LEFT),by(OPACITY),by(BLEND_MASK)]);
      if(kind==='frame'&&!await by(CAP))await wheel(open?320:200);
      const [cap,left]=await Promise.all([by(CAP),by(LEFT)]);
      assert.ok((cap||kind==='root')&&left);
      const y=cap?cap.b[1]+top.b[1]-left.b[1]:null;
      evidence[kind][state]={alignment:top.b[1],appearance:alpha?alpha.b[1]-37:null,width:y===null?null:y-46,cap:y,
        opacity:alpha?.b??null,details:details?.b??null};
      await wheel(-1600);
    }
  }
  for(const label of ['Filled Rectangle','Open Diagonal','Locked Horizontal']){
    await select(label);assert.equal(await by(EYE),undefined);
    await saveShot('r75-neutral-'+label.toLowerCase().replaceAll(' ','-'),await shot());
  }
  await select(CHILD);await select(ROOT,8);assert.equal(await by(EYE),undefined);
  assert.ok((await ui()).filter(n=>n.r==='treeitem'&&n.sel==='true').length>1);
  await saveShot('r75-neutral-mixed',await shot());
  return evidence;
}

export async function replayOpenPathAppearance({b,trace,fixture,paths,out,work,tag,authored,ui,by,row,
  open,clear,fileChoice,paletteUndo,capture,saveShot}){
  const {width,height,dpr}=trace, {cdp,js,key,click,stable,shot}=b;
  const reduced=()=>cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:'dark'},
    {name:'prefers-reduced-motion',value:'reduce'}]});
  if(width===820)await reduced();
  const screen=async name=>{await stable();await saveShot('r75-'+name,await shot());};
  const wheel=async(dy,h=height)=>{await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x:width-88,y:h-96,deltaY:dy,deltaX:0});await stable();};
  const select=async (label,modifiers=0)=>{
    await click(point((await row(label)).b),{modifiers});await stable();
    await until(async()=> (await row(label)).sel==='true',label+' selected');
    await wheel(-1600);
  };
  const get=async(id,why=String(id))=>until(()=>by(id),why);
  const press=async(id)=>{await click(point((await get(id)).b));await stable();};
  const focus=id=>until(()=>js('document.activeElement?.dataset?.opA11yId==='+JSON.stringify(String(id))), 'focus '+id);
  const ime=()=>until(()=>js('document.activeElement?.id==="op-ime-input"'), 'actual appearance numeric input');
  const disclosure=async expanded=>{
    const t=await get(CONTEXT);
    if(t.expanded!==String(expanded))await press(CONTEXT);
    assert.equal((await get(CONTEXT)).expanded,String(expanded));
  };
  const docs=join(work,'appearance-downloads');await mkdir(docs);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:docs});
  const committed=async (change={},root={})=>{
    await fileChoice(/^Save$/);
    const f=await until(async()=>{
      const name=(await readdir(docs)).find(n=>n.endsWith('.op'));
      if(!name)return null;
      const file=join(docs,name), bytes=await readFile(file);
      try{return {file,bytes,doc:JSON.parse(bytes)};}catch{return null;}
    },'actual project download');
    const expected=structuredClone(fixture);
    const [frame,rootPath]=expected.pages[0].children;
    Object.assign(frame.children.find(n=>n.id==='r56-path'),change);Object.assign(rootPath,root);
    assert.deepEqual(f.doc.pages,expected.pages);assert.deepEqual(f.doc.variables,fixture.variables);
    await rm(f.file);return f.bytes;
  };
  const geometry=async(expanded)=>{
    const eye=await get(EYE), field=await get(OPACITY), details=await get(BLEND_MASK), left=await get(LEFT);
    assert.equal(eye.n,'Hide layer');assert.equal(field.n,'Opacity');assert.equal(field.r,'textbox');
    assert.equal(details.n,'Blend / Mask');assert.equal(details.expanded,'false');
    assert.equal(eye.b[3]-eye.b[1],24);assert.equal(field.b[1]-eye.b[1],29);
    assert.equal(field.b[3]-field.b[1],24);assert.equal(details.b[1],field.b[1]);
    assert.equal(left.b[1],expanded?262:193);
    return {appearance:eye.b[1]-8,eye:eye.b,field:field.b,details:details.b,left:left.b[1]};
  };
  const coverage=async(name,expected)=>{
    await key('Escape');await clear();
    const samples=await capture('r75-'+name);
    const value=samples.measured.path[0].probes.body;
    assert.equal(value,expected,name+' black stroke over white');
    assert.equal(samples.measured.path[0].probes.normal,0);
    return {effectiveAlpha:value,normal:samples.measured.path[0].probes.normal};
  };
  const shortcuts={undo:()=>key('z','KeyZ',2),redo:()=>key('z','KeyZ',10)};

  if(authored){
    await open(join(authored,tag+'-appearance.op'));await clear();assert.equal(await paletteUndo(),false);
    const redrawn=await coverage('cold-43',110);
    await select(CHILD);await disclosure(true);
    assert.equal((await get(NOTE)).value,draft);assert.equal((await get(OPACITY)).value,'43');
    const reopen=await geometry(true);await screen('cold-expanded');
    await select(ROOT);assert.equal((await get(OPACITY)).value,'100');
    await committed({explain:draft,opacity:alpha43});
    return {reopen,redrawn,retainedDraft:draft,boundRootValue:'$r75-opaque'};
  }

  await open(paths.none);await clear();
  const initial=await coverage('canvas-original',255);
  const stages={};
  for(const [kind,label] of [['root',ROOT],['frame',CHILD]]){
    await select(label);stages[kind]={};
    for(const expanded of [false,true]){
      await disclosure(expanded);
      const metrics=await geometry(expanded);const state=expanded?'expanded':'closed';
      await screen(kind+'-'+state);
      await wheel(100);const eye=await get(EYE);
      const scroll=metrics.eye[1]-eye.b[1];
      if(width===820)assert.ok(scroll>0);
      assert.equal((await get(OPACITY)).b[1]+scroll,metrics.field[1]);
      stages[kind][state]={...metrics,scroll,scrolledEye:eye.b};
      await screen(kind+'-'+state+'-scrolled');await wheel(-1600);
    }
    assert.equal(stages[kind].expanded.appearance-stages[kind].closed.appearance,69);
    await disclosure(false);
    await press(OPACITY);await ime();await key('Tab','Tab',8);await focus(EYE);
    await key('Tab');await ime();await key('Tab');await focus(BLEND_MASK);
    await committed();assert.equal(await paletteUndo(),false, 'unmodified opacity never authors a value');
  }

  await select(CHILD);await disclosure(true);
  await press(NOTE);await ime();await cdp('Input.insertText',{text:'R75 note'});await key('Enter');
  await cdp('Input.insertText',{text:'保存后再打开'});await key('Enter','Enter',2);await focus(CONTEXT);
  const typed={explain:draft};await committed(typed);
  await press(OPACITY);await ime();await key('a','KeyA',2);await cdp('Input.insertText',{text:'43'});
  await key('Tab','Tab',8);await focus(EYE);assert.equal((await get(OPACITY)).value,'43');
  const edited={...typed,opacity:alpha43};await committed(edited);
  const changed=await coverage('canvas-43',110);
  await shortcuts.undo();await committed(typed);
  const undone=await coverage('canvas-undone',255);
  await shortcuts.redo();await committed(edited);
  await select(CHILD);await disclosure(true);
  await press(EYE);await focus(EYE);assert.equal((await get(EYE)).n,'Show layer');
  assert.equal((await get(OPACITY)).readonly,'true');
  assert.equal((await row(CHILD)).sel,'true');await committed({...edited,visible:false});
  const hidden=await coverage('canvas-hidden',0);
  await shortcuts.undo();await committed(edited);
  await shortcuts.redo();await committed({...edited,visible:false});
  await select(CHILD);assert.equal((await get(EYE)).n,'Show layer');
  await press(EYE);assert.equal((await get(EYE)).n,'Hide layer');
  await committed({...edited,visible:true});
  await shortcuts.undo();await shortcuts.undo();await committed(edited);
  const restored=await coverage('canvas-restored',110);

  // Preserve the actual old pickers instead of silently removing their row.
  await select(CHILD);await disclosure(false);
  const compositing=async(index,rowIndex)=>{
    const [x,top,r,bottom]= (await get(2000)).b;
    const field=(await get(BLEND_MASK)).b, usable=r-x-24, half=(usable-8)/2;
    const triggerX=x+12+index*(half+8), triggerY=field[3]+6;
    await click([triggerX+half/2,triggerY+15]);await stable();
    assert.equal(await by(BLEND_MASK),undefined,'actual menu owns input');
    await screen(index?'mask-menu':'blend-menu');
    const popupW=index?Math.max(160,half):240, popupH=index?128:248;
    const popupX=Math.max(x,Math.min(triggerX,r-popupW)),below=triggerY+34;
    const popupY=below+popupH<=bottom?below:Math.max(top,triggerY-popupH-4);
    await click([popupX+36,popupY+4+rowIndex*30+15]);await stable();
    assert.equal((await get(BLEND_MASK)).expanded,'true');
  };
  await press(BLEND_MASK);await focus(BLEND_MASK);assert.equal((await get(BLEND_MASK)).expanded,'true');await screen('compositing');
  await compositing(0,2);await committed({...edited,blendMode:'multiply'});
  await shortcuts.undo();await committed(edited);
  await compositing(1,1);await committed({...edited,maskType:'alpha'});
  await shortcuts.undo();await committed(edited);
  await press(BLEND_MASK);assert.equal((await get(BLEND_MASK)).expanded,'false');

  for(const label of ['Filled Rectangle','Open Diagonal','Locked Horizontal']){
    await select(label);assert.equal(await by(EYE),undefined);assert.equal(await by(BLEND_MASK),undefined);
    assert.equal(await by(OPACITY),undefined);await screen(label.toLowerCase().replaceAll(' ','-'));
  }
  await select(CHILD);await select(ROOT,8);assert.equal(await by(EYE),undefined);
  assert.ok((await ui()).filter(x=>x.r==='treeitem'&&x.sel==='true').length>1);await screen('mixed');
  await clear();await writeFile(join(out,tag+'-appearance.op'),await committed(edited));
  return {stages,pixels:{initial,changed,undone,hidden,restored},alpha43,retainedDraft:draft,
    blendMaskRealMenus:true,negative:['Rectangle','Line','Locked Path','Mixed'],sameVariables:true};
}
