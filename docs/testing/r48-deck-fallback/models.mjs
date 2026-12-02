// Competing interpretations of the externally photographed poses, in CSS px.
export const gutter=52, inspector=229;

export function launchPredictions(rank,left,[w,h],order,last) {
  const closest=x=>Object.entries(rank.projected).map(([id,[l,t,r,b]])=>[
    id,Math.hypot(x-(l+r)/2,h/2-(t+b)/2)
  ]).sort((a,b)=>a[1]-b[1]);
  const strip=closest((w+left+gutter)/2);
  return {
    winner: {
      strip:strip[0][0], stripWithoutGutter:closest((w+left)/2)[0][0], fullCenter:rank.center[0],
      boundary:rank.edge[0], rawCoverage:rank.raw[0]??null, exposedCoverage:rank.ink[0]??null,
      firstVisible:rank.firstVisibleExposed, lastSelection:last, firstSlide:order[0],
    },
    stripMargin:strip[1][1]-strip[0][1],
  };
}

export function returnPrediction(rank,left,view,zoom,rightInset=inspector) {
  const [w,h]=view, x=left+gutter, y=h/2, right=w-rightInset;
  const factor=(right-x)/(w-x);
  const projected=Object.fromEntries(Object.entries(rank.projected).map(([id,edges])=>[
    id,edges.map((p,i)=>{const pivot=i%2?y:x;return pivot+(p-pivot)*factor;})
  ]));
  const editable=id=>{
    const [l,t,r,b]=projected[id];
    return Math.min(r,right)>Math.max(l,x) && Math.min(b,h)>Math.max(t,52);
  };
  return {zoom:zoom*factor,projected,editable};
}

// Do not mistake an occluding panel or toolbar edge for a frame edge. Narrow
// samples sometimes also contain a small same-color chip. Report such edge
// outliers as ambiguous; do not discard them to improve the fit.
export function returnResiduals(actual,expected,view) {
  const samples=[];
  for (const [id,{bounds}] of Object.entries(actual.plates)) {
    const {left,right,top}=actual.mask;
    for (const [edge,p] of bounds.entries()) {
      const cuts=edge%2?[top,view[1]]:[left,left+8,left+44,right];
      if(cuts.some(q=>Math.abs(p-q)<=2))continue;
      samples.push({id,edge,measured:p,expected:expected.projected[id][edge],residual:p-expected.projected[id][edge]});
    }
  }
  return samples;
}
