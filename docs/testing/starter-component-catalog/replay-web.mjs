// Open the actual catalog asset and insert a linked component with trusted input.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {setTimeout as delay} from 'node:timers/promises';
import {once} from 'node:events';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [outArg, pkgArg, serverArg] = process.argv.slice(2);
assert.ok(outArg && pkgArg && serverArg, 'Usage: node replay-web.mjs OUTPUT BUNDLE WEB_SERVER');
const out = resolve(outArg), pkg = resolve(pkgArg), server = resolve(serverArg);
const asset = resolve('crates/op-host-desktop/assets/starter-library.op');
const editorHash = await hashFile(join(pkg, 'op_host_web_bg.wasm'));
const sourceHash = await hashFile(asset);
const rootCopies = doc => doc.pages[0].children.filter(n => n.type === 'ref');
const target = 'cat-table';
const rowLabel = 'Insert instance: Tables / Records table';
await mkdir(out, {recursive: true});
const copy = join(out, 'editable-starter.op');
await copyFile(asset, copy);

async function withFileDaemon(use) {
  const profile = await mkdtemp(join(tmpdir(), 'openpencil-catalog-web-'));
  const child = spawn(server, [
    '--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0',
    '--file', copy, '--config-root', profile,
  ], {env: {
    ...process.env,
    OPENPENCIL_WEB_BUNDLE_DIR: pkg,
    OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER: '0',
    OPENPENCIL_CANVASKIT_DIR: resolve('crates/op-host-web/assets/canvaskit'),
  }, stdio: ['pipe', 'pipe', 'ignore']});
  const closed = once(child, 'exit').catch(() => null);
  try {
    const lines = createInterface({input: child.stdout});
    const {port} = await Promise.race([
      once(lines, 'line').then(([line]) => JSON.parse(line)),
      closed.then(() => { throw new Error('Catalog daemon exited before reporting its port'); }),
    ]);
    return await use('http://127.0.0.1:' + port);
  } finally {
    if (child.exitCode === null && !child.signalCode) {
      child.kill();
      await Promise.race([closed, delay(1_500)]);
    }
    await rm(profile, {recursive: true, force: true});
  }
}

async function runCase(base, use) {
  let result;
  await withChrome(async browser => {
    const {cdp, js, click, size, events} = browser;
    const local = localBoot(base);
    const guard = await guardNetwork(browser, (url, verb) => local(url, verb)
      || (url.origin === base && verb === 'POST'
        && ['/api/mcp/document', '/api/file/save'].includes(url.pathname)));
    const doc = async () => {
      const response = await fetch(base + '/api/mcp/document', {cache: 'no-store'});
      assert.equal(response.status, 200);
      return (await response.json()).document;
    };
    const nodes = () => js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'), n=>({
      id:n.dataset.opA11yId, name:n.getAttribute('aria-label'), role:n.getAttribute('role'),
      box:n.dataset.opBounds?.split(',').map(Number)
    }))`);
    const by = (f, message) => until(async () => (await nodes()).find(f), message, 12_000);
    const id = id => by(n => n.id === id, 'control ' + id);
    const named = (name, role) => by(n => n.name === name && n.role === role, name);
    const point = ({box: [l, t, r, b]}) => [(l + r) / 2, (t + b) / 2];
    await size(1280, 1130, 2);
    await cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
    await cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
    await until(() => js("document.documentElement.dataset.opSmoke === 'ok'"), 'actual app mount', 20_000);
    await until(() => events.some(e => e.method === 'Network.responseReceived'
      && e.params.response.url === base + '/api/mcp/document' && e.params.response.status === 200),
    'real document pull', 16_000);
    const wasmResponse = await fetch(base + '/pkg/op_host_web_bg.wasm');
    assert.equal(sha(Buffer.from(await wasmResponse.arrayBuffer())), editorHash);
    const input = async () => {
      await click(point(await id('1013')));
      await click(point(await named('Search components', 'textbox')));
      await until(() => js("document.activeElement.id === 'op-ime-input'"), 'component search IME');
      await cdp('Input.insertText', {text: 'Records table'});
      await until(async () => {
        const origins = (await nodes()).filter(n => n.role === 'button' && n.name?.startsWith('Insert instance: '));
        return origins.length === 1 && origins[0].name === rowLabel;
      }, 'search repaint replaced the unfiltered rows');
      await browser.stable();
      return point(await named(rowLabel, 'button'));
    };
    result = await use({browser, doc, input, id, named, point});
    guard.result();
  });
  return result;
}

const placed = await withFileDaemon(base => runCase(base, async ({browser, doc, input, id, named, point}) => {
  const before = await doc();
  assert.deepEqual(rootCopies(before), []);
  const row = await input();
  const drop = [835, 574];
  const hit = async () => rootCopies(await doc())[0];
  let tapOrigin;
  try {
    await browser.click(row);
    const tapped = await until(hit, 'linked component tap', 12_000);
    assert.equal(tapped.ref, target);
    tapOrigin = [tapped.x, tapped.y];
    await browser.key('z', 'KeyZ', process.platform === 'darwin' ? 4 : 2);
    await until(async () => !await hit(), 'one Undo removes the tap');
    await browser.move(row);
    await browser.down(row);
    await browser.move(drop, {buttons: 1});
    await browser.stable();
    await browser.up(drop);
    await until(hit, 'linked component drop', 12_000);
  } catch (error) {
    await writeFile(join(out, 'failed-view.png'), Buffer.from(await browser.shot(), 'base64'));
    throw error;
  }
  const instance = await hit();
  assert.equal(instance.ref, target);
  assert.equal(instance.children, undefined);
  assert.notDeepEqual([instance.x, instance.y], tapOrigin);
  assert.equal(rootCopies(await doc()).length, 1);
  await browser.stable();
  await writeFile(join(out, 'linked-drag.png'), Buffer.from(await browser.shot(), 'base64'));
  const since = browser.events.length;
  await browser.click(point(await id('43540')));
  await browser.click(point(await named('Save', 'menuitem')));
  const event = await until(() => browser.events.slice(since).find(e =>
    e.method === 'Network.responseReceived' && e.params.response.url === base + '/api/file/save'), 'real Save');
  assert.equal(event.params.response.status, 200);
  assert.deepEqual(rootCopies(JSON.parse(await readFile(copy, 'utf8'))), [instance]);
  return instance;
}));

await withFileDaemon(base => runCase(base, async ({doc, input}) => {
  await input();
  assert.deepEqual(rootCopies(await doc()), [placed]);
}));
assert.equal(await hashFile(asset), sourceHash);
const receipt = {size: [1280, 1130, 2], editorHash, sourceHash, placed, save: 200,
  savedHash: await hashFile(copy), coldOpen: true, authoring: 'ordinary editable copy'};
await writeFile(join(out, 'web-receipt.json'), JSON.stringify(receipt, null, 2) + '\n');
console.log('Catalog component search, drag, Save 200 and cold reopen passed.');
