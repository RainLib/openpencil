import assert from 'node:assert/strict';
import {join} from 'node:path';
import {evaluate} from '../r27-presentation/capture.mjs';
import {photograph} from '../r48-deck-fallback/optics.mjs';
import {difference,fitCamera,predictCamera} from './camera-fit.mjs';

const delta=(a,b)=>a.map((x,i)=>x-b[i]);
const plus=(a,b)=>a.map((x,i)=>x+b[i]);
const maxAbs=a=>Math.max(...a.map(Math.abs));
const mid=(a,b)=>(a+b)/2;

// Snapshots are external to Pen and OpenPencil. The R48 model is only an
// initial search direction when the working strip is blank. It is not
// passed to the measured camera fit.
export async function revealCamera({browser,out,key,boards,view,pose,before,after,wheel,entry=false,entryFit}) {
  const [w,h]=view;
  const start=entryFit??{pan:pose.chosen,zoom:before.zoom};
  const expected=entry?start:predictCamera(start.pan,start.zoom,view,before.mask.left);
  const mask={left:before.mask.left+58,right:Math.min(after.mask.right,entry?w:w-229)-6,
    top:68,bottom:h-66,strict:true};
  assert(mask.right-mask.left>42 && after.zoom>0);
  const target=[mid(mask.left,mask.right),mid(mask.top,mask.bottom)], gain=pose.gain;
  const wheelRecords=()=>evaluate(browser,'r48Wheels');
  const initial=(await wheelRecords()).length;
  const samples=[];
  let sent=[0,0];
  async function move(amount) {
    await wheel(...amount);
    sent=plus(sent,amount);
  }
  async function snap(phase) {
    const events=(await wheelRecords()).slice(initial);
    assert(events.every(e=>e.trusted));
    const total=events.reduce((v,e)=>plus(v,[e.dx,e.dy]),[0,0]);
    const plate=await photograph(browser,join(out,`${key}-reveal-${phase}.png`),mask);
    const s={phase,sent,wheel:total,events:events.length,plates:plate};
    samples.push(s);
    return s;
  }
  const begin=await snap('origin');
  const rough=(id,s)=>{
    const [x,y,dw,dh]=boards[id],b=s.plates[id]?.bounds;
    if(!b)return [x+dw/2,y+dh/2].map((p,i)=>p*expected.zoom+expected.pan[i]-s.sent[i]*gain[i]);
    return [[mask.left,mask.right,dw],[mask.top,mask.bottom,dh]].map(([lo,hi,d],i)=>{
      if(b[i]>lo+2 && b[i+2]<hi-2)return mid(b[i],b[i+2]);
      if(b[i]>lo+2)return b[i]+d*after.zoom/2;
      if(b[i+2]<hi-2)return b[i+2]-d*after.zoom/2;
      return mid(lo,hi);
    });
  };
  const ids=Object.keys(boards).sort((a,b)=>{
    const score=id=>Math.hypot(...delta(rough(id,begin),target));
    return Number(!begin.plates[a])-Number(!begin.plates[b])||score(a)-score(b);
  });
  let anchor,board;
  for(const id of ids) {
    const from=samples.at(-1);
    const amount=delta(rough(id,from),target).map((v,i)=>v/gain[i]);
    if(maxAbs(amount)>2)await move(amount);
    const snapAt=await snap(`seek-${id}`);
    if(snapAt.plates[id]){anchor=snapAt;board=id;break;}
  }
  async function at(total,phase) {
    // The emulated browser's DOM deltas need not equal the CDP command
    // deltas. Use the sent units for inverse gestures and the observed
    // units for every regression row.
    const amount=delta(total,sent);
    if(maxAbs(amount)>.01)await move(amount);
    return snap(phase);
  }
  if(!anchor) {
    await at([0,0],'origin-restored');
    return {mask,samples,events:(await wheelRecords()).slice(initial),fit:null,failure:'no board recovered'};
  }
  // Bring opposite document edges into the crop. The paired small steps
  // near each rim calibrate each axis with the very same landed pixels.
  // Overshoot each half-width slightly. A plate spanning the entire
  // aperture can be off centre even after the rough centring move.
  const half=boards[board][2]*after.zoom/2, step=Math.max(20,half+12);
  const centered=plus(anchor.sent,delta(rough(board,anchor),target).map((v,i)=>v/gain[i]));
  await at(centered,'centre');
  await at(plus(centered,[-step/gain[0],-18/gain[1]]),'left');
  await at(plus(centered,[(-step+14)/gain[0],-3/gain[1]]),'left-small');
  await at(plus(centered,[step/gain[0],14/gain[1]]),'right');
  await at(plus(centered,[(step-13)/gain[0],28/gain[1]]),'right-small');
  const restored=await at([0,0],'origin-restored');
  const check=await at(centered,'centre-repeated');
  const centre=samples.find(s=>s.phase==='centre');
  const repeatBounds=check.plates[board]?.bounds, firstBounds=centre.plates[board]?.bounds;
  const drift=firstBounds&&repeatBounds?maxAbs(delta(firstBounds,repeatBounds)):null;
  const final=await at([0,0],'before-edit');
  const fit=fitCamera(samples,boards,mask);
  const model=Object.fromEntries((entry?['keep']:['inspector','center','chrome-mid','full-width','keep']).map(mode=>{
    const predicted=predictCamera(start.pan,start.zoom,view,before.mask.left,mode);
    return [mode,{predicted,residual:fit?difference(fit,predicted):null}];
  }));
  return {mask,board,samples,fit,model,drift,observedZoom:after.zoom,
    restored:restored.plates,initial:begin.plates,final:final.plates,events:(await wheelRecords()).slice(initial)};
}

export function qualified(r) {
  return !!(r.fit && r.fit.edges>=16 && r.fit.rms<1.6 && r.drift!==null && r.drift<=2.5 &&
    r.fit.gain.every(g=>g>.75 && g<2) && Math.abs(r.fit.zoom-r.observedZoom)<.008 &&
    r.fit.holdout.length===2 && r.fit.holdout.every(v=>Number.isFinite(v.heldRms) && v.heldRms<1.8));
}
