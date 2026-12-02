// Render the unchanged fixture and the exact Web-saved .op in native Skia.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,readFile,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {sha} from '../r137-linear-box/model.mjs';

const [arg,desktop,base,saved]=process.argv.slice(2);
assert(arg&&desktop&&base&&saved,'OUTPUT DESKTOP BEFORE_OP SAVED_OP');
const out=resolve(arg),binary=resolve(desktop),margin=32,dpr=2;
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
await mkdir(out,{recursive:true});
async function render(lane,doc){
  const dir=join(out,lane);
  await mkdir(dir,{recursive:true});
  const args=['--render-shots',resolve(doc),dir,String(dpr)];
  const run=spawnSync(sandbox??binary,sandbox?['-p','(version 1)(allow default)(deny network*)',binary,...args]:args,{
    timeout:60000,encoding:'utf8',stdio:['ignore','ignore','pipe'],env:{...process.env,
      OPENPENCIL_RENDER_MARGIN:String(margin),OPENPENCIL_RENDER_NO_FETCH:'1',
      OPENPENCIL_DEV_PROFILE_DIR:join(out,'profile'),},
  });
  assert(!run.error&&!run.signal&&run.status===0,run.stderr);
  const bytes=await readFile(join(dir,'witness.png'));
  return {png:screenPng(bytes.toString('base64')),sha256:sha(bytes)};
}
const before=await render('before',base),after=await render('saved',saved);
assert.equal(before.png.width,(220+2*margin)*dpr);
assert.equal(before.png.height,(142+2*margin)*dpr);
assert.equal(before.png.width,after.png.width);
const compare=(x1,x2,color)=>{
  let n=0;
  for(const y of [19,35,61,89,118,129])for(let i=0;i<5;i++){
    const x=x1+Math.round((x2-x1)*i/4);
    const [px,py]=[(x+margin)*dpr,(y+margin)*dpr];
    const first=[...before.png.pixel(px,py)],last=[...after.png.pixel(px,py)];
    assert.deepEqual(first,color);
    if(first.some((v,c)=>Math.abs(v-last[c])>6))n++;
  }
  return n;
};
const changed=[compare(16,99,[237,138,34]),compare(124,202,[26,149,240])];
assert(changed.every(n=>n>8),'native rendered actual changes on the frame and child');
const record={desktop:sha(await readFile(binary)),document:sha(await readFile(saved)),networkDenied:!!sandbox,
  before:before.sha256,after:after.sha256,dpr,changed,samplesPerRegion:30};
await writeFile(join(out,'receipt.json'),JSON.stringify(record,null,2)+'\n');
console.log(JSON.stringify(record));
