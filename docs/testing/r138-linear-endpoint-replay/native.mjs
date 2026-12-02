// Render the exact saved web artifacts with the desktop Skia painter.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { delta, hashFile, sha } from '../r137-linear-box/model.mjs';
import { board, cases, paint, witness } from './model.mjs';

const [bin,wide,narrow,target]=process.argv.slice(2);
assert(bin&&wide&&narrow&&target,'Usage: node native.mjs DESKTOP WIDE_LANE NARROW_LANE NEW_OUT');
const desktop=await realpath(bin), out=resolve(target);
await mkdir(out);
const scratch=await mkdtemp(join(tmpdir(),'op-r138-skia-'));
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const result={desktop:await hashFile(desktop),liveNativeInput:false,lanes:{}};
try {
  const profile=join(scratch,'profile');
  await mkdir(profile);
  for(const [lane,input] of [['wide',wide],['narrow',narrow]]) {
    const source=resolve(input), dst=join(out,lane);
    const read=async name=>JSON.parse(await readFile(join(source,name),'utf8'));
    const bound=await read('receipt.json'), cold=await read('cold/receipt.json');
    const saved=join(source,'saved.op'), dpr=bound.view[2];
    assert.equal(bound.phase,'bound complete');
    assert.equal(cold.phase,'cold complete');
    assert.equal(bound.save.status,200);
    assert.equal(await hashFile(saved),bound.save.sha256);
    assert.equal(cold.sourceSha256,bound.save.sha256);
    await mkdir(dst);
    const args=['--render-shots',saved,dst,String(dpr)];
    execFileSync(sandbox??desktop,sandbox?['-p',policy,desktop,...args]:args,{
      cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'0'},
      stdio:['ignore','ignore','inherit'],timeout:45000,
    });
    const bytes=await readFile(join(dst,board.id+'.png'));
    const img=screenPng(bytes.toString('base64'));
    assert.deepEqual([img.width,img.height],[board.width*dpr,board.height*dpr]);
    assert.deepEqual([...img.pixel(3,3)],[21,159,136],'the Skia frame has the expected origin and scale');
    const raster=paint(img,[witness.x*dpr,witness.y*dpr],dpr,cases(lane).escape.landed,false);
    const web=cold.frames['03-picked-cold-paint'].paint.samples;
    assert.deepEqual(raster.samples.map(s=>s.centerLocal),web.map(s=>s.centerLocal));
    const maxAgainstWeb=Math.max(...raster.samples.map((p,i)=>delta(p.actual,web[i].actual)));
    assert(raster.maxError<=2&&maxAgainstWeb<=2,`${lane}: exact saved layout and close Skia paint`);
    result.lanes[lane]={savedSha256:bound.save.sha256,pngSha256:sha(bytes),samples:raster.samples.length,
      maxAgainstOracle:raster.maxError,maxAgainstWeb};
  }
  await writeFile(join(out,'native.json'),JSON.stringify(result,null,2)+'\n');
} finally {
  await rm(scratch,{recursive:true,force:true});
}
