export const palette = { A: '#F27264', B: '#45BB89', C: '#70A9F8' };

const positions = {
  A: [0, 0, 630, 420],
  B: [700, 110, 260, 300],
  C: [1030, 940, 500, 260],
};

export function draft(name) {
  if (name==='west') return { order: ['C','B','A'], boards:positions };
  if (name!=='east') throw new Error('Expected west or east');
  const boards=Object.fromEntries(Object.entries(positions).map(([id,[x,y,w,h]])=>[id,[1600-x-w,y+55,w,h]]));
  return { order:['A','C','B'], boards };
}

export function cases(name) {
  return [
    // Full-view centre is inside small B, although big A can cover more.
    ['inside-small', [815,240], 1, 'A', 'rail'],
    // Full-view centre is inside A, but B's centre is nearer.
    ['inside-large-edge', [605,240], 1, 'C', 'rail'],
    // B wins centre distance; A wins edge distance and (usually) raw area.
    ['gap-last-b', [657,240], 1, 'B', 'rail'],
    ['gap-last-c', [657,240], 1, 'C', 'rail'],
    // Remove the rail at precisely the same geometric pose.
    ['gap-clear-chrome', [657,240], 1, 'C', 'top-closed'],
    ['gap-half', [657,240], .5, 'C', 'top-open'],
    ['edge-pair', [1320,755], 1, 'A', 'rail'],
    // Blank: predicted nearest centre B, nearest rectangle C.
    ['blank-split', [1650,280], 1, 'A', 'rail'],
    // Blank on the other side, so camera and fixed order can disagree.
    ['blank-other-side', [-900,440], 1, 'B', 'top-open'],
    ['blank-half', [2370,200], .5, 'C', 'rail'],
  ].map(([key,[x,y],zoom,last,route])=>({key,center:name==='west'?[x,y]:[1600-x,y+55],zoom,last,route}));
}

export function controls(name) {
  return [
    ['blank-split-certified',[1650,280],1,'C','rail'],
    ['edge-only-open',[850,-413],1,'C','top-open'],
    ['edge-only-clear',[850,-413],1,'B','top-closed'],
    // In addition to the split, sample distinct off-screen distances where
    // proximity is not just the first or last item in the rail.
    ['blank-above',[400,-810],1,'C','rail'],
  ].map(([key,[x,y],zoom,last,route])=>({key,center:name==='west'?[x,y]:[1600-x,y+55],zoom,last,route,certify:true}));
}

export function sweep(name) {
  // Translate the picture past the A/B bisector while leaving viewport
  // width, document order, zoom preset and cleared selection independent.
  const points=name==='west'?[400,465,505,266]:[855,920,960,721];
  return points.map((x,i)=>({key:`bisector-${i}`,center:[x,name==='west'?240:295],
    zoom:i===3?.5:1,last:i%2?'A':'C',route:'rail',certify:true})).concat({
    ...cases(name).find(t=>t.key==='gap-last-c'),key:'gap-top-open',route:'top-open'
  });
}
