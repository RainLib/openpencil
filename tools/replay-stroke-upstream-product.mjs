// Record actual CanvasKit rail screenshots, including where section rules land.
import assert from 'node:assert/strict';
import {screenPng} from './replay-editor-pixels.mjs';
import {until} from './replay-layer-tree-browser.mjs';

const point=({b:[x,y,r,d]})=>[(x+r)/2,(y+d)/2];

export function railRules(png,rail,dpr){
  const [x,y,right,bottom]=rail;
  const xs=[8,24,74,117,165,199].map(o=>Math.floor((x+o)*dpr));
  assert.ok(xs.at(-1)<right*dpr);
  const rows=[];
  for(let yy=Math.ceil((y+32)*dpr);yy<Math.floor((bottom-6)*dpr);yy++){
    const rgb=xs.map(xx=>png.pixel(xx,yy).slice(0,3).join(','));
    if(rgb.every(v=>v===rgb[0])&&['49,49,49','50,50,53'].includes(rgb[0]))rows.push(yy);
  }
  return rows.filter((r,i)=>r!==rows[i-1]+1).map(r=>r/dpr);
}

export async function replayStrokeUpstream({b,trace,paths,open,ui,by,row,saveShot}){
  const {height,dpr}=trace;
  const {cdp,click,stable,shot}=b;
  await open(paths.none);
  const out={};
  let rail=await by(2000);
  const wheel=async deltaY=>{
    const x=rail.b[2]-100, y=Math.min(height-65,rail.b[3]-25);
    await cdp('Input.dispatchMouseEvent',{type:'mouseWheel',x,y,deltaX:0,deltaY});
    await stable();
  };
  const select=async label=>{
    await click(point(await row(label)));
    await until(async()=> (await row(label)).sel==='true',label+' selected');
    rail=await until(()=>by(2000),label+' Inspector');
  };
  const toggle=async()=>{
    await click(point(await until(()=>by(2010),'real Inspector button')));
    await stable();
  };
  for(const [kind,label] of [['path','Open Horizontal'],['line','Open Diagonal'],['rect','Filled Rectangle']]){
    await select(label);await wheel(-1800);
    const capture=async state=>{
      await stable();
      const png=await shot();await saveShot('r70-'+kind+'-'+state,png);
      const panel=await by(2000);
      const entry={panel:panel?.b??null,cap:(await by(2025))?.b??null,
        selection:(await ui()).filter(e=>e.r==='treeitem'&&e.sel==='true').map(e=>e.n),
        rules:panel?railRules(screenPng(png),panel.b,dpr):[]};
      (out[kind]??={})[state]=entry;
      return entry;
    };
    const top=await capture('open');
    const clipped=kind==='path'&&height<=700&&!!(await by(2030));
    assert.equal(!!top.cap,kind!=='rect'&&!clipped);
    assert.deepEqual(top.selection,[label]);
    await wheel(height<=700?240:76);
    const scrolled=await capture('scrolled');
    if(clipped)assert.ok(scrolled.cap,'scroll exposes Cap below Alignment');
    assert.deepEqual(scrolled.selection,[label]);
    await wheel(-1800);
    await toggle();
    await until(async()=>!await by(2000),'Inspector folded');
    const folded=await capture('folded');
    assert.deepEqual(folded.selection,[label]);
    assert.equal(folded.panel,null);
    await toggle();
    await until(()=>by(2000),'Inspector reopened');
    const reopened=await capture('reopened');
    assert.deepEqual(reopened,top);
  }
  return out;
}
