import assert from 'node:assert/strict';
import {join} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {evaluate,openScreencast} from '../r27-presentation/capture.mjs';
import {phases} from './phases.mjs';

const mid=([x,y,w,h])=>[x+w/2,y+h/2];
const center=([x,y,r,b])=>[(x+r)/2,(y+b)/2];
const sameEdge=(a,b,id)=>JSON.stringify(a.plates[id]?.bounds)===JSON.stringify(b.plates[id]?.bounds);
const zoomObserver=`()=>document.querySelector('[aria-label="Zoom level"]')?.textContent?.trim()??null`;

// Only the controls common to both published and local builds are compared
// by the analysis. The unmatched focus route intentionally records results
// without assuming that ArrowUp moves only focus in Pen.
export async function exercise({b,view,size,shape,record,select,press,point,control,find,wheel,selectedPdf}) {
  const receipts={};
  const escape=()=>press('Escape');
  const sample=(tag,want,shot=false)=>record(tag,want,{shot});
  const zoomWheel=()=>wheel(0,-140,2);
  const pan=async()=>{await wheel(56,-25);await wheel(31,-12);};

  await escape();await sample('initial',[],true);
  for(const id of ['A','C','B']) {
    await select(id);
    await sample(id+'-row',[id],true);
    await escape();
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
  await escape();await sample('c-panned-escape',[],true);
  await pan();await sample('c-unselected-panned',[],true);
  await escape();await sample('c-unselected-escape',[],true);
  await select('C');
  const beforeCollapse=await sample('c-before-collapse',['C']);
  const toggle=beforeCollapse.inspectorTrigger??beforeCollapse.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
  assert(toggle,'actual Inspector disclosure');
  await point(mid(toggle.rect));
  const collapsed=await sample('c-collapse',['C'],true);
  assert(!collapsed.panel.inspector,'actual inspector hidden');
  await select('C');await pan();
  await sample('c-collapsed-panned',['C']);
  await escape();await sample('c-collapsed-escape',[],true);

  await select('C');
  const compact=await sample('c-compact-row',['C']);
  const reopen=compact.inspectorTrigger??compact.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
  assert(reopen,'actual Inspector reopen button');
  await point(mid(reopen.rect));
  assert((await sample('c-reopen',['C'])).panel.inspector);

  await select('C');
  const original=await sample('c-before-arrow',['C']);
  await press('ArrowUp');
  const moved=await sample('c-arrow',undefined,true);
  receipts.focusOnlyArrow=moved.focus?.label!==original.focus?.label&&
    JSON.stringify(moved.selected)===JSON.stringify(original.selected);
  // A possible canvas nudge is not part of the expected reference geometry.
  if(moved.selected.includes('R48 C')&&moved.fields[2]?.value!==original.fields[2]?.value) {
    await press('z',process.platform==='darwin'?4:2);
    const undone=await sample('arrow-undo',['C']);
    assert.equal(undone.fields[2]?.value,original.fields[2]?.value);
    receipts.arrowNudged=true;
  }
  await escape();await sample('after-arrow-escape',undefined,true);

  // The name field Escape is a different owner. Use physical input focus.
  await select('C');
  const editable=await sample('c-before-name',['C']);
  await point(mid(editable.fields[0].rect));
  await sample('c-name-focus',['C']);
  await escape();await sample('c-name-escape',undefined,true);

  // Real Canvas press leaves the same board selected, but removes row focus.
  await select('C');
  const target=await sample('c-before-canvas',['C']);
  await point(center(target.plates.C.bounds));await sample('c-canvas-focus',['C']);
  await escape();await sample('c-canvas-escape',undefined,true);

  await select('C');await control('Export PDF');
  await sample('c-pdf-open',['C']);
  await escape();await sample('c-pdf-escape',undefined);
  // Some builds keep the list trigger focused, but not the export popup.
  receipts.pdfMenuClosed=!await find('Export all slides');
  await select('C');
  if(shape==='original')receipts.pdf=await selectedPdf();
  await pan();const before=await sample('c-before-play',['C']);
  await control('Present');await record('play',undefined,{stage:true,shot:true});
  await escape();const after=await record('play-return',['C'],{shot:true,wait:850});
  receipts.playRestored=sameEdge(before,after,'C');
  // The R69 discrepant snapshot followed this exact Play-return →
  // click → immediate Esc ordering. Retain it separately from steady Esc.
  await select('C');await escape();
  await sample('immediate-after-play-escape',[],true);
  receipts.trials=await phases({shape,size,evaluate:js=>evaluate(b,js),select,press,record,pan,zoomWheel,
    readZoom:zoomObserver});
  // The output 'view' comes from CDP, not the host's canvas model.
  receipts.observedViewport=(await b.call('Runtime.evaluate',{
    expression:'[innerWidth,innerHeight,devicePixelRatio]',returnByValue:true,
  })).result.value;
  assert.deepEqual(receipts.observedViewport,view);
  return receipts;
}

export async function sweep({b,out,size,shape,record,select,press,point,wheel}) {
  const pan=async()=>{await wheel(56,-25);await wheel(31,-12);};
  const zoomWheel=()=>wheel(0,-140,2);
  const run=(prefix,holds)=>phases({size,shape,prefix,evaluate:js=>evaluate(b,js),select,press,record,pan,zoomWheel,
    readZoom:zoomObserver,controls:holds.map(wait=>({id:'C',wait,perturb:true}))});
  const open=await run('open',[80,160,220,260,320,450,600,160,320,600]);
  await select('C');
  const prepared=await record('disclosure',['C']);
  const button=prepared.inspectorTrigger??prepared.nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
  assert(button);
  await point(mid(button.rect));
  assert.equal((await record('collapsed',['C'])).panel.inspector,null);
  const closed=await run('closed',[0,120,320,600]);
  const closedRow=await record('closed-unselected',[]);
  await select('C');
  const trigger=(await record('closed-selected',['C'])).nearInspector.find(e=>e.rect[2]>=18&&e.rect[2]<=36);
  await point(mid(trigger.rect));
  assert((await record('reopened',['C'])).panel.inspector);

  // A separate film witnesses composited content during the change, not
  // a timing gate. The measured sweep above has no concurrent capture.
  const cast=await openScreencast(out,'https://app.pen.dev');
  const films=[];
  try {
    for(const [name,wait] of [['interrupted',120],['settled',600]]) {
      await select('C');await record(name+'-start',['C']);
      await pan();await zoomWheel();await record(name+'-before',['C'],{shot:true});
      films.push(await cast.watch(b,join(out,name),async()=>{
        await select('C');await sleep(wait);await press('Escape');
      },610));
      await record(name+'-final',[],{shot:true});
    }
  } finally {
    cast.close();
  }
  return {trials:[...open,...closed],closedRow:closedRow.zoom,films};
}
