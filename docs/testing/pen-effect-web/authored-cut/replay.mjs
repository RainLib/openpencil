// Replay a supported authored .pen through the real file-bound Web product.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {createInterface} from 'node:readline';
import {createHash} from 'node:crypto';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, localBoot} from '../../r118-model-picker/network.mjs';
import {assertAuthoredCut, measureAuthoredCut} from './measure.mjs';

const [pkgArg, serverArg, outArg] = process.argv.slice(2);
assert.ok(pkgArg && serverArg && outArg, 'Usage: node replay.mjs BUNDLE WEB_SERVER OUTPUT');
const pkg = resolve(pkgArg), server = resolve(serverArg), out = resolve(outArg);
const names = ['reference.pen', 'prepare.glsl', 'read-cut.glsl'];
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
const root = await mkdtemp(join(tmpdir(), 'openpencil-authored-cut-'));
let child, closed;
try {
  const project = join(root, 'project');
  await mkdir(project);
  await mkdir(out, {recursive: true});
  for (const name of names) {
    await copyFile(new URL(name, import.meta.url), join(project, name));
  }
  child = spawn(server, ['--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0',
    '--file', join(project, names[0]), '--config-root', join(root, 'profile')], {
    env: {...process.env, OPENPENCIL_WEB_BUNDLE_DIR: pkg,
      OPENPENCIL_CANVASKIT_DIR: resolve('crates/op-host-web/assets/canvaskit'),
      OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER: '0'},
    stdio: ['pipe', 'pipe', 'ignore'],
  });
  closed = once(child, 'exit').catch(() => null);
  const lines = createInterface({input: child.stdout});
  const {port} = await Promise.race([
    once(lines, 'line').then(([line]) => JSON.parse(line)),
    closed.then(() => { throw new Error('file-bound preview did not start'); }),
  ]);
  assert.ok(port > 0);
  const base = 'http://127.0.0.1:' + port;
  const response = await fetch(base + '/pkg/op_host_web_bg.wasm');
  assert.equal(response.status, 200);
  assert.equal(digest(Buffer.from(await response.arrayBuffer())), editorHash);
  await withChrome(async browser => {
    const guard = await guardNetwork(browser, localBoot(base));
    await browser.size(1280, 1130, 2);
    await browser.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
    await until(() => browser.js("document.documentElement.dataset.opSmoke === 'ok'"), 'the actual editor mounted', 20_000);
    await until(() => browser.events.some(e => e.method === 'Network.responseReceived'
      && e.params.response.url === base + '/api/mcp/document' && e.params.response.status === 200),
    'the real .pen document pull', 16_000);
    const authored = await (await fetch(base + '/api/mcp/document')).json();
    const roots = authored.document.pages?.[0]?.children ?? authored.document.children;
    const receiver = roots.find(n => n.id === 'board')?.children.find(n => n.id === 'cut');
    assert.equal(receiver?.effects?.length, 2);
    for (const [i, name] of names.slice(1).entries()) {
      assert.equal(receiver.effects[i].penShader.glsl, await readFile(join(project, name), 'utf8'));
    }
    let measured, image;
    try {
      await until(async () => {
        await browser.stable();
        image = await browser.shot();
        try { measured = measureAuthoredCut(image); return measured; }
        catch { return false; }
      }, 'both authored landmarks painted', 10_000);
      assertAuthoredCut(measured);
    } finally {
      if (image) await writeFile(join(out, 'web-authored-cut.png'), Buffer.from(image, 'base64'));
      if (measured) await writeFile(join(out, 'web-authored-cut.json'),
        JSON.stringify({editorHash, ...measured}, null, 2) + '\n');
    }
    guard.result();
  });
  console.log('Actual file-bound .pen materialized both shader siblings and displayed the padded earlier cut.');
} finally {
  if (child && child.exitCode === null && !child.signalCode) {
    child.kill();
    await Promise.race([closed, delay(1_500)]);
  }
  await rm(root, {recursive: true, force: true});
}
