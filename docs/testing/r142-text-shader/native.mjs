import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {homedir,tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {artwork,crop,extent} from './model.mjs';

const [binary,wide,narrow,dir]=process.argv.slice(2);
assert(binary&&wide&&narrow&&dir,'Usage: native.mjs DESKTOP WIDE_LANE NARROW_LANE NEW_OUT');
const desktop=await realpath(binary), out=resolve(dir);
await mkdir(out);
const scratch=await mkdtemp(join(tmpdir(),'op-r142-skia-'));
const witness=fileURLToPath(new URL('./witness.op',import.meta.url));
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const record={desktop:await hashFile(desktop),nativeOsInput:false,lanes:{}};
try {
  const profile=join(scratch,'profile');
  await mkdir(profile);
  const dpr=2;
  async function render(file,tag) {
    const dst=join(out,tag);
    await mkdir(dst);
    const options=['--render-shots',file,dst,String(dpr)];
    execFileSync(sandbox??desktop,sandbox?['-p',policy,desktop,...options]:options,{
      cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'0'},
      stdio:['ignore','ignore','inherit'],timeout:45000,
    });
    const bytes=await readFile(join(dst,artwork+'.png'));
    const image=screenPng(bytes.toString('base64'));
    assert.deepEqual([image.width,image.height],extent.map(v=>v*dpr));
    assert.deepEqual([...image.pixel(4,4)],[29,207,141]);
    return {image,sha256:sha(bytes)};
  }
  const baseline=await render(witness,'before');
  for(const [lane,input] of [['wide',wide],['narrow',narrow]]) {
    const from=resolve(input), saved=join(from,'saved.op');
    const receipt=JSON.parse(await readFile(join(from,'receipt.json'),'utf8'));
    assert.equal(receipt.save.status,200);
    assert.equal(await hashFile(saved),receipt.save.sha256);
    const rendered=await render(saved,lane);
    record.lanes[lane]={file:receipt.save.sha256,png:rendered.sha256,
      pixels:crop(baseline.image,rendered.image,[0,0],[0,0],dpr)};
  }
  await writeFile(join(out,'native.json'),JSON.stringify(record,null,2)+'\n');
} finally {await rm(scratch,{recursive:true,force:true});}
