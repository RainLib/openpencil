// Independent camera fit from real fill edges and delivered wheel deltas.
// Each row is edge = pan + zoom * document edge - gain * wheelInput.
const dot=(a,b)=>a.reduce((sum,n,i)=>sum+n*b[i],0);
const rms=values=>Math.sqrt(values.reduce((s,v)=>s+v*v,0)/values.length);

function solve(rows) {
  const size=5,t=Array.from({length:size},()=>Array(size+1).fill(0));
  for(const {a,pixel} of rows)for(let i=0;i<size;i++) {
    for(let j=0;j<size;j++)t[i][j]+=a[i]*a[j];
    t[i][size]+=a[i]*pixel;
  }
  for(let i=0;i<size;i++) {
    let pivot=i;
    for(let j=i+1;j<size;j++)if(Math.abs(t[j][i])>Math.abs(t[pivot][i]))pivot=j;
    [t[i],t[pivot]]=[t[pivot],t[i]];
    const factor=t[i][i];
    if(Math.abs(factor)<1e-8)return null;
    t[i]=t[i].map(v=>v/factor);
    for(let j=0;j<size;j++)if(i!==j) {
      const k=t[j][i];
      t[j]=t[j].map((v,l)=>v-k*t[i][l]);
    }
  }
  return t.map(r=>r[size]);
}

function rowsFor(samples, boards, mask) {
  return samples.flatMap(({phase,plates,wheel})=>Object.entries(plates).flatMap(([id,{bounds}])=>{
    const [x,y,w,h]=boards[id], doc=[x,y,x+w,y+h];
    return bounds.flatMap((pixel,k)=>{
      const axis=k%2,lo=axis?mask.top:mask.left,hi=axis?mask.bottom:mask.right;
      if(pixel<=lo+2||pixel>=hi-2)return [];
      const a=[0,0,doc[k]/1000,0,0];
      a[axis]=1;
      a[3+axis]=-wheel[axis]/1000;
      return [{phase,id,k,a,pixel}];
    });
  }));
}

export function fitCamera(samples, boards, mask) {
  const rows=rowsFor(samples,boards,mask);
  const v=solve(rows);
  if(!v)return null;
  const [panX,panY,z,gX,gY]=v;
  const residual=rows.map(({a,pixel})=>pixel-dot(a,v));
  const holdout=[];
  for(const phase of ['left-small','right-small']) {
    const kept=rows.filter(r=>r.phase!==phase);
    const fitted=solve(kept);
    if(fitted)holdout.push({
      phase,pan:[fitted[0],fitted[1]],zoom:fitted[2]/1000,
      heldRms:rms(rows.filter(r=>r.phase===phase).map(({a,pixel})=>pixel-dot(a,fitted))),
    });
  }
  return {pan:[panX,panY],zoom:z/1000,gain:[gX/1000,gY/1000],edges:rows.length,
    rms:rms(residual),maxResidual:Math.max(...residual.map(Math.abs)),holdout};
}

export function predictCamera(pan,zoom,[w,h],railLeft,mode='inspector') {
  const left=railLeft+52;
  if(mode==='keep')return {zoom,pan};
  const factor=mode==='full-width'?(w-229)/w:(w-left-229)/(w-left);
  const x=mode==='center'?w/2:left,y=mode==='chrome-mid'?h/2+26:h/2;
  return {zoom:zoom*factor,pan:[x+(pan[0]-x)*factor,y+(pan[1]-y)*factor]};
}

export function difference(a,b) {
  return {zoom:a.zoom-b.zoom,pan:a.pan.map((p,i)=>p-b.pan[i])};
}
