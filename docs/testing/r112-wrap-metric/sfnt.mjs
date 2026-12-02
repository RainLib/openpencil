// Read the default, unshaped glyph advances and outline bounds directly from
// the exact public TrueType bytes. This does not apply kerning or vary an axis.
export function sfnt(bytes) {
  const b=Buffer.from(bytes), u16=i=>b.readUInt16BE(i), s16=i=>b.readInt16BE(i),
    u32=i=>b.readUInt32BE(i), fixed=i=>b.readInt32BE(i)/65536;
  const table=Object.fromEntries(Array.from({length:u16(4)},(_,i)=>{
    const at=12+16*i;return [b.toString('ascii',at,at+4),u32(at+8)];
  }));
  const {head,hhea,hmtx,cmap,loca,glyf,fvar}=table;
  const unitsPerEm=u16(head+18), metrics=u16(hhea+34), longOffsets=s16(head+50)!==0;
  const formats=Array.from({length:u16(cmap+2)},(_,i)=>cmap+u32(cmap+8+8*i));
  const cmap12=formats.find(at=>u16(at)===12);
  if(cmap12===undefined)throw Error('matched font must have a Unicode format-12 cmap');
  const glyph=code=>{
    for(let k=0;k<u32(cmap12+12);k++){
      const at=cmap12+16+12*k, lo=u32(at), hi=u32(at+4);
      if(code>=lo&&code<=hi)return u32(at+8)+code-lo;
    }
    return 0;
  };
  const index=i=>longOffsets?u32(loca+4*i):2*u16(loca+2*i);
  const axes=fvar?Array.from({length:u16(fvar+8)},(_,i)=>{
    const at=fvar+u16(fvar+4)+i*u16(fvar+10);
    return {tag:b.toString('ascii',at,at+4),min:fixed(at+4),default:fixed(at+8),max:fixed(at+12)};
  }):[];
  function measure(text,size,tracking=0){
    const scale=size/unitsPerEm, caret=[0];
    let x=0, inkLeft=null, inkRight=null;
    const chars=Array.from(text);
    for(const [i,ch] of chars.entries()){
      const id=glyph(ch.codePointAt(0));
      if(id===0)throw Error('glyph missing for '+ch);
      if(index(id)!==index(id+1)){
        const at=glyf+index(id), left=x+s16(at+2)*scale, right=x+s16(at+6)*scale;
        inkLeft=inkLeft===null?left:Math.min(inkLeft,left);
        inkRight=inkRight===null?right:Math.max(inkRight,right);
      }
      x+=u16(hmtx+4*Math.min(id,metrics-1))*scale+(i<chars.length-1?tracking:0);
      caret.push(x);
    }
    return {advance:x,inkLeft,inkRight,caret};
  }
  return {unitsPerEm,axes,measure};
}
