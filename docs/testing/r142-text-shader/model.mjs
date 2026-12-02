import assert from 'node:assert/strict';

export const extent=[300,168], samples=[['glyphs',[17,18,254,79]],['rectangle',[30,114,168,32]]];
export const artwork='r142-art';
export const target=['r142-ink','r142-solid'];
export const stage=[70,233];
export const paintedBoard=[21,23,40];
const markerA=[29,207,141],markerB=[253,184,35];
const equal=(a,b)=>b.every((v,i)=>a[i]===v);
const max=(a,b)=>Math.max(...b.map((v,i)=>Math.abs(a[i]-v)));
export const edited=d=>d.pages[0].children.find(n=>n.id===artwork)?.children;

// Registration from two authored device-space marks, never from GUI fit or
// selection overlays. At 100%, each square is exactly 8 CSS px.
export function locate(image,dpr,firstOnly=false) {
  const pixel=(x,y,c)=>equal(image.pixel(x,y),c);
  const step=8*dpr;
  for(let y=100;y<image.height-step;y++)for(let x=96;x<image.width-step;x++) {
    if(!pixel(x,y,markerA)||!pixel(x+step-1,y+step-1,markerA))continue;
    if(firstOnly)return [x,y];
    const [r,b]=[x+dpr*288,y+dpr*156];
    if(r+step>=image.width||b+step>=image.height)continue;
    if(pixel(r,b,markerB)&&pixel(r+step-1,b+step-1,markerB))return [x,y];
  }
  return null;
}

export function crop(before,after,a,b,dpr,active=true) {
  const test=(offset,im,x,y)=>im.pixel(offset[0]+x,offset[1]+y);
  const results={};
  for(const [name,rect] of samples) {
    const [x,y,w,h]=rect.map(v=>v*dpr);
    let changed=0,blank=0,blankChanged=0,inkChanged=0;
    const inkColors=new Set();
    for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
      const from=test(a,before,i,j), to=test(b,after,i,j);
      if(max(from,to)>3)changed++;
      if(equal(from,paintedBoard)) {
        blank++;
        if(max(from,to)>3)blankChanged++;
      }
      if(name==='glyphs'&&equal(from,[232,236,248])) {
        if(max(from,to)>8)inkChanged++;
        inkColors.add([...to].slice(0,3).join(','));
      }
    }
    results[name]={changed,blank,blankChanged,inkChanged,distinctSolidInkOutput:inkColors.size};
  }
  if(active) {
    assert(results.glyphs.blank>3000&&results.glyphs.inkChanged>500,
      'actual opaque glyph ink changes, rather than painting a replacement rectangle');
    assert(results.glyphs.blankChanged<=Math.max(4,Math.ceil(results.glyphs.blank*.001)),
      `shader stays within glyph coverage: ${JSON.stringify(results.glyphs)}`);
    assert(results.glyphs.distinctSolidInkOutput>12,'runtime varying color, not the solid fallback');
    assert(results.rectangle.changed>1000,'the selected rectangle also receives the shader');
  } else {
    assert(Object.values(results).every(v=>v.changed===0),'Undo exactly restores both art crops');
  }
  return results;
}

export function movingInk(original,first,later,dpr) {
  const [x,y,w,h]=samples[0][1].map(v=>v*dpr);
  const pixel=(shot,i,j)=>shot.image.pixel(shot.origin[0]+i,shot.origin[1]+j);
  let changed=0;
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++) {
    if(equal(pixel(original,i,j),[232,236,248])&&max(pixel(first,i,j),pixel(later,i,j))>3)changed++;
  }
  assert(changed>100,`shader time moves actual glyph ink, not just the surrounding chrome (${changed})`);
  return changed;
}
