// Render the exact Web-saved picker files using desktop Skia and the same Pen oracle.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {homedir,tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {digest,sha} from '../r124-gradient-inspector/browser.mjs';
import {reference,checkImport} from '../r140-affine-svg-reference/check-pen-import.mjs';

const [output,binary,...webFolders]=process.argv.slice(2);
assert(output&&binary&&webFolders.length,'Usage: node native.mjs NEW_OUT DESKTOP WEB_OUT [...]');
const out=resolve(output), desktop=await realpath(binary);
await mkdir(out);
const scratch=await mkdtemp(join(tmpdir(),'op-r143-skia-'));
const sandbox=process.platform==='darwin'&&existsSync('/usr/bin/sandbox-exec')?'/usr/bin/sandbox-exec':null;
const policy=`(version 1)(allow default)(deny network*)(deny file-read* file-write* (subpath ${JSON.stringify(join(homedir(),'.openpencil'))}))`;
const result={desktop:await digest(desktop),nativeOsInput:false,widths:{}};
try {
  const profile=join(scratch,'profile');
  await mkdir(profile);
  for(const from of webFolders) {
    const web=JSON.parse(await readFile(join(from,'receipt.json')));
    assert(!web.failure);
    const folder=join(out,String(web.view[0]));
    await mkdir(folder);
    const record=result.widths[web.view[0]]={webArtifacts:web.artifacts,lanes:{}};
    for(const [lane,item] of Object.entries(web.lanes)) {
      assert.equal(item.save.status,200);
      assert(item.mounted&&item.cold&&item.undo);
      const file=resolve(from,lane,'saved.op'), dst=join(folder,lane);
      assert.equal(await digest(file),item.save.sha256);
      await mkdir(dst);
      const args=['--render-shots',file,dst,'2'];
      const run=spawnSync(sandbox??desktop,sandbox?['-p',policy,desktop,...args]:args,{
        cwd:scratch,env:{...process.env,OPENPENCIL_DEV_PROFILE_DIR:profile,OPENPENCIL_RENDER_MARGIN:'0'},
        stdio:['ignore','ignore','pipe'],encoding:'utf8',timeout:45000,
      });
      assert(!run.error&&!run.signal);
      if(run.status!==0) {
        assert.equal(run.status,1);
        assert.match(run.stderr,/render-shots: node r143-starter skipped: node r143-starter paints nothing/);
        assert.match(run.stderr,/render-shots: 1\/2 node\(s\)/);
      }
      const png=await readFile(join(dst,item.save.frameId+'.png'));
      const pixels=checkImport(await reference(lane),JSON.parse(await readFile(file)),png);
      record.lanes[lane]={saved:item.save.sha256,sha256:sha(png),paths:pixels};
      console.log(`PASS Skia ${web.view[0]} ${lane}: exact saved bytes and unchanged Pen oracle`);
    }
  }
  await writeFile(join(out,'native.json'),JSON.stringify(result,null,2)+'\n');
} finally {await rm(scratch,{recursive:true,force:true});}
