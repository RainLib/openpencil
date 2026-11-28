import {deflateSync} from 'node:zlib';

export function png(width,height,pixel) {
  const u32=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n);return b;};
  function chunk(tag,bytes){
    const body=Buffer.concat([Buffer.from(tag),bytes]);
    let crc=0xffffffff;
    for(const c of body){
      crc^=c;
      for(let k=0;k<8;k++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return Buffer.concat([u32(bytes.length),body,u32((~crc)>>>0)]);
  }
  const stride=width*3+1,raw=Buffer.alloc(height*stride);
  for(let y=0;y<height;y++)for(let x=0;x<width;x++){
    const p=pixel(x,y),i=y*stride+x*3+1;
    raw[i]=p[0];raw[i+1]=p[1];raw[i+2]=p[2];
  }
  return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),
    chunk('IHDR',Buffer.concat([u32(width),u32(height),Buffer.from([8,2,0,0,0])])),
    chunk('IDAT',deflateSync(raw,{level:9})),chunk('IEND',Buffer.alloc(0))]);
}
