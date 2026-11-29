// Default-deny browser traffic and observe real Inspector paint calls.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';

export const sha = bytes => createHash('sha256').update(bytes).digest('hex');
export const SAVE = '/api/file/save';

export async function inspect(browser, origin, bundle, wasmHash, cold) {
  const main = await readFile(join(bundle, 'op_host_web.js'), 'utf8');
  const relative = main.match(/from ['"](\.\/snippets\/[^'"\n]+\/op_ck_bridge\.js)['"]/)?.[1];
  assert(relative, 'locate the supplied bundle’s CanvasKit bridge');
  const bridgeURL = new URL(relative, origin + '/pkg/').href;
  const bridge = await readFile(join(bundle, relative), 'utf8');
  const init = 'export async function opCkInit(';
  assert.equal(bridge.split(init).length, 2);
  const traced = bridge.replace(init, 'async function untracedInit(') + `
    export async function opCkInit(...args) {
      const bridge = await untracedInit(...args);
      let frame = [];
      for (const key of ['beginFrame','endFrame','drawText','drawShapedText']) {
        const original = bridge[key];
        bridge[key] = function (...values) {
          if (key === 'beginFrame') frame = [];
          if (key.startsWith('draw') && frame.length < 4000) frame.push(values.slice(0,5));
          const result = original.apply(this, values);
          if (key === 'endFrame') window.r221Paint = frame;
          return result;
        };
      }
      return bridge;
    }`;
  const wasm = await fetch(origin + '/pkg/op_host_web_bg.wasm', {redirect: 'error'});
  assert(wasm.ok && sha(Buffer.from(await wasm.arrayBuffer())) === wasmHash, 'exact candidate Wasm');
  await browser.cdp('Network.setCacheDisabled', {cacheDisabled: true});
  await browser.cdp('Network.setBypassServiceWorker', {bypass: true});
  await browser.cdp('Network.setBlockedURLs', {urls: ['ws://*/*', 'wss://*/*']});
  const reads = ['/', '/favicon.ico', '/api/mcp/server', '/api/mcp/document', '/api/mcp/selection',
    '/api/mcp/version', '/api/mcp/events', '/api/mcp/indicators', '/api/collab/state'];
  const sync = ['/api/mcp/document', '/api/mcp/selection', '/api/mcp/sync-reset'];
  let saving = false;
  const delivered = [], blocked = [], errors = [];
  browser.listen('Fetch.requestPaused', ({requestId, request}) => {
    const url = new URL(request.url), method = request.method;
    const allowed = url.origin === origin && (method === 'GET' && (reads.includes(url.pathname) ||
        ['/pkg/', '/canvaskit/', '/assets/'].some(p => url.pathname.startsWith(p))) ||
      method === 'POST' && (sync.includes(url.pathname) || saving && !cold && url.pathname === SAVE));
    (allowed ? delivered : blocked).push([method, url.pathname]);
    const send = !allowed ? browser.cdp('Fetch.failRequest', {requestId, errorReason: 'BlockedByClient'})
      : url.href === bridgeURL && method === 'GET' ? browser.cdp('Fetch.fulfillRequest', {
        requestId, responseCode: 200, responseHeaders: [{name: 'Content-Type', value: 'text/javascript'}],
        body: Buffer.from(traced).toString('base64'),
      }) : browser.cdp('Fetch.continueRequest', {requestId});
    void send.catch(error => errors.push(error.message));
  });
  await browser.cdp('Fetch.enable', {patterns: [{urlPattern: '*', requestStage: 'Request'}]});
  return {
    paint: () => browser.js('window.r221Paint ?? []'),
    allowSave: () => { saving = true; },
    receipt: () => {
      assert.deepEqual(errors, []);
      return {bridgeSha256: sha(bridge), delivered, blocked};
    },
  };
}
