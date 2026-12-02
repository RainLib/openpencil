// Real built Web Wasm and a disposable managed daemon. No user files are opened.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtemp, readFile, realpath, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const repo = fileURLToPath(new URL('../../../', import.meta.url));
const [,, bundleArg] = process.argv;
assert.ok(bundleArg, 'Usage: OPENPENCIL_REPLAY_DAEMON=/path/to/op-host-web-server node replay.mjs BUNDLE');
const bundle = await realpath(bundleArg);
const daemon = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/debug/op-host-web-server');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const wasm = join(bundle, 'op_host_web_bg.wasm');
const sha = hash(await readFile(wasm));
const config = await mkdtemp(join(tmpdir(), 'op-r209-config-'));
const processHandle = spawn(daemon, ['--serve-web', '--managed', '--host', '127.0.0.1',
  '--port', '0', '--config-root', config], {cwd:repo, env:{...process.env,
  OPENPENCIL_WEB_BUNDLE_DIR:bundle, OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER:'0',
  OPENPENCIL_CANVASKIT_DIR:join(repo, 'crates/op-host-web/assets/canvaskit')},
  stdio:['pipe', 'pipe', 'inherit']});

try {
  let settled, failed;
  const lines = createInterface({input:processHandle.stdout});
  processHandle.once('error', error => { failed = error; });
  processHandle.once('exit', code => { failed ??= Error(`Managed daemon exited (${code})`); });
  lines.once('line', line => {
    try { settled = JSON.parse(line); } catch (error) { failed = error; }
  });
  const {port, token} = await until(() => {
    if (failed) throw failed;
    return settled;
  }, 'managed daemon handshake', 8_000);
  assert.ok(port && token);
  const base = `http://127.0.0.1:${port}`;
  const response = await fetch(`${base}/pkg/op_host_web_bg.wasm`);
  assert.equal(response.status, 200);
  assert.equal(hash(Buffer.from(await response.arrayBuffer())), sha);

  await withChrome(async b => {
    const html = `<!doctype html><meta charset="utf-8"><style>
      body {margin:0} iframe {display:block; border:0; width:100vw; height:100vh}
      </style><iframe id="editor"></iframe><script>
      window.inbox = [];
      const frame = document.getElementById('editor');
      window.send = message => frame.contentWindow.postMessage(JSON.stringify(message), location.origin);
      addEventListener('message', event => {
        if (event.origin !== location.origin || event.source !== frame.contentWindow || typeof event.data !== 'string') return;
        const message = JSON.parse(event.data);
        window.inbox.push(message);
        if (message.type === 'op-bridge/listening') send({type:'op-bridge/init', token:${JSON.stringify(token)}});
      });
      frame.src = '/?embed=vscode&locale=en-US&theme=dark';
      </script>`;
    const fetchErrors = [];
    const blocked = [];
    let offline = false;
    b.listen('Fetch.requestPaused', ({requestId, request}) => {
      const url = new URL(request.url);
      const answer = (method, args = {}) => void b.cdp(`Fetch.${method}`, {requestId,...args})
        .catch(error => fetchErrors.push(error.message));
      if (offline || url.origin !== base) {
        blocked.push([request.method, url.pathname]);
        return answer('failRequest', {errorReason:'BlockedByClient'});
      }
      if (url.pathname === '/r209-parent') return answer('fulfillRequest', {responseCode:200,
        responseHeaders:[{name:'content-type', value:'text/html; charset=utf-8'}],
        body:Buffer.from(html).toString('base64')});
      answer('continueRequest');
    });
    await b.cdp('Network.setBypassServiceWorker', {bypass:true});
    await b.cdp('Fetch.enable', {patterns:[{urlPattern:'*',requestStage:'Request'}]});
    await b.size(1298, 920, 1);
    await b.cdp('Page.navigate', {url:`${base}/r209-parent`});
    const send = message => b.js(`send(${JSON.stringify(message)})`);
    const message = (type, count = 1) => until(() => b.js(
      `window.inbox?.filter(message => message.type === ${JSON.stringify(type)})[${count - 1}]?.generation ?? null`
    ).then(generation => generation == null ? false : {generation}), type, 16_000);
    await message('op-bridge/ready');

    const title = 'R209 café "画板"';
    const brief = '🎨'.repeat(530_000);
    const doc = {version:'1.0.0', name:title, designMd:{raw:brief}, children:[],
      pages:[{id:'p', name:'Page', children:[{id:'box', type:'rectangle', name:'Blue box',
        x:0, y:0, width:140, height:100, fill:[{type:'solid', color:'#3366FF'}]}]}],
      editorMeta:{activePageIndex:0, preserveAuthoredGeometry:true}};
    const docJson = JSON.stringify(doc);
    assert.ok(Buffer.byteLength(docJson) > 2 * 1024 * 1024);
    await send({type:'op-bridge/open-document', json:docJson});
    const {generation} = await message('op-bridge/opened', 1);
    const remote = await fetch(`${base}/api/mcp/document`, {headers:{'X-OpenPencil-Token':token}});
    assert.equal(remote.status, 200);
    const installed = await remote.json();
    assert.equal(installed.document.name, title);
    assert.equal(hash(installed.document.designMd.raw), hash(brief));

    // No local edit between open and backup. The live host may take this
    // already-open snapshot with the entire network unavailable.
    offline = true;
    await b.cdp('Network.emulateNetworkConditions', {offline:true,latency:0,
      downloadThroughput:0,uploadThroughput:0});
    assert.equal(await b.js('navigator.onLine'), false);
    const requestId = 'r209-offline-backup';
    await send({type:'op-bridge/snapshot', purpose:'backup', requestId});
    const snapshot = await until(() => b.js(`window.inbox.find(event =>
      event.type === 'op-bridge/snapshot-result' && event.requestId === ${JSON.stringify(requestId)})`),
    'uncapped offline snapshot of the already-open document', 12_000);
    const saved = JSON.parse(snapshot.docJson);
    assert.equal(snapshot.generation, generation);
    assert.equal(saved.name, title);
    assert.equal(hash(saved.designMd.raw), hash(brief));
    assert.equal(saved.editorMeta.activePageIndex, 0);
    assert.equal(saved.editorMeta.preserveAuthoredGeometry, true);
    assert.equal(saved.pages[0].children[0].id, 'box');
    assert.deepEqual(fetchErrors, []);
    assert.equal(hash(await readFile(wasm)), sha, 'staged package did not change during replay');
    console.log(JSON.stringify({packageSha256:sha, offlineSnapshotBytes:Buffer.byteLength(snapshot.docJson),
      verified:['managed open', 'uncapped push', 'offline VS Code backup', 'editorMeta round-trip'], blocked}));
  });
} finally {
  if (processHandle.exitCode === null && !processHandle.signalCode) {
    processHandle.kill();
    await Promise.race([new Promise(done => processHandle.once('exit', done)), delay(1200)]);
  }
  await rm(config,{recursive:true,force:true});
}
