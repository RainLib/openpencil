import assert from 'node:assert/strict';
import {mkdir, readdir, readFile, writeFile} from 'node:fs/promises';
import {join, extname} from 'node:path';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {paths, sha} from './inputs.mjs';

const view = [1280, 900, 2];
const dot = ([l,t,r,b]) => [(l+r)/2, (t+b)/2];
const scalar = value => JSON.stringify(value);

// Test-only browser probes. Record controlled booleans, counts and timings,
// not app-console logs, credential headers, clipboard bodies or filenames.
function observe({mode, build, firstData, secondData}) {
  const aud = window.r231Replay = {
    input: [], workers: 0, blockedWorkers: 0, workerBlob: true, notices: [],
    warningCount: 0, mainHeld: 0, staleHeld: 0, staleReleased: 0,
  };
  for (const type of ['pointerdown', 'change', 'drop', 'paste']) {
    document.addEventListener(type, event => {
      if (type === 'change' && !(event.target instanceof HTMLInputElement && event.target.type === 'file')) return;
      const row = {type, trusted: event.isTrusted, target: event.target?.tagName};
      if (type === 'change') row.files = event.target.files.length;
      if (type === 'drop') row.files = event.dataTransfer?.files.length;
      if (type === 'paste') {
        const html = event.clipboardData?.getData('text/html') ?? '';
        row.fixture = html.includes(firstData) ? 'first' : html.includes(secondData) ? 'second'
          : html.includes('malformed Figma fixture') ? 'malformed' : 'unknown';
      }
      if (aud.input.length < 128) aud.input.push(row);
    }, true);
  }
  const originalWarn = console.warn;
  console.warn = function(message, ...args) {
    if (typeof message === 'string' && message.startsWith('[import-figma] warning:')) aud.warningCount++;
    return originalWarn.apply(this, [message, ...args]);
  };
  window.Worker = new Proxy(window.Worker, {
    construct(ctor, args, target) {
      if (args[1]?.name !== 'openpencil-figma-import') return Reflect.construct(ctor, args, target);
      if (mode === 'worker-blocked') {
        aud.blockedWorkers++;
        throw new DOMException('Fixture rejected this Worker constructor', 'SecurityError');
      }
      aud.workers++;
      aud.workerBlob &&= String(args[0]).startsWith('blob:');
      const worker = Reflect.construct(ctor, args, target);
      worker.addEventListener('message', event => {
        const message = event.data;
        if (message?.type === 'codec-instantiated') aud.notices.push({instantiated: true});
        else if (message) aud.notices.push({
          ok: message.ok === true, pages: Number(message.pageCount || 0),
          small: !Object.hasOwn(message, 'fullDocumentJson'),
        });
      });
      return worker;
    },
  });

  if (mode === 'paste') {
    let release;
    const gate = new Promise(resolve => { release = resolve; });
    aud.releaseMain = release;
    const instantiate = WebAssembly.instantiate;
    const suffix = new TextEncoder().encode('openpencil-figma-v1:' + build);
    WebAssembly.instantiate = function(source, ...rest) {
      const bytes = source instanceof ArrayBuffer ? new Uint8Array(source)
        : ArrayBuffer.isView(source) ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength) : null;
      if (bytes && bytes.length >= suffix.length && suffix.every((byte, i) =>
        bytes[bytes.length - suffix.length + i] === byte)) {
        aud.mainHeld++;
        return gate.then(() => Reflect.apply(instantiate, this, [source, ...rest]));
      }
      return Reflect.apply(instantiate, this, [source, ...rest]);
    };
  }

  if (mode === 'stale') {
    let release;
    const gate = new Promise(resolve => { release = resolve; });
    aud.releaseStale = release;
    const text = Blob.prototype.text;
    Blob.prototype.text = function() {
      const result = text.call(this);
      if (this.type !== 'application/json') return result;
      return result.then(async source => {
        let doc;
        try { doc = JSON.parse(source); } catch { return source; }
        // Hold only delivery of the actual committed synthetic Figma Blob.
        if (doc.name === 'fixture' && doc.pages?.[0]?.children?.[0]?.id === 'fig_1') {
          aud.staleHeld++;
          await gate;
          aud.staleReleased++;
        }
        return source;
      });
    };
  }
}

export async function mount(b, base, lab, mode, firstLayer, step) {
  const scope = new URL(base);
  assert(scope.protocol === 'http:' && scope.hostname === '127.0.0.1'
    && scope.port && scope.port !== '4336', 'only the disposable managed origin');
  const allowNormal = localBoot(base);
  const companions = new Set([paths.glue, paths.wasm]);
  // This replay uses local Save as, so a converted document is never sent
  // through live document push, remote conversion or daemon Save.
  const guard = await guardNetwork(b, (url, method) => allowNormal(url, method)
    && !(mode === 'prep-blocked' && companions.has(url.pathname)));
  await b.cdp('Network.setCacheDisabled', {cacheDisabled: true});
  await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  await b.size(...view);
  await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source:
    '(' + observe.toString() + ')(' + scalar({mode, build: lab.bundle.descriptor.id,
      firstData: lab.source.clip.firstData, secondData: lab.source.clip.secondData}) + ')'});
  const page = await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
  assert(!page.errorText, 'mounted the disposable host');
  const rows = () => b.js("[...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e=>({" +
    "id:e.dataset.opA11yId,label:e.getAttribute('aria-label'),role:e.getAttribute('role')," +
    "pressed:e.getAttribute('aria-pressed'),box:e.dataset.opBounds.split(',').map(Number)" +
    '})).filter(({box:[l,t,r,b]})=>l<r&&t<b)');
  const lookup = async (label, role) => (await rows()).find(row =>
    (typeof label === 'number' ? row.id === String(label) : row.label === label)
    && (!role || row.role === role));
  const find = (label, role) => until(() => lookup(label, role), String(label) + ' painted', 15000);
  const click = async (label, role) => {
    await b.click(dot((await find(label, role)).box));
    await b.stable();
  };
  const fileItem = async label => {
    await click('File menu', 'button');
    await click(label, 'menuitem');
  };
  step('mounted File menu and seed layer');
  await find('File menu', 'button');
  if (!await lookup(firstLayer, 'treeitem')) {
    const sidebar = await lookup(1022, 'button');
    if (sidebar?.pressed === 'false') await click(1022, 'button');
    const tab = await find(1011);
    if (tab.pressed !== 'true') await click(1011);
  }
  await find(firstLayer, 'treeitem');

  const driverUrl = new URL(lab.bundle.driver, base);
  driverUrl.searchParams.set('v', lab.bundle.descriptor.id);
  const status = () => b.js('(async()=>{const url=' + scalar(driverUrl.href) +
    ';if(!performance.getEntriesByName(url).length)return null;' +
    'const driver=await import(url);return driver.opFigmaCodecStatus()})()');
  step('expected preparation state without codec instantiation');
  const boot = await until(async () => {
    const current = await status();
    const expected = mode === 'prep-blocked' ? 'unavailable' : 'ready';
    return current?.state === expected
      && await b.js('document.documentElement.dataset.opFigmaCodec') === expected && current;
  }, 'matching Figma preparation state', 20000);
  assert.equal(boot.build, lab.bundle.descriptor.id);
  assert.equal(boot.preparedWasmBytes, mode === 'prep-blocked' ? 0 : lab.bundle.descriptor.byteLength);
  assert.deepEqual([boot.mainInstances, boot.workerInstances], [0, 0], 'preparation is not instantiation');

  function receipt(pathname, withVersion = false) {
    const url = new URL(pathname, base);
    if (withVersion) url.searchParams.set('v', boot.build);
    return until(() => b.events.find(event => event.method === 'Network.responseReceived'
      && event.params.response.url === url.href), pathname + ' was actually served', 15000);
  }
  step('browser consumed editor, adapter, and exact staged companion bytes');
  for (const [pathname, versioned] of [[paths.editor,false], [paths.editorWasm,false], [lab.bundle.driver,true],
    ...(mode === 'prep-blocked' ? [] : [[paths.glue,true],[paths.wasm,true]])]) {
    const observed = (await receipt(pathname, versioned)).params.response;
    assert.equal(observed.status, 200, 'candidate asset HTTP status');
    const served = await fetch(observed.url, {redirect: 'error', signal: AbortSignal.timeout(12000)});
    assert(served.ok && sha(Buffer.from(await served.arrayBuffer())) === lab.bundle.hashes[pathname],
      'served bytes match the pinned input');
  }
  const mod = await b.js('navigator.platform.includes("Mac") ? 4 : 2');
  return {b, view, mode, guard, boot, status, rows, find, lookup, click, fileItem, mod};
}

const audit = ui => ui.b.js('(({releaseMain,releaseStale,...receipt})=>receipt)(window.r231Replay)');
const input = ui => ui.b.js('window.r231Replay.input');
export {audit};

async function liveCanvasPoint(ui, dy) {
  const point = await ui.b.js("(()=>{const c=document.getElementById('op');" +
    'if(!(c instanceof HTMLCanvasElement))return null;const b=c.getBoundingClientRect();const x=b.left+b.width/2;' +
    'const y=b.top+b.height/2+' + dy + ';return document.elementFromPoint(x,y)===c?[x,y]:null})()');
  assert(Array.isArray(point), 'physical point resolves to the real editor canvas');
  return point;
}

export async function openPicker(ui, file, kind) {
  const {b} = ui;
  const since = b.events.length;
  const before = (await input(ui)).length;
  await b.cdp('Page.setInterceptFileChooserDialog', {enabled: true});
  try {
    if (kind === 'figma') {
      await b.key('F', 'KeyF', ui.mod | 8);
      await b.stable();
      // Figma's fixed centred modal has its browse/drop hit centred in
      // the workbench. The proof is the native .fig chooser that opens.
      await b.click(await liveCanvasPoint(ui, 12));
    } else {
      await ui.fileItem('Open file');
    }
    const opened = await until(() => b.events.slice(since).find(event =>
      event.method === 'Page.fileChooserOpened'), 'actual ' + kind + ' picker', 10000);
    assert.equal(opened.params.mode, 'selectSingle');
    const {backendNodeId} = opened.params;
    assert(Number.isInteger(backendNodeId));
    const {node} = await b.cdp('DOM.describeNode', {backendNodeId});
    const attrs = Object.fromEntries(Array.from({length: node.attributes.length / 2},
      (_, i) => node.attributes.slice(i * 2, i * 2 + 2)));
    assert.equal(attrs.type, 'file');
    assert.equal(attrs.accept, kind === 'figma' ? '.fig' : '.op,.pen');
    await b.cdp('DOM.setFileInputFiles', {backendNodeId, files: [file]});
    const event = await until(async () => (await input(ui)).slice(before)
      .find(row => row.type === 'change'), 'real chooser change event');
    assert(event.trusted && event.files === 1 && event.target === 'INPUT');
    assert((await input(ui)).slice(before).some(row => row.type === 'pointerdown' && row.trusted));
    return {kind, accept: attrs.accept, trustedChange: true};
  } finally {
    await b.cdp('Page.setInterceptFileChooserDialog', {enabled: false});
  }
}

export async function dropFile(ui, file) {
  const before = (await input(ui)).length;
  const [x,y] = await liveCanvasPoint(ui, 75);
  const data = {items: [], files: [file], dragOperationsMask: 1};
  for (const type of ['dragEnter','dragOver','drop']) await ui.b.cdp('Input.dispatchDragEvent', {type,x,y,data});
  const event = await until(async () => (await input(ui)).slice(before)
    .find(row => row.type === 'drop'), 'actual browser file drop');
  assert(event.trusted && event.files === 1 && event.target === 'CANVAS');
  return {ext: extname(file), trustedDrop: true};
}

export async function localSave(ui, directory) {
  await mkdir(directory);
  await ui.b.cdp('Browser.setDownloadBehavior', {behavior: 'allow', downloadPath: directory});
  await ui.fileItem('Save as');
  return until(async () => {
    const files = await readdir(directory);
    // Chromium may configure its own ancillary downloads. Wait for the
    // actual completed .op file, not unrelated temporary browser files.
    const approved = files.filter(name => name.endsWith('.op'));
    if (!approved.length) return false;
    assert.equal(approved.length, 1);
    const file = join(directory, approved[0]);
    const bytes = await readFile(file);
    return {file, doc: JSON.parse(bytes), sha256: sha(bytes)};
  }, 'real local Save as produced an .op download', 12000);
}

export async function installClipboard(ui, base, html) {
  // The shell runs only in the existing isolated Chromium headless harness.
  // Write fixture bytes to that browser's clipboard; never read a prior item.
  await ui.b.cdp('Browser.grantPermissions', {origin: base,
    permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite']});
  const result = await ui.b.cdp('Runtime.evaluate', {
    expression: "navigator.clipboard.write([new ClipboardItem({'text/html':new Blob([" +
      scalar(html) + "],{type:'text/html'}),'text/plain':new Blob(['R231 synthetic paste'],{type:'text/plain'})})])",
    awaitPromise: true, returnByValue: true, userGesture: true,
  });
  assert(!result.exceptionDetails, 'write fixture to the private Chromium clipboard');
}

export async function paste(ui, base, html, fixture) {
  const before = (await input(ui)).length;
  await installClipboard(ui, base, html);
  // A remote-debugging key alone lacks the platform paste command on
  // headless macOS. Send that native editing command on the same keydown
  // instead of synthesizing a ClipboardEvent or calling the import bridge.
  const key = {key: 'v', code: 'KeyV', modifiers: ui.mod, windowsVirtualKeyCode: 86};
  await ui.b.cdp('Input.dispatchKeyEvent', {type: 'rawKeyDown', ...key, commands: ['paste']});
  await ui.b.cdp('Input.dispatchKeyEvent', {type: 'keyUp', ...key});
  const event = await until(async () => (await input(ui)).slice(before)
    .find(row => row.type === 'paste'), 'trusted Chromium paste');
  assert(event.trusted && event.fixture === fixture, 'keyboard delivered the selected fixture HTML');
  return {fixture, trusted: true};
}

export async function focusCanvas(ui) {
  await ui.b.click(await liveCanvasPoint(ui, 170));
}

export function leaseCounts(ui) {
  // Only call after evidence of a real Worker commit. Inspect counts, not
  // payloads, and never create a store on behalf of the product.
  return ui.b.js(`new Promise((resolve,reject)=>{
    const r=indexedDB.open('openpencil-figma-temp',1);
    r.onupgradeneeded=()=>r.transaction.abort();
    r.onerror=()=>reject(Error('no committed-worker database'));
    r.onsuccess=()=>{
      const db=r.result,tx=db.transaction(['records','manifests'],'readonly');
      const records=tx.objectStore('records').count(),manifests=tx.objectStore('manifests').count();
      tx.oncomplete=()=>{db.close();resolve({records:records.result,manifests:manifests.result})};
      tx.onabort=()=>{db.close();reject(Error('lease count aborted'))};
    };
  })`);
}

export function armStorageFailure(ui) {
  return ui.b.js(`new Promise((resolve,reject)=>{
    const r=indexedDB.open('openpencil-figma-temp',2);
    r.onerror=()=>reject(Error('could not seed isolated version mismatch'));
    r.onsuccess=()=>{const db=r.result;const version=db.version;db.close();resolve(version)};
  })`);
}

export async function shot(ui, file) {
  await ui.b.stable();
  await writeFile(file, Buffer.from(await ui.b.shot(), 'base64'), {flag: 'wx'});
}

export async function takeOffline(ui, disconnect) {
  await ui.guard.freeze();
  // Close this lane's same-origin server as well. A separate Worker target
  // cannot reach those files even if a debugger's page rules miss its fetch.
  assert(await disconnect(), 'disposable origin actually disconnected');
  ui.disconnected = true;
}

export function networkProof(ui, offline = false) {
  const {delivered, blocked} = ui.guard.result();
  const isCodec = row => [paths.glue, paths.wasm].includes(row[2]);
  const codecLoads = delivered.filter(isCodec).length;
  const blockedCodec = blocked.filter(isCodec).length;
  assert.equal(codecLoads, ui.mode === 'prep-blocked' ? 0 : 2, 'one preparation of both codec assets');
  if (offline) {
    assert(ui.disconnected);
    assert.equal(blockedCodec, 0, 'file work did not retry a companion request while offline');
  }
  assert(!delivered.some(([method,,path]) => method === 'POST'
    && ['/api/figma/convert','/api/mcp/document','/api/file/save'].includes(path)));
  return {offline, originDisconnected: ui.disconnected === true,
    codecLoads, blockedCodec, noConversionOrDocumentDelivery: true};
}
