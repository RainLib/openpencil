import assert from 'node:assert/strict';

export const frame='r144-frame', text='r144-text', vector='r144-vector';
export const dpr=2;
export const markers=[
  {id:'r144-register-a',at:[-15,-34],rgb:[29,207,142]},
  {id:'r144-register-b',at:[329,294],rgb:[253,184,60]},
];
export const cropOrigin=[132,204];
const maximum=(a,b)=>Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1]),Math.abs(a[2]-b[2]));

function deepFind(nodes,id){
  for(const n of nodes??[]) {
    if(n.id===id)return n;
    const child=deepFind(n.children,id);
    if(child)return child;
  }
}
export const page=doc=>doc.pages[0];
export const node=(doc,id)=>deepFind(page(doc).children,id);

export function fixture(authored) {
  const doc=structuredClone(authored), group=node(doc,frame);
  assert.deepEqual([group.width,group.height],[318,275]);
  assert.equal(group.effects[0].type,'shadow');
  assert.equal(node(doc,text).fontSize,42);
  for(const m of markers)page(doc).children.push({
    type:'rectangle',id:m.id,name:m.id,x:group.x+m.at[0],y:group.y+m.at[1],width:6,height:6,
    fill:[{type:'solid',color:'#'+Buffer.from(m.rgb).toString('hex').toUpperCase()}],
  });
  return doc;
}

export function applied(before,ids,kind) {
  const doc=structuredClone(before);
  if(kind==='effect') {
    assert(ids.length===1&&[frame,text].includes(ids[0]),'single supported effect owner');
    (node(doc,ids[0]).effects??=[]).push({type:'shader',preset:'ascii'});
  } else {
    assert.equal(kind,'fill');
    for(const id of ids)node(doc,id).fill.unshift({type:'shader',preset:'iridescent_glass'});
  }
  return doc;
}

function markerBox(image,m,near){
  const [left,top,right,bottom]=near??[0,0,image.width,image.height];
  let [x,y,r,b]=[right,bottom,-1,-1];
  for(let j=Math.max(top,0);j<Math.min(bottom,image.height);j++)
    for(let i=Math.max(left,0);i<Math.min(right,image.width);i++){
      if(maximum(m.rgb,image.pixel(i,j))>1)continue;
      x=Math.min(x,i);y=Math.min(y,j);r=Math.max(r,i);b=Math.max(b,j);
    }
  if(r<0)return null;
  assert([6*dpr,6*dpr-1].includes(r-x+1)&&[6*dpr,6*dpr-1].includes(b-y+1),'marker fits actual 100%');
  // The interior starts at ceil(physical edge) for a subpixel origin.
  // This replay registers and holds the same phase; no resampling.
  return [x-m.at[0]*dpr,y-m.at[1]*dpr];
}

export const firstMark=image=>markerBox(image,markers[0]);
export function register(image,expected) {
  const origins=markers.map(m=>{
    const near=expected?.map((v,i)=>v+m.at[i]*dpr);
    const roi=near&&[near[0]-3,near[1]-3,near[0]+6*dpr+3,near[1]+6*dpr+3];
    return markerBox(image,m,roi);
  });
  assert(origins.every(Boolean),'both independent markers visible');
  assert.deepEqual(origins[0],origins[1],'registered zoom and device phase agree');
  if(expected)assert.deepEqual(origins[0],expected,'camera and device phase remain stable');
  return origins[0];
}

export const zones={
  // A background fill legitimately shows through near-black antialiasing.
  // Use only fully opaque black ink for the exact child-color invariant.
  glyph:{rect:[42,50,192,53],eligible:p=>p.every(v=>v===0),min:1000},
  vector:{rect:[84,167,126,48],eligible:p=>maximum([204,204,204],p)<=2,min:1000},
  // Sample the glass center in the clear strip below the selected text's
  // size label and above the vector, so editor chrome is never counted.
  paper:{rect:[9,132,180,14],eligible:p=>maximum([230,223,213],p)<=2,min:1000},
  outside:{rect:[-47,80,26,100],eligible:()=>true,min:1000},
};

export function paintDiff(before,after,from,to) {
  const measured={};
  for(const [name,{rect,eligible,min}] of Object.entries(zones)) {
    const [x,y,w,h]=rect.map(v=>v*dpr);
    let sampled=0,changed=0,max=0;
    for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++){
      const old=before.pixel(from[0]+i,from[1]+j);
      if(!eligible(old))continue;
      const diff=maximum(old,after.pixel(to[0]+i,to[1]+j));
      sampled++;changed+=diff>4;max=Math.max(max,diff);
    }
    assert(sampled>=min,name+': known baseline pixels establish visible witness');
    measured[name]={sampled,changed,max};
  }
  return measured;
}

export function verifyPaint(reading,kind) {
  const want={effect:['glyph','vector','paper'],fill:['paper'],text:['glyph'],unchanged:[]}[kind];
  assert(want,'known comparison');
  for(const [key,result] of Object.entries(reading))
    if(want.includes(key))assert(result.changed>=120,kind+' must change actual '+key+' raster');
    else assert.equal(result.max,0,kind+' must leave '+key+' exact');
}

export function layout(panel,preview,example,effect) {
  const near=(v,w)=>assert(Math.abs(v-w)<0.08,'geometry '+v+' expected '+w);
  const compact=panel[2]<=728;
  const width=compact?154.203:277.5,row=compact?16:20;
  near(preview[2],width);near(preview[3],width*9/16);
  for(const box of [example,effect]) {
    near(box[0]-preview[0],8);near(box[2],width-16);near(box[3],row);
  }
  near(effect[1]-example[1],row+2);
  near(preview[1]+preview[3]-(effect[1]+effect[3]),8);
  return [row,width-8,8+2*row+2];
}
