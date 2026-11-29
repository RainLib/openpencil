// Product replay against coordinator-built artifacts. Does not build, stage or
// change a preview. Every file, daemon, Chrome profile and port is disposable.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {copyFile, mkdir, mkdtemp, readFile, realpath, readdir, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {setTimeout as delay} from 'node:timers/promises';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {bootStatus, byId, byLabel, nodes, openTab, point} from './browser.mjs';
import {emptyReviewCircle} from './empty-review.mjs';

assert.ok(process.argv.length === 4 || process.argv.length === 5,
  'node replay.mjs /path/to/op-host-web-server /path/to/staged/pkg [OUTPUT]');
const daemon = await realpath(process.argv[2]);
const pkg = await realpath(process.argv[3]);
const repo = fileURLToPath(new URL('../../..', import.meta.url));
const archivePath = '/pkg/assets/starter-library.op';
const archiveSha = bytes => createHash('sha256').update(bytes).digest('hex');
const bytes = await readFile(join(pkg, 'assets/starter-library.op'));
assert.deepEqual(bytes, await readFile(join(repo, 'crates/op-host-desktop/assets/starter-library.op')));
const archive = JSON.parse(bytes);
const scratch = await mkdtemp(join(tmpdir(), 'op-web-library-replay-'));
const original = join(scratch, 'original.op');
const downloads = join(scratch, 'downloads');
const note = 'Local browser review fixture, not file content';
const copyName = 'OpenPencil Starter Copy.op';
const output = process.argv[4] && resolve(process.argv[4]);
const verifyEmptyReview = process.env.OPENPENCIL_REQUIRE_R267_EMPTY_STATE === '1';

async function withDaemon(file, use) {
  const config = await mkdtemp(join(scratch, 'config-'));
  const child = spawn(daemon, ['--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0',
    '--file', file, '--config-root', config], {cwd: repo, env: {...process.env,
      OPENPENCIL_WEB_BUNDLE_DIR: pkg,
      OPENPENCIL_CANVASKIT_DIR: join(repo, 'crates/op-host-web/assets/canvaskit'),
      OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER: '0',
    }, stdio: ['pipe', 'pipe', 'inherit']});
  try {
    const {port} = await new Promise((resolve, reject) => {
      createInterface({input: child.stdout}).once('line', line => {
        try { resolve(JSON.parse(line)); } catch (error) { reject(error); }
      });
      child.once('error', reject);
      child.once('exit', code => reject(Error(`daemon exited ${code}`)));
    });
    assert.ok(port && Number(port) !== 4336, 'only a fresh random port');
    return await use(`http://127.0.0.1:${port}`);
  } finally {
    if (child.exitCode === null && !child.signalCode && child.pid) {
      // Managed daemons stop on stdin EOF. Keep the pipe open for the whole
      // session, including while Chrome attaches to the openerless tab.
      const exit = new Promise(done => child.once('exit', done));
      child.stdin.end();
      await Promise.race([exit, delay(500)]);
      if (child.exitCode === null && !child.signalCode) {
        child.kill();
        await Promise.race([exit, delay(1000)]);
      }
    }
  }
}

async function get(base, path) {
  const response = await fetch(base + path, {cache: 'no-store'});
  assert.equal(response.status, 200, path);
  return response.json();
}
const live = base => get(base, '/api/mcp/document');
const needle = state => state.document.pages[0].children.find(node => node.id === 'independent');
const network = tab => tab.events.filter(e => e.method === 'Network.requestWillBeSent')
  .map(e => new URL(e.params.request.url).pathname);
async function assertNoDaemon(tab) {
  const resources = await tab.js("performance.getEntriesByType('resource').map(i=>new URL(i.name).pathname)");
  assert.ok([...resources, ...network(tab)].every(path => !/^\/(api|mcp)\b/.test(path)),
    'library sends no daemon requests, including startup');
  return resources;
}

async function waitForLocalNote(tab, text) {
  await until(() => tab.js(`(async () => {
    const module = performance.getEntriesByType('resource')
      .find(entry => new URL(entry.name).pathname.endsWith('/web_bundled_comments.js'));
    return !!module && ((await (await import(module.name)).readBundledComments()) || '')
      .includes(${JSON.stringify(text)});
  })()`), 'confirmed IndexedDB comment commit', 10000);
}

async function reloadReady(tab) {
  const loader = async () => (await tab.cdp('Page.getFrameTree')).frameTree.frame.loaderId;
  const before = await loader();
  await tab.cdp('Page.reload');
  await until(async () => (await loader()) !== before, 'new document loader', 12000);
  await until(async () => await bootStatus(tab).catch(() => null) === 'ok', 'cold library reload', 22000);
}

async function mount(tab, base) {
  await tab.cdp('Network.setBlockedURLs', {urls: ['https://*']});
  // Chrome opens the next tab in this same disposable window. Arm its
  // initial CSS area before File activation, not after the catalog camera.
  const {windowId} = await tab.cdp('Browser.getWindowForTarget');
  await tab.cdp('Browser.setWindowBounds', {windowId, bounds: {width: 1280, height: 1130}});
  const chromeHeight = await tab.js('Math.max(0, outerHeight - innerHeight)');
  if (chromeHeight > 0 && chromeHeight < 180) {
    await tab.cdp('Browser.setWindowBounds', {windowId, bounds: {width: 1280, height: 1130 + chromeHeight}});
  }
  await tab.size(1280, 1130, 1);
  await tab.cdp('Page.navigate', {url: base + '/?locale=en-US'});
  await until(async () => await bootStatus(tab) === 'ok', 'mounted CanvasKit editor', 22000);
}

async function fileRow(tab, label) {
  // The independent library tab may still own Chrome's foreground input.
  await tab.cdp('Page.bringToFront');
  await tab.click(point(await byId(tab, 43540)));
  const row = await byLabel(tab, label, 'menuitem');
  await tab.click(point(row));
}

async function searchTable(tab, readOnly) {
  await tab.cdp('Page.bringToFront');
  await tab.click(point(await byId(tab, 1013))); // Real Components tab
  // The editable copy's CanvasKit shell can boot before its bound document.
  // Wait for an actual catalogue source, then focus the live search field.
  if (!readOnly) await byLabel(tab, 'Insert instance: Action button', 'button');
  await tab.click(point(await byLabel(tab, 'Search components')));
  await until(() => tab.js("document.activeElement.id === 'op-ime-input'"), 'component search IME focus');
  await tab.cdp('Input.insertText', {text: 'Records table'});
  return byLabel(tab, (readOnly ? '' : 'Insert instance: ') + 'Tables / Records table', 'button');
}

function walk(nodes) {
  return nodes.flatMap(node => [node, ...walk(node.children ?? [])]);
}

async function confirmEmptyReview(library, shot, dock, reference, width) {
  const dpr = await library.js('devicePixelRatio');
  assert.equal(dpr, 2);
  const circle = emptyReviewCircle(shot.data, dock, dpr, reference.circleFillRgb);
  const expected = reference.circleBoundsCss.map((n, i) => i % 2 === 0 ? n + width - reference.viewport[0] : n);
  const shift = width - 1280;
  const measure = {dpr, circle, reference: expected, dock,
    title: (await byLabel(library, 'No comments yet')).box,
    scope: (await byLabel(library, 'Only in this browser profile')).box};
  assert(circle.solidPixels > 600 * dpr * dpr, JSON.stringify(measure));
  assert(circle.bounds.every((n, i) => Math.abs(n - expected[i]) <= 0.5), JSON.stringify(measure));
  assert.deepEqual(measure.title, [1006 + shift, 210, 1258 + shift, 232]);
  assert.deepEqual(measure.scope, [1006 + shift, 134, 1258 + shift, 156]);
  return measure;
}

async function resizeReview(library, width, height) {
  await library.cdp('Emulation.setDeviceMetricsOverride', {width, height, deviceScaleFactor: 2, mobile: false});
  return until(async () => {
    const panel = (await nodes(library)).find(item => item.label === 'Local comments' && item.role === 'group');
    return panel?.box[0] === width - 288 && panel?.box[3] === height - 8 && panel.box;
  }, 'review layout after actual viewport resize');
}

try {
  await mkdir(downloads);
  if (output) await mkdir(output, {recursive: true});
  await copyFile(join(repo, 'docs/testing/fixtures/editor-left-assets.op'), original);
  const originalBytes = await readFile(original);
  const result = await withDaemon(original, base => withChrome(async root => {
    await mount(root, base);
    const servedWasm = Buffer.from(await (await fetch(base + '/pkg/op_host_web_bg.wasm')).arrayBuffer());
    const editorSha256 = archiveSha(servedWasm);
    assert.equal(editorSha256, archiveSha(await readFile(join(pkg, 'op_host_web_bg.wasm'))));
    const row = await byLabel(root, 'Unrelated rectangle', 'treeitem');
    const before = await live(base);
    await root.click(point(row));
    await until(async () => (await get(base, '/api/mcp/selection')).selectedIds?.includes('independent'), 'daemon selection');
    await root.key('ArrowRight', 'ArrowRight');
    const edited = await until(async () => {
      const state = await live(base);
      return needle(state)?.x !== needle(before)?.x && state;
    }, 'a real unsaved nudged layer');
    assert.deepEqual(await readFile(original), originalBytes);
    const mark = root.events.length;

    await fileRow(root, 'Open bundled library');
    const dest = base + '/?openpencil-library=starter&locale=en-US';
    const library = await openTab(root.debugPort, url => url === dest);
    let libraryViewport, reviewLayout;
    try {
      await library.cdp('Network.setBlockedURLs', {urls: ['https://*']});
      await until(async () => await bootStatus(library) === 'ok', 'mounted bundled library', 22000);
      assert.equal(await library.js('window.opener === null && self === top'), true);
      assert.match(await library.js('document.title'), /Starter \(read-only\)/);
      const resources = await assertNoDaemon(library);
      assert.ok(resources.includes(archivePath), 'the archive was fetched, not embedded');
      libraryViewport = {size: await library.js('[innerWidth, innerHeight, devicePixelRatio]'),
        zoom: (await byId(library, 43510)).label};
      if (output) {
        const shot = await library.cdp('Page.captureScreenshot', {format: 'png', captureBeyondViewport: false});
        await writeFile(join(output, 'library-opening.png'), Buffer.from(shot.data, 'base64'));
      }

      await library.cdp('Page.bringToFront');
      if (verifyEmptyReview) {
        await library.cdp('Emulation.setDeviceMetricsOverride', {
          width: 1280, height: 1130, deviceScaleFactor: 2, mobile: false,
        });
        await until(() => library.js('devicePixelRatio === 2'), 'reference device scale');
      }
      await library.click(point(await byLabel(library, 'Comment mode')));
      reviewLayout = {chat: (await byId(library, 7000)).box,
        comments: (await byLabel(library, 'Local comments', 'group')).box,
        zoom: (await byId(library, 43510)).label};
      assert.deepEqual(libraryViewport.size.slice(0, 2), [1280, 1130]);
      assert.deepEqual(reviewLayout.chat, [8, 99, 386, 1122], 'Chat stays open during review');
      assert.deepEqual(reviewLayout.comments, [992, 56, 1272, 1122], 'right review dock');
      assert.equal(reviewLayout.zoom, '40%', 'entering review keeps the library camera');
      if (output || verifyEmptyReview) {
        await library.cdp('Input.dispatchMouseEvent', {type: 'mouseMoved', x: 895, y: 49});
        await library.js('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
        const shot = await library.cdp('Page.captureScreenshot', {format: 'png', captureBeyondViewport: false});
        if (output) await writeFile(join(output, 'library-chat-comments.png'), Buffer.from(shot.data, 'base64'));
        if (verifyEmptyReview) {
          const reference = JSON.parse(await readFile(join(repo, 'docs/testing/web-bundled-library/review-layout-gap.json'), 'utf8')).pen;
          reviewLayout.empty = await confirmEmptyReview(library, shot, reviewLayout.comments, reference, 1280);
          const compact = await resizeReview(library, 820, 760);
          const compactShot = await library.cdp('Page.captureScreenshot', {format: 'png', captureBeyondViewport: false});
          reviewLayout.compactEmpty = await confirmEmptyReview(library, compactShot, compact, reference, 820);
          if (output) await writeFile(join(output, 'library-chat-comments-compact.png'), Buffer.from(compactShot.data, 'base64'));
          assert.deepEqual(await resizeReview(library, 1280, 1130), reviewLayout.comments);
        }
      }

      const component = await searchTable(library, true);
      assert.equal(component.disabled, 'true');
      await library.click(point(component)); // Pointer cannot place a Ref here.
      await library.key('Escape'); // Leaves the component-search text field.
      await library.key('r', 'KeyR'); // Cannot enter the rectangle tool.
      await library.key('c', 'KeyC'); // The real comment-mode shortcut.
      await byLabel(library, 'Local comments', 'group');
      await library.click([660, 310]);
      await until(() => library.js("document.activeElement.id === 'op-ime-input'"), 'real local comment input');
      await library.cdp('Input.insertText', {text: note});
      await library.key('Enter');
      const thread = await byLabel(library, note, 'button');
      assert.equal(thread.box[1], 167, 'nonempty list keeps room for the local scope');
      await byLabel(library, 'Only in this browser profile');
      await waitForLocalNote(library, note);
      if (output) {
        const shot = await library.cdp('Page.captureScreenshot', {format: 'png', captureBeyondViewport: false});
        await writeFile(join(output, 'library-components-comments.png'), Buffer.from(shot.data, 'base64'));
      }

      await library.cdp('Page.setDownloadBehavior', {behavior: 'allow', downloadPath: downloads});
      await fileRow(library, 'Save as');
      await until(async () => (await readdir(downloads)).includes(copyName), 'ordinary browser download');
      const copied = await readFile(join(downloads, copyName), 'utf8');
      assert.ok(!copied.includes(note), 'browser-local review is not serialized');
      const copy = JSON.parse(copied);
      const geometry = doc => walk(doc.pages[0].children).map(node => [node.id, node.type,
        node.x ?? 0, node.y ?? 0, node.width, node.height, node.ref, !!node.reusable, node.content]);
      assert.deepEqual(geometry(copy), geometry(archive), 'read-only denial preserves catalogue nodes');
      assert.ok(walk(copy.pages[0].children).some(node => node.id === 'cat-action-demo' && node.type === 'ref'));

      await reloadReady(library);
      await library.cdp('Page.bringToFront');
      const commentTool = await byLabel(library, 'Comment mode');
      if (commentTool.pressed !== 'true') await library.click(point(commentTool));
      await byLabel(library, 'Local comments', 'group');
      await byLabel(library, note, 'button');
      await assertNoDaemon(library);

      await library.cdp('Network.setCacheDisabled', {cacheDisabled: true});
      await library.cdp('Fetch.enable', {patterns: [{urlPattern: `*${archivePath}`}]});
      const cursor = library.events.length;
      await library.cdp('Page.reload');
      const paused = await until(() => library.events.slice(cursor).find(e => e.method === 'Fetch.requestPaused'), 'archive error lane', 15000);
      await library.cdp('Fetch.fulfillRequest', {requestId: paused.params.requestId, responseCode: 200,
        responseHeaders: [{name: 'Content-Type', value: 'application/json'}], body: Buffer.from('{invalid').toString('base64')});
      await until(async () => await bootStatus(library) === 'error', 'malformed archive fails closed', 15000);
      assert.equal((await nodes(library)).length, 0, 'no fallback CanvasKit editor');
      await assertNoDaemon(library);
    } finally { library.close(); }

    assert.equal(await root.js('location.search'), '?locale=en-US');
    assert.equal(await root.js('document.title'), 'OpenPencil');
    assert.equal((await byLabel(root, 'Unrelated rectangle', 'treeitem')).selected, 'true');
    assert.deepEqual((await get(base, '/api/mcp/selection')).selectedIds, ['independent']);
    assert.deepEqual((await live(base)).document, edited.document);
    assert.deepEqual(await readFile(original), originalBytes);
    assert.equal((await get(base, '/api/mcp/server')).fileBound, true);
    assert.ok(!network({events: root.events.slice(mark)}).includes('/api/mcp/sync-reset'));

    await fileRow(root, 'Save');
    await until(async () => needle({document: JSON.parse(await readFile(original, 'utf8'))}).x === needle(edited).x,
      'the caller can still save its real bound file');
    return {openerEditedX: needle(edited).x, archiveSha256: archiveSha(bytes), editorSha256, libraryViewport, reviewLayout, commentsAfterReload: true,
      libraryDaemonRequests: 0, boundSave: true, malformedRejected: true};
  }));
  await withDaemon(join(downloads, copyName), base => withChrome(async copy => {
    await mount(copy, base);
    const component = await searchTable(copy, false);
    assert.notEqual(component.disabled, 'true');
    await copy.click(point(component));
    await until(async () => walk((await live(base)).document.pages[0].children)
      .some(node => node.type === 'ref' && node.ref === 'cat-table' && !walk(archive.pages[0].children).some(n => n.id === node.id)),
    'ordinary reopened downloaded copy can insert a genuine Ref');
  }));
  const receipt = JSON.stringify({...result, editableReopen: true});
  if (output) await writeFile(join(output, 'replay.json'), receipt + '\n');
  console.log(receipt);
} finally { await rm(scratch, {force: true, recursive: true}); }
