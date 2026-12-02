// Render the actual saved browser artifacts with the unchanged Skia paint path.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { digest, sha } from '../r124-gradient-inspector/browser.mjs';

const [source, bin, output] = process.argv.slice(2);
assert(source && bin && output, 'Usage: node native.mjs WEB_OUT DESKTOP NATIVE_OUT');
const desktop = await realpath(bin), out = resolve(output);
const web = JSON.parse(await readFile(join(source,'receipt.json')));
assert.equal(web.mode,'candidate');
await mkdir(out);
const sandbox = process.platform==='darwin' && existsSync('/usr/bin/sandbox-exec') ? '/usr/bin/sandbox-exec' : null;
const policy = `(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const scratch = await mkdtemp(join(tmpdir(),'op-r139-skia-'));
const result = { fixtureSha256: web.fixtureSha256, desktop: await digest(desktop), liveNativeInput: false, lanes: {} };
try {
  const profile = join(scratch,'profile');
  await mkdir(profile);
  for (const [name,lane] of Object.entries(web.lanes)) {
    assert.equal(lane.saved.status,200);
    const file = resolve(source,name,'saved.op'), dst = join(out,name);
    assert.equal(await digest(file),lane.saved.sha256);
    await mkdir(dst);
    const args = ['--render-shots',file,dst,'2'];
    const rendered = spawnSync(sandbox ?? desktop, sandbox ? ['-p',policy,desktop,...args] : args, {
      cwd: scratch, env: {...process.env, OPENPENCIL_DEV_PROFILE_DIR:profile, OPENPENCIL_RENDER_MARGIN:'0'},
      stdio:['ignore','ignore','pipe'], encoding:'utf8', timeout:45000,
    });
    assert(!rendered.error && !rendered.signal);
    // Keep the exact saved bytes. The hidden starter is deliberately the
    // second top-level node and `--render-shots` reports a skipped node.
    if (rendered.status !== 0) {
      assert.equal(rendered.status,1);
      assert.match(rendered.stderr,/render-shots: node r139-starter skipped: node r139-starter paints nothing/);
      assert.match(rendered.stderr,/render-shots: 1\/2 node\(s\)/);
    }
    const bytes = await readFile(join(dst,lane.saved.frameId+'.png'));
    const image = screenPng(bytes.toString('base64'));
    assert.deepEqual([image.width,image.height],[460,276]);
    assert.deepEqual([...image.pixel(6,6)],[21,159,136]);
    const delta = (a,b) => Math.max(...a.flatMap((p,i)=>p.map((v,j)=>Math.abs(v-b[i][j]))));
    const cases = Object.fromEntries(Object.entries(web.samples).map(([key,points])=>{
      const samples = points.map(([x,y])=>[...image.pixel(x*2,y*2)]);
      const maxChannelError=delta(samples,web.oracle[key]);
      assert(maxChannelError<=2, `${key}: ${maxChannelError} RGB levels against Chromium SVG`);
      return [key,{ samples,maxChannelError,maxAgainstWeb:delta(samples,lane.mounted.pixels[key]) }];
    }));
    result.lanes[name] = { cases, pngSha256:sha(bytes), savedSha256:lane.saved.sha256 };
  }
  await writeFile(join(out,'native.json'),JSON.stringify(result,null,2)+'\n');
} finally {
  await rm(scratch,{recursive:true,force:true});
}
