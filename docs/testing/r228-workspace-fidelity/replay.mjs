#!/usr/bin/env node
// No build, package generation, existing profile or preview participation.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {createReadStream} from 'node:fs';
import {mkdir,mkdtemp,readFile,realpath,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {exerciseEditor} from './editor.mjs';
import {encode,makeFixture} from './fixture.mjs';
import {measureReference,originalReference,view} from './raster.mjs';
import {exerciseReviewer} from './reviewer.mjs';

const parent='/Users/will/orca/workspaces/openpencil/feat-对齐pen.dev';
const [pkg=join(parent,'target/pen-alignment-workspace/r205-preview/pkg'),
  binary=join(parent,'target/debug/op-host-web-server'),reference=originalReference]=process.argv.slice(2);
const repo=fileURLToPath(new URL('../../../',import.meta.url));
const out=join(repo,'target/r228-workspace-fidelity');
const kit=join(repo,'crates/op-host-web/assets/canvaskit');
const bundle=await realpath(pkg),server=await realpath(binary);

const artifactFiles={
  wasm:join(bundle,'op_host_web_bg.wasm'),js:join(bundle,'op_host_web.js'),server,
  skiaWasm:join(kit,'canvaskit.wasm'),
};
async function hashFile(path) {
  const hash=createHash('sha256');
  for await(const part of createReadStream(path)) hash.update(part);
  return hash.digest('hex');
}
async function artifactHashes() {
  return Object.fromEntries(await Promise.all(Object.entries(artifactFiles)
    .map(async([name,path])=>[name,await hashFile(path)])));
}
const hashes=await artifactHashes();
assert.equal(hashes.wasm,'610dfdd6bf58f46892d4c14f295ca433535f92de9326b49789fba7e750246745',
  'the immutable R223 bundle named in the comparison');
const fixture=new URL('release-desk.op',import.meta.url);
const seed=await readFile(fixture);
assert.equal(seed.toString(),encode(makeFixture()),'committed editable fixture matches generator');

await mkdir(out,{recursive:true});
const scratch=await mkdtemp(join(out,'.run-'));
try {
  const file=join(scratch,'release-desk.op');
  await writeFile(file,seed,{flag:'wx'});
  const initialSha256=await hashFile(file);
  const lab={repo,out,scratch,bundle,server,hashes};
  const pen=await measureReference(reference);
  const editor=await exerciseEditor(lab,file,seed);
  console.log('Verified the editable 40% canvas, real ref, override and cold reopen');

  const saved=await readFile(file);
  await writeFile(join(out,'saved-release-desk.op'),saved);
  // The second daemon uses its authenticated HTML review path, not the
  // Web editor. Point it at the same package without changing any bytes.
  process.env.OPENPENCIL_WEB_BUNDLE_DIR=bundle;
  process.env.OPENPENCIL_CANVASKIT_DIR=kit;
  process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER='0';
  const reviewer=await exerciseReviewer(lab,JSON.parse(saved));
  assert.deepEqual(await artifactHashes(),hashes,'parent package and executable are unchanged');
  assert.equal(await hashFile(file),editor.savedSha256);
  assert((await readFile(fixture)).equals(seed),'committed fixture is unchanged');

  const report={
    viewport:view, artifacts:hashes, fixtureSha256:initialSha256, pen, editor, reviewer,
    boundaries:{
      packageAndDaemonUnchanged:true, noExternalBrowserDelivery:true,
      penVerified:['One supplied desktop state with Chat, the short toolbar and Comments at 40%'],
      penNotReplayed:['Editing and save','Read-only permission transition','Publication and reviewer actions'],
      largestVisibleGap:'The sampled Pen state combines Chat and its independent composer with a short read-only rail. The proven OpenPencil editor keeps Chat with the full rail, while the authenticated snapshot has a short rail but a Snapshot sidebar.',
    },
  };
  await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
  console.log('Verified the authenticated read-only 40% snapshot and independent feedback');
} finally {
  await rm(scratch,{recursive:true,force:true});
}
