// Read PNG screenshots from the disposable Chromium replay without an
// imaging dependency. Only the 8-bit non-interlaced Chrome output is used.
import assert from 'node:assert/strict';
import {inflateSync} from 'node:zlib';

export function screenPng(base64) {
  const bytes = Buffer.from(base64, 'base64');
  assert.equal(bytes.readUInt32BE(0), 0x89504e47);
  const width = bytes.readUInt32BE(16);
  const height = bytes.readUInt32BE(20);
  const components = {2:3,6:4}[bytes[25]];
  assert.ok(bytes[24] === 8 && components && bytes[28] === 0);
  const data = [];
  for (let i = 8; i < bytes.length;) {
    const len = bytes.readUInt32BE(i);
    if (bytes.toString('ascii',i+4,i+8) === 'IDAT') data.push(bytes.subarray(i+8,i+8+len));
    i += len + 12;
  }
  const raw = inflateSync(Buffer.concat(data));
  const stride = width * components;
  const decoded = Buffer.alloc(stride*height);
  const paeth = (a,b,c) => {
    const p=a+b-c, pa=Math.abs(p-a), pb=Math.abs(p-b), pc=Math.abs(p-c);
    return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
  };
  for (let y = 0; y < height; y++) {
    const filter = raw[y*(stride+1)];
    for (let x = 0; x < stride; x++) {
      const i = y*stride+x;
      const a = x<components ? 0 : decoded[i-components];
      const b = y===0 ? 0 : decoded[i-stride];
      const c = y===0 || x<components ? 0 : decoded[i-stride-components];
      const predicted = [0,a,b,(a+b)>>1,paeth(a,b,c)][filter];
      decoded[i] = (raw[y*(stride+1)+1+x]+predicted)&255;
    }
  }
  const pixel = (x,y) => {
    const i = (y*width+x)*components;
    return decoded.subarray(i,i+3);
  };
  const alpha = (x,y) => components===4 ? decoded[(y*width+x)*components+3] : 255;
  return {width,height,pixel,alpha};
}

function longestRun(length, accepts) {
  let start = 0, end = 0, best = 0;
  for (let i = 0; i < length; i++) {
    if (!accepts(i)) { start = i+1; continue; }
    if (i+1-start > best) { best = i+1-start; end = i+1; }
  }
  return [best,end];
}

// The known white 640×420 artwork can start underneath a rail. Recover
// its origin from its unobscured right and bottom edges, not a hardcoded
// host panning offset or an inspector region rectangle.
export function firstBoardOrigin(base64, dpr) {
  const {width,height,pixel} = screenPng(base64);
  const white = (x,y) => pixel(x,y).every(channel => channel >= 247);
  let best = [0,0];
  for (let y = 110*dpr; y < 410*dpr; y+=6*dpr) {
    const run = longestRun(width, x => white(x,y));
    if (run[0]>best[0]) best=run;
  }
  if (best[0]<150*dpr || best[0]>642*dpr) return null;
  const x = best[1]-36*dpr;
  const [h,bottom] = longestRun(height, y => white(x,y));
  return h >= 240*dpr && h <= 422*dpr ? [best[1]/dpr-640,bottom/dpr-420] : null;
}

export function screensContain(base64, color, minimum = 30) {
  const {width,height,pixel} = screenPng(base64);
  let samples=0;
  for (let y=0;y<height;y+=24) {
    for (let x=0;x<width;x+=24) {
      if (pixel(x,y).every((c,i) => Math.abs(c-color[i])<=1)) samples++;
    }
  }
  return samples >= minimum;
}
