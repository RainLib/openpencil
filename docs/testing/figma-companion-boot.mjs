// Verify mounting does not wait for the companion in a disposable browser.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../tools/replay-layer-tree-browser.mjs';
import {localBoot} from './r118-model-picker/network.mjs';

const [packageArg, daemonArg, outputArg] = process.argv.slice(2);
assert(packageArg && daemonArg && outputArg, 'Usage: node figma-companion-boot.mjs PACKAGE DAEMON OUTPUT');
const pkg = resolve(packageArg), output = resolve(outputArg);
await mkdir(output, {recursive:true});
const config = await mkdtemp(join(output, 'config-'));
const sha = async name => createHash('sha256').update(await readFile(join(pkg, name))).digest('hex');
const child = spawn(resolve(daemonArg), [
  '--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0', '--config-root', config,
], {env:{
  ...process.env,
  OPENPENCIL_WEB_BUNDLE_DIR:pkg,
  OPENPENCIL_CANVASKIT_DIR:resolve('crates/op-host-web/assets/canvaskit'),
  OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER:'0',
}, stdio:['pipe','pipe','ignore']});
const exit = once(child, 'exit').catch(() => null);
const lines = createInterface({input:child.stdout});
try {
  const {port} = await Promise.race([
    once(lines, 'line').then(([line]) => JSON.parse(line)),
    exit.then(() => { throw new Error('disposable server exited before reporting its port'); }),
  ]);
  assert(port > 0);
  const base = `http://127.0.0.1:${port}`;
  let receipt;
  await withChrome(async browser => {
    const {cdp, listen, js} = browser;
    const allow = localBoot(base);
    const errors = [];
    let held = null;
    listen('Fetch.requestPaused', ({requestId, request, resourceType}) => {
      const url = new URL(request.url);
      if (allow(url, request.method, resourceType) && url.pathname === '/pkg/op_web_figma_codec_bg.wasm') {
        if (held) errors.push('unexpected duplicate companion Wasm request');
        else held = {requestId, version:url.searchParams.get('v')};
        return;
      }
      const admitted = allow(url, request.method, resourceType);
      void cdp(admitted ? 'Fetch.continueRequest' : 'Fetch.failRequest',
        admitted ? {requestId} : {requestId,errorReason:'BlockedByClient'})
        .catch(error => errors.push(error.message));
    });
    await cdp('Fetch.enable', {patterns:[{urlPattern:'*',requestStage:'Request'}]});
    await browser.size(1100, 760, 2);
    await cdp('Page.navigate', {url:base});
    await until(() => held, 'deferred companion request', 20000);
    await until(() => js("document.documentElement.dataset.opSmoke === 'ok'"), 'editor mount while codec is held');
    await browser.stable();
    const status = () => js(`(async()=>{
      const driver=performance.getEntriesByType('resource').find(r=>new URL(r.name).pathname.endsWith('/figma_temp_worker.js')).name;
      return (await import(driver)).opFigmaCodecStatus();
    })()`);
    const before = await status();
    assert.equal(before.state, 'pending');
    assert.equal(before.preparedWasmBytes, 0);
    assert.equal(before.build, held.version);
    assert.match(held.version, /^[a-f0-9]{64}$/);
    const canvas = await js("[document.querySelector('#op').width,document.querySelector('#op').height]");
    assert.ok(canvas[0] > 300 && canvas[1] > 150);
    await cdp('Fetch.continueRequest', {requestId:held.requestId});
    await until(() => js("document.documentElement.dataset.opFigmaCodec === 'ready'"), 'prepared companion');
    const after = await status();
    assert.equal(after.state, 'ready');
    assert.equal(after.build, before.build);
    assert.equal(after.preparedWasmBytes, (await readFile(join(pkg, 'op_web_figma_codec_bg.wasm'))).length);
    assert.equal(after.workerInstances, 0);
    assert.equal(after.mainInstances, 0);
    assert.deepEqual(errors, []);
    receipt = {canvas, mount:'ok while codec deferred', before, after};
  });
  assert(receipt, 'browser boot receipt');
  await writeFile(join(output, 'boot-hold.json'), JSON.stringify({
    editorSha256:await sha('op_host_web_bg.wasm'), companionSha256:await sha('op_web_figma_codec_bg.wasm'), ...receipt,
  }, null, 2)+'\n');
  console.log('Editor mounted before the held companion response, then prepared bytes without instantiating the codec.');
} finally {
  lines.close();
  child.stdin.end();
  await Promise.race([exit, delay(500)]);
  if (child.exitCode === null && child.signalCode === null) {
    child.kill();
    await Promise.race([exit, delay(1500)]);
  }
  await rm(config, {recursive:true,force:true});
}
