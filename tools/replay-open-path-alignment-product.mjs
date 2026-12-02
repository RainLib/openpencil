// Real CanvasKit Path alignment, native navigation and File downloads.
import assert from 'node:assert/strict';
import {mkdir,readdir,readFile,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {until} from './replay-layer-tree-browser.mjs';

const IDS=[2030,2031,2032,2033,2034,2035];
const NAMES=['Align left','Align center','Align right','Align top','Align middle','Align bottom'];
const point=({b:[x,y,r,d]})=>[(x+r)/2,(y+d)/2];
const PATH='Open Horizontal', ROOT='Root Horizontal';

export async function replayOpenPathAlignment({b,trace,fixture,paths,out,work,tag,authored,ui,by,row,
  open,clear,fileChoice,paletteUndo,saveShot}){
  const {cdp,js,click,key,stable,shot}=b;
  const atX=x=>{
    const doc=structuredClone(fixture);
    doc.pages[0].children[0].children.find(n=>n.id==='r56-path').x=x;
    return doc;
  };
  const saveDir=join(work,'alignment-downloads');await mkdir(saveDir);
  await cdp('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:saveDir});
  const readSaved=async(doc)=>{
    await fileChoice(/^Save$/);
    const f=await until(async()=>{
      const name=(await readdir(saveDir)).find(n=>n.endsWith('.op'));
      if(!name)return null;
      const path=join(saveDir,name);const bytes=await readFile(path);
      try{return {path,bytes,value:JSON.parse(bytes)};}catch{return null;}
    },'real File download');
    assert.deepEqual(f.value.pages,doc.pages,'only the requested Path placement can change');
    await rm(f.path);return f.bytes;
  };
  const actual=()=>ui().then(items=>items.filter(i=>IDS.includes(Number(i.id))));
  const check=async disabled=>{
    const entries=await until(async()=>{const a=await actual();return a.length===6&&a;},'six painted alignment actions');
    assert.deepEqual(entries.map(e=>[e.n,e.r,e.disabled==='true']),NAMES.map(n=>[n,'button',disabled]));
    assert.ok(entries.every(e=>e.b[1]===193&&e.b[3]===217));
    return entries;
  };
  const select=async(label,modifiers=0)=>{
    await click(point(await row(label)),{modifiers});await stable();
    await until(async()=> (await row(label)).sel==='true',label+' selected');
  };
  const frame=async()=>{
    await select('Alignment Frame');
    await key('2','Digit2',8);await stable();
    await clear();
  };
  const focus=async id=>until(()=>js('document.activeElement?.dataset?.opA11yId==='+JSON.stringify(String(id))),
    'actual focus on '+id);
  const screen=async name=>{await stable();await saveShot('r71-'+name,await shot());};
  if(trace.width===820){
    await cdp('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:'dark'},
      {name:'prefers-reduced-motion',value:'reduce'}]});
  }
  if(authored){
    await open(join(authored,tag+'-aligned.op'));await frame();
    assert.equal(await paletteUndo(),false);
    await select(PATH);await check(false);await screen('cold-nested');
    await readSaved(atX(55));
    await select(ROOT);await check(true);await screen('cold-root');
    return {freshProfile:true,x:55,rootDisabled:true};
  }
  await open(paths.none);await frame();
  await select(ROOT);const root=await check(true);await screen('root-disabled');
  await click(point(root[0]));await stable();
  assert.equal(await js('document.activeElement?.dataset?.opA11yId==="2030"'),false);
  await readSaved(fixture);assert.equal(await paletteUndo(),false);

  await select(PATH);const nested=await check(false);await screen('nested-enabled');
  await click(point(nested[0]));await focus(2030);await screen('pointer-left');
  // The visible alignment button is mirrored into the real event domain.
  await key('Tab');await focus(2031);
  await key('Enter');await focus(2031);await screen('keyboard-center');
  await writeFile(join(out,tag+'-aligned.op'),await readSaved(atX(55)));
  await key('z','KeyZ',2);await readSaved(atX(0));
  await key('z','KeyZ',2);await readSaved(fixture);
  assert.equal(await paletteUndo(),false);
  await key('z','KeyZ',10);await readSaved(atX(0));
  await key('z','KeyZ',10);await readSaved(atX(55));

  await select(ROOT);await check(true);
  assert.equal(await js('document.activeElement?.dataset?.opA11yId==="2031"'),false,'no stale Path action after selection');
  for(const label of ['Filled Rectangle','Open Diagonal']){
    await select(label);assert.deepEqual(await actual(),[],'the standalone Path strip must be absent on '+label);
    await screen(label==='Filled Rectangle'?'rectangle':'line');
  }
  await select(PATH);await check(false);
  await select(ROOT,8);assert.deepEqual(await actual(),[],'open/open mixed has no new controls');await screen('mixed');
  await clear();assert.deepEqual(await actual(),[]);

  await select(PATH);await check(false);
  const rail=await by(2000);
  await click([rail.b[0]+116,rail.b[1]+18]);
  await until(async()=> (await actual()).length===0,'Code tab takes over the Path panel');
  await screen('code');
  await click([rail.b[0]+47,rail.b[1]+18]);await check(false);
  await readSaved(atX(55));
  return {root,nested,savedX:55,undo:[0,50],redo:[0,55],codeAndDesign:true,negative:['root','rect','line','mixed','none']};
}
