// Pen wire points use the transformed local top-left, unlike .op's pivot.
export function penLayoutTopLeft(node){
  const x=node.x??0,y=node.y??0;
  if(!node.rotation)return [x,y];
  const angle=-node.rotation*Math.PI/180,s=Math.sin(angle),c=Math.cos(angle);
  const offsets=[[0,0],[node.width,0],[0,node.height],[node.width,node.height]];
  const corners=offsets.map(([dx,dy])=>[x+c*dx-s*dy,y+s*dx+c*dy]);
  return [Math.min(...corners.map(p=>p[0])),Math.min(...corners.map(p=>p[1]))];
}

export function compact(value,indent=''){
  const encoded=JSON.stringify(value);
  if(value===null||typeof value!=='object'||encoded.length<=195)return encoded;
  const array=Array.isArray(value),next=indent+'  ';
  return (array?'[':'{')+'\n'+Object.entries(value).map(([k,v])=>
    next+(array?'':JSON.stringify(k)+': ')+compact(v,next)).join(',\n')+'\n'+indent+(array?']':'}');
}
