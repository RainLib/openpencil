// Real native --render-shots entry. The input is the browser's bound Save.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { canonical, frame, frozenR134, hashFile, here, json, markers, raster, sampledRgb, sha } from './model.mjs';

const [desktopArg,receiptArg,outArg]=process.argv.slice(2);
assert(desktopArg&&receiptArg&&outArg,'Usage: node native.mjs DESKTOP BROWSER_JSON OUT');
const desktop=await realpath(desktopArg), out=resolve(outArg), input=await json(resolve(receiptArg));
assert(['candidate','frozen-r134'].includes(input.mode));
const frozen=input.mode==='frozen-r134';
assert.equal(input.artifacts.wasm===frozenR134,frozen);
const previous=frozen?null:await json(here('control.json'));
const receipts={mode:input.mode,desktopSha256:await hashFile(desktop),
  browserReceiptSha256:await hashFile(resolve(receiptArg)),seam:'openpencil-desktop --render-shots, Skia off-screen',
  liveNativeInput:false,lanes:{}};
await mkdir(out,{recursive:true});
const scratch=await mkdtemp(join(tmpdir(),'op-r137-native-'));
try {
  const profile=join(scratch,'profile');
  await mkdir(profile);
  const env={...process.env,OPENPENCIL_RENDER_MARGIN:'0',OPENPENCIL_DEV_PROFILE_DIR:profile};
  delete env.OPENPENCIL_DUMP_LAYOUT;
  // The release headless CLI may rescan per-user fonts at startup, so keep
  // its private fixture run away from the real OpenPencil config tree.
  const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
  const config=JSON.stringify(join(homedir(),'.openpencil'));
  const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${config}))`;
  for(const [lane,evidence] of Object.entries(input.lanes)) {
    const dpr=evidence.view[2], results={};
    assert.equal(dpr,2);
    for(const [label,projection] of frozen?[['legacy','legacy']]:[['legacy','legacy'],['normalized','box']]) {
      const saved=evidence.cases[label].bound.saved;
      assert.equal(saved.status,200);
      const sameFile=await realpath(saved.path);
      assert.equal(await hashFile(sameFile),saved.sha256,'use the exact on-disk Save, not a rebuilt fixture');
      const authored=canonical(await json(sameFile),projection);
      const dir=join(out,lane,label);
      await mkdir(dir,{recursive:true});
      const flags=['--render-shots',sameFile,dir,String(dpr)];
      execFileSync(sandbox??desktop,sandbox?['-p',policy,desktop,...flags]:flags,{
        cwd:scratch,env,stdio:['ignore','ignore','inherit'],timeout:45000,
      });
      const png=await readFile(join(dir,frame.id+'.png'));
      const image=screenPng(png.toString('base64'));
      assert.deepEqual([image.width,image.height],[frame.width*dpr,frame.height*dpr]);
      for(const {at,rgb} of markers)
        assert.deepEqual([...image.pixel(...at.map(v=>(v+3)*dpr))],rgb,'true local crop and scale');
      const measured=raster(image,[0,0],dpr,projection), pixels=sampledRgb(measured);
      if(previous && projection==='legacy')
        assert.deepEqual(pixels,previous.native[lane].legacyRgb,'exact unchanged native legacy samples vs the frozen control');
      assert.equal(await hashFile(sameFile),saved.sha256,'native render does not modify its input');
      results[label]={sameFile,savedSha256:saved.sha256,pngSha256:sha(png),size:[image.width,image.height],
        authored,measured,pixels};
      console.log(`PASS ${lane} ${label}: the browser Save rasterized by native Skia at DPR ${dpr}`);
    }
    receipts.lanes[lane]=results;
  }
} finally {
  await rm(scratch,{recursive:true,force:true});
}
await writeFile(join(out,'native.json'),JSON.stringify(receipts,null,2)+'\n');
