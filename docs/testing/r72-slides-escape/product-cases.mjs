import assert from 'node:assert/strict';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {phases} from './phases.mjs';

const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];

export async function exercise({b,size,shape,view,record,select,hit,find,focus,wheel,mirror,apiState,downloadSelected}) {
  const [w]=view;
  const receipts={};
  const escape=()=>b.key('Escape');
  const sample=(tag,want,shot=false)=>record(tag,want,{shot});
  const zoomWheel=()=>wheel(0,-140,2);
  const pan=async()=>{await wheel(56,-25);await wheel(31,-12);};
  const confirm=want=>until(async()=>JSON.stringify(await mirror())===JSON.stringify(want),'R68 mirror '+want.join(','));
  const initialVersion=(await apiState()).version;

  await escape();await sample('initial',[],true);
  for(const id of ['A','C','B']) {
    await select(id);
    const key='r48-'+id.toLowerCase();
    await confirm([key]);
    await sample(id+'-row',[id],true);
    await escape();
    await confirm([]);
    await sample(id+'-escape',[],true);
    await escape();
    await sample(id+'-second',[]);
  }

  await select('C');
  const zoomFrom=await sample('c-before-wheel',['C']);
  await pan();await sample('c-panned',['C'],true);
  await zoomWheel();
  const zoomed=await sample('c-zoomed',['C'],true);
  receipts.wheelChangedZoom=zoomFrom.zoom!==zoomed.zoom;
  await escape();await confirm([]);await sample('c-panned-escape',[],true);
  await pan();await sample('c-unselected-panned',[],true);
  await escape();await sample('c-unselected-escape',[],true);

  await select('C');
  const toggle=[w-34,72];
  assert((await sample('c-before-collapse',['C'])).panel.inspector);
  await b.click(toggle);
  assert.equal((await sample('c-collapse',['C'],true)).panel.inspector,null);
  await select('C');await pan();
  await sample('c-collapsed-panned',['C']);
  await escape();await sample('c-collapsed-escape',[],true);
  await select('C');
  await b.click(toggle);
  assert((await sample('c-reopen',['C'])).panel.inspector);

  await select('C');
  await sample('c-before-arrow',['C']);
  await b.key('ArrowUp','ArrowUp');
  const moved=await sample('c-arrow',['C'],true);
  receipts.focusOnlyArrow=moved.focus.label==='R48 A';
  assert(receipts.focusOnlyArrow);
  await escape();await sample('after-arrow-escape',[],true);

  await select('C');
  const editable=await sample('c-before-name',['C']);
  const [ix,iy]=editable.panel.inspector;
  await b.click([ix+74,iy+20]);
  await until(async()=>(await focus()).id==='op-ime-input','actual name edit');
  await sample('c-name-focus',['C']);
  await escape();
  await until(async()=>(await focus()).id!=='op-ime-input','name input released');
  await sample('c-name-escape',['C'],true);

  await select('C');
  const target=await sample('c-before-canvas',['C']);
  await b.click(center(target.plates.C.bounds));await sample('c-canvas-focus',['C']);
  await escape();await sample('c-canvas-escape',[],true);

  await select('C');
  await hit('Export PDF','button');
  await sample('c-pdf-open',['C']);
  await escape();
  await sample('c-pdf-escape',['C']);
  receipts.pdfMenuClosed=!await find('Export all slides');
  assert(receipts.pdfMenuClosed);
  if(shape==='original')receipts.pdf=await downloadSelected();
  await pan();
  const before=await sample('c-before-play',['C']);
  await hit('Present','button');
  await until(()=>find('Exit presentation'),'actual Deck stage');
  const stage=await record('play',undefined,{stage:true,shot:true});
  assert.deepEqual(Object.keys(stage.plates),['C']);
  await escape();
  await until(async()=>!(await find('Exit presentation')),'back in editor');
  const after=await record('play-return',['C'],{shot:true,wait:850});
  receipts.playRestored=JSON.stringify(before.plates.C.bounds)===JSON.stringify(after.plates.C.bounds);

  await select('C');await escape();
  await sample('immediate-after-play-escape',[],true);
  receipts.trials=await phases({shape,size,evaluate:b.js,select,press:b.key,record,pan,zoomWheel,
    readZoom:`()=>[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>e.getAttribute('aria-label')).find(t=>/^\\d+(?:\\.\\d+)?%$/.test(t||''))??null`});
  await confirm([]);
  receipts.version=[initialVersion,(await apiState()).version];
  assert.equal(...receipts.version,'Esc must not upload document content');
  return receipts;
}
