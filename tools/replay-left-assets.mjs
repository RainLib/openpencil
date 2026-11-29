#!/usr/bin/env node
// Disposable CanvasKit + Chromium for R155/R159. Real pointer/key events
// and a fresh daemon check the dropped Ref after file save/reopen.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {copyFile, mkdir, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from './replay-layer-tree-browser.mjs';
import {screenPng} from './replay-editor-pixels.mjs';
import {guardNetwork, localBoot} from '../docs/testing/r118-model-picker/network.mjs';
import {hashFile, sha} from '../docs/testing/r137-linear-box/model.mjs';

const [,, outputArg, bundleArg] = process.argv;
assert.ok(outputArg && bundleArg, 'Usage: node tools/replay-left-assets.mjs OUTPUT STAGED_BUNDLE');
const repo = fileURLToPath(new URL('..', import.meta.url));
const daemon = resolve(process.env.OPENPENCIL_REPLAY_DAEMON ?? 'target/debug/op-host-web-server');
const bundle = await realpath(bundleArg);
const output = resolve(outputArg);
const fixture = join(repo, 'docs/testing/fixtures/editor-left-assets.op');
await mkdir(output, {recursive: true});

async function withDaemon(file, use) {
  const config = await mkdtemp(join(tmpdir(), 'op-r155-config-'));
  const child = spawn(daemon, ['--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0', '--file', file,
    '--config-root', config], {cwd: repo, env: {...process.env,
    OPENPENCIL_WEB_BUNDLE_DIR: bundle,
    OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER: '0',
    OPENPENCIL_CANVASKIT_DIR: join(repo, 'crates/op-host-web/assets/canvaskit')},
    stdio: ['pipe', 'pipe', 'inherit']});
  try {
    const {port} = await new Promise((done, reject) => {
      createInterface({input: child.stdout}).once('line', line => {
        try { done(JSON.parse(line)); } catch (error) { reject(error); }
      });
      child.once('error', reject);
      child.once('exit', code => reject(Error('Daemon exited ' + code)));
    });
    assert.ok(port);
    await use('http://127.0.0.1:' + port);
  } finally {
    if (child.exitCode === null && !child.signalCode) {
      child.kill();
      await Promise.race([new Promise(done => child.once('exit', done)), delay(1200)]);
    }
    await rm(config, {recursive: true, force: true});
  }
}

function editor(b, base) {
  const nodes = () => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'), e=>({
    id:e.dataset.opA11yId, name:e.getAttribute('aria-label'), role:e.getAttribute('role'),
    pressed:e.getAttribute('aria-pressed'), box:e.dataset.opBounds?.split(',').map(Number)
  }))`);
  const id = async (value) => (await nodes()).find(item => item.id === String(value));
  const named = async (name, role) => (await nodes()).find(item => item.name === name && item.role === role);
  const byId = value => until(() => id(value), 'accessible control ' + value, 16000);
  const byName = (name, role = 'button') => until(() => named(name, role), 'accessible ' + name);
  const point = ({box: [l, t, r, bot]}) => [(l + r) / 2, (t + bot) / 2];
  const selectTab = async value => {
    await b.click(point(await byId(value)));
    return until(async () => (await id(value))?.pressed === 'true', 'active tab ' + value);
  };
  const document = async () => {
    const result = await fetch(base + '/api/mcp/document', {cache: 'no-store'});
    assert.equal(result.status, 200);
    return (await result.json()).document;
  };
  const active = () => b.js('document.activeElement.dataset.opA11yId ?? document.activeElement.id');
  return {id, named, byId, byName, point, selectTab, document, active};
}

function refs(doc) {
  return doc.pages.find(page => page.id === 'art').children.filter(node => node.type === 'ref');
}

const receipts = [];
const packageHash = await hashFile(join(bundle, 'op_host_web_bg.wasm'));
const daemonHash = await hashFile(daemon);
async function mount(browser, base, view) {
  const local = localBoot(base);
  await guardNetwork(browser, (u, m) => local(u, m)
    || u.origin === base && m === 'POST'
      && ['/api/mcp/document', '/api/file/save'].includes(u.pathname));
  await browser.size(...view, 2);
  await browser.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  await browser.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
  const wasm = base + '/pkg/op_host_web_bg.wasm';
  await until(() => browser.events.some(e => e.method === 'Network.responseReceived'
    && e.params.response.url === wasm && e.params.response.status === 200), 'actual release package', 16000);
  assert.equal(sha(Buffer.from(await (await fetch(wasm)).arrayBuffer())), packageHash);
  await until(() => browser.events.some(e => e.method === 'Network.responseReceived'
    && e.params.response.url === base + '/api/mcp/document' && e.params.response.status === 200),
  'real document pull', 16000);
}
for (const [width, height] of [[1298, 1029], [820, 760]]) {
  const scratch = await mkdtemp(join(tmpdir(), 'op-r155-document-'));
  const file = join(scratch, 'assets.op');
  let savedRef, aimPixels;
  try {
    await copyFile(fixture, file);
    await withDaemon(file, base => withChrome(async browser => {
      const {cdp, click, down, up, move, key, stable, shot, events} = browser;
      const ui = editor(browser, base);
      async function capture(name) {
        await stable();
        await writeFile(join(output, `${width}-${name}.png`), Buffer.from(await shot(), 'base64'));
      }
      await mount(browser, base, [width, height]);
      await ui.byName('Canvas board', 'treeitem');
      await ui.byId(1013);
      const mod = await browser.js('navigator.platform.includes("Mac") ? 4 : 2');
      const before = await ui.document();
      assert.equal(refs(before).length, 0);
      await ui.selectTab(1013);
      assert.equal(await ui.id(1000), undefined, 'Layers body must not be underneath Components');
      await click(ui.point(await ui.byName('Search components', 'textbox')));
      await until(async () => await ui.active() === 'op-ime-input', 'CanvasKit search owns DOM input');
      await cdp('Input.insertText', {text: 'PrImArY'});
      const origin = await ui.byName('Insert instance: Button / Primary');
      await until(async () => !await ui.named('Insert instance: Button / Secondary', 'button'), 'filtered sibling');
      await capture('components');

      await key('ArrowDown');
      await until(async () => await ui.active() === origin.id, 'keyboard focus reaches the filtered row');
      await key('Enter');
      const inserted = await until(async () => refs(await ui.document())[0], 'keyboard-linked instance');
      assert.equal(inserted.ref, 'primary-cta');
      assert.equal(inserted.name, 'Button / Primary');
      assert.equal(inserted.children, undefined);
      await key('z', 'KeyZ', mod);
      await until(async () => refs(await ui.document()).length === 0, 'one Undo removes the instance');
      assert.deepEqual((await ui.document()).pages, before.pages);

      await click(ui.point(await ui.byName('Insert instance: Button / Primary')));
      const tapped = await until(async () => refs(await ui.document())[0], 'pointer-linked instance');
      assert.equal(tapped.ref, 'primary-cta');
      await key('z', 'KeyZ', mod);
      await until(async () => refs(await ui.document()).length === 0, 'undo tap before drag');

      const drop = [Math.round(width * 0.63), Math.round(height * 0.46)];
      async function armDrag() {
        const row = ui.point(await ui.byName('Insert instance: Button / Primary'));
        await move(row);
        await down(row);
        await move(drop, {buttons: 1});
        await stable();
        return row;
      }
      await up(await armDrag()); // Crossing slop then returning to the row is not a tap.
      await armDrag();
      await up([drop[0], 5]); // Final release, with no final cursor-move event.
      await armDrag();
      await key('Escape');
      await up(drop);
      await armDrag();
      await browser.js("window.dispatchEvent(new PointerEvent('pointercancel', {isPrimary: true}))");
      await up(drop);
      // The daemon mirror is asynchronous. Allow its push cadence before asserting nothing changed.
      await delay(2200);
      assert.deepEqual((await ui.document()).pages, before.pages);

      await stable();
      const clean = screenPng(await shot());
      await armDrag();
      await capture('component-drop-target');
      const armed = screenPng(await shot());
      aimPixels = 0;
      for (let y = drop[1] * 2 - 22; y <= drop[1] * 2 + 22; y++) {
        for (let x = drop[0] * 2 - 22; x <= drop[0] * 2 + 22; x++) {
          if (armed.pixel(x, y).some((value, i) => Math.abs(value - clean.pixel(x, y)[i]) > 25)) {
            aimPixels++;
          }
        }
      }
      assert(aimPixels > 70, 'the legal drop has a visible CanvasKit aim marker');
      await up(drop);
      savedRef = await until(async () => refs(await ui.document())[0], 'dropped linked instance');
      assert.equal(savedRef.ref, 'primary-cta');
      assert.equal(savedRef.children, undefined);
      assert.notDeepEqual([savedRef.x, savedRef.y], [tapped.x, tapped.y]);
      assert.deepEqual(refs(await ui.document()), [savedRef]);
      assert.deepEqual((await ui.document()).pages[1], before.pages[1]);

      await ui.selectTab(1014);
      assert.equal(await ui.id(origin.id), undefined, 'Components controls must not live beneath Libraries');
      assert.equal(await ui.named('Add linked Pen library', 'button'), undefined,
        'Web must not advertise the native file-backed library picker');
      const kit = await ui.byName('Browse kit: OpenPencil Starter');
      await capture('libraries');
      await click(ui.point(kit));
      await until(async () => !await ui.named('Browse kit: OpenPencil Starter', 'button'), 'legacy curated kit browser opened');
      await capture('kit-browser');
      await key('Escape');
      await ui.byName('Browse kit: OpenPencil Starter');

      // Exercise the existing local kit chooser via the new destination.
      await cdp('Page.setInterceptFileChooserDialog', {enabled: true});
      const importStart = events.length;
      await click(ui.point(await ui.byName('Import UI kit')));
      const chooser = await until(() => events.slice(importStart).find(e => e.method === 'Page.fileChooserOpened'), 'library import chooser');
      await cdp('DOM.setFileInputFiles', {backendNodeId: chooser.params.backendNodeId, files: [fixture]});
      await ui.byName('Browse kit: Left workspace assets fixture');
      assert.equal(refs(await ui.document()).length, 1, 'importing a UI kit did not insert artwork');

      await key('Enter', 'Enter', mod);
      await until(async () => !await ui.id(1013) && !await ui.id(1014), 'real preview hides both asset tabs');
      await click(ui.point(origin));
      assert.deepEqual(refs(await ui.document()), [savedRef]);
      await key('Escape');
      await ui.byId(1014);

      const saveStart = events.length;
      await click(ui.point(await ui.byId(43540)));
      await click(ui.point(await ui.byName('Save', 'menuitem')));
      const response = await until(() => events.slice(saveStart).find(e => e.method === 'Network.responseReceived'
        && new URL(e.params.response.url).pathname === '/api/file/save'), 'actual Save response');
      assert.equal(response.params.response.status, 200);
      await until(async () => refs(JSON.parse(await readFile(file, 'utf8')))[0]?.id === savedRef.id, 'actual save on disk');
      assert.deepEqual(refs(JSON.parse(await readFile(file, 'utf8'))), [savedRef]);
    }));

    await withDaemon(file, base => withChrome(async browser => {
      const ui = editor(browser, base);
      await mount(browser, base, [width, height]);
      await ui.byName('Canvas board', 'treeitem');
      await ui.byId(1013);
      await ui.selectTab(1013);
      await ui.byName('Insert instance: Button / Primary');
      assert.deepEqual(refs(await ui.document()), [savedRef]);
      receipts.push({width, height, aimPixels, reopened: savedRef, fileSha: await hashFile(file), savedAndReopened: true});
    }));
  } finally {
    await rm(scratch, {recursive: true, force: true});
  }
}
await writeFile(join(output, 'receipts.json'), JSON.stringify({wasm: packageHash, daemon: daemonHash, lanes: receipts}, null, 2));
console.log(`Verified linked ref insertion and kit discovery at ${receipts.length} viewport sizes`);
