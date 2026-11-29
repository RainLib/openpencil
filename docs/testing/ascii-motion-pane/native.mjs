// Verify real Skia export of the exact files written through the Web pane.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {homedir,tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {hashFile,sha} from '../r137-linear-box/model.mjs';
import {dpr,frame,node,paintDiff,verifyPaint} from '../r144-goodies-effect/model.mjs';

const [output,binary,...inputs]=process.argv.slice(2);
assert(output&&binary&&inputs.length,'Usage: node native.mjs NEW_OUT DESKTOP WEB_OUT [...]');
const out=resolve(output),desktop=await realpath(binary);
await mkdir(out,{recursive:true});
const scratch=await mkdtemp(join(tmpdir(),'op-ascii-motion-native-'));
const profile=join(scratch,'profile');
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')
  ?'/usr/bin/sandbox-exec':null;
const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const report={desktop:await hashFile(desktop),nativeOsInput:false,staticExportClock:true,lanes:{}};

async function render(source,result) {
  await mkdir(result);
  const args=['--render-shots',source,result,String(dpr)];
  const run=spawnSync(sandbox??desktop,sandbox?['-p',policy,desktop,...args]:args,{
    cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'64',
      OPENPENCIL_RENDER_NO_FETCH:'1'},
    stdio:['ignore','ignore','pipe'],encoding:'utf8',timeout:45000,
  });
  assert(!run.error&&!run.signal&&run.status===0,run.stderr);
  const bytes=await readFile(join(result,frame+'.png'));
  return {image:screenPng(bytes.toString('base64')),sha256:sha(bytes)};
}

try {
  await mkdir(profile);
  for(const input of inputs)for(const lane of ['wide','narrow']) {
    const data=join(resolve(input),lane), receipt=join(data,'receipt.json');
    if(!existsSync(receipt))continue;
    assert(!report.lanes[lane],'one actual saved document per lane');
    const web=JSON.parse(await readFile(receipt));
    assert(web.phase==='complete'&&web.saved.status===200);
    const saved=join(data,'saved.op'), digest=await hashFile(saved);
    assert.equal(digest,web.saved.sha256);
    assert.equal(digest,web.coldSaved.sha256);
    const doc=JSON.parse(await readFile(saved)),selected=node(doc,frame);
    const [shadow,effect]=selected.effects;
    assert.deepEqual(effect,{type:'shader',preset:'ascii_motion',uniforms:{rows:42.75}});
    assert.equal(shadow.type,'shadow');
    const dest=join(out,lane);
    await mkdir(dest);
    const baseline=join(dest,'baseline.op');
    selected.effects.pop();
    await writeFile(baseline,JSON.stringify(doc,null,2)+'\n');
    const a=await render(baseline,join(dest,'baseline'));
    const b=await render(saved,join(dest,'effect'));
    const c=await render(saved,join(dest,'repeated'));
    assert.equal(b.sha256,c.sha256,'static export is byte-identical for the same document');
    const margin=64*dpr;
    assert.deepEqual([a.image.width,a.image.height],
      [selected.width*dpr+2*margin,selected.height*dpr+2*margin]);
    const pad=1.5*shadow.blur;
    const lower=[shadow.offsetX,shadow.offsetY].map(n=>Math.max(0,pad-n)*dpr);
    const upper=[shadow.offsetX,shadow.offsetY].map(n=>Math.max(0,pad+n)*dpr);
    assert.deepEqual([b.image.width-a.image.width,b.image.height-a.image.height],
      lower.map((n,i)=>n+upper[i]));
    const pixels=paintDiff(a.image,b.image,[margin,margin],lower.map(n=>n+margin));
    verifyPaint(pixels,'effect');
    report.lanes[lane]={saved:digest,effect,pixels,baselinePng:a.sha256,effectPng:b.sha256,
      repeatedExact:true};
    console.log('PASS',lane,'native Skia ASCII Motion effect and deterministic static export');
  }
  assert(Object.keys(report.lanes).length,'native verification needs an actual saved Web document');
  await writeFile(join(out,'native.json'),JSON.stringify(report,null,2)+'\n');
} finally {await rm(scratch,{recursive:true,force:true});}
