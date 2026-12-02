// No build needed. Exercises the production browser transport modules, not a
// mounted CanvasKit editor. See replay.mjs for the real product File action.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {openTab} from './browser.mjs';

const source = new URL('../../../crates/op-host-web/src/', import.meta.url);
const archive = await readFile(new URL('../../../crates/op-host-desktop/assets/starter-library.op', import.meta.url));
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const sources = new Map(await Promise.all(['web_bundled_library.js', 'web_bundled_comments.js']
  .map(async name => [`/${name}`, await readFile(new URL(name, source))])));
let response = 'valid';
const requests = [];
const server = createServer((req, res) => {
  const path = new URL(req.url, 'http://localhost').pathname;
  requests.push({path, method: req.method, cookie: req.headers.cookie ?? null});
  if (sources.has(path)) {
    res.writeHead(200, {'Content-Type': 'text/javascript'}).end(sources.get(path));
  } else if (path === '/pkg/assets/starter-library.op') {
    const headers = {'Content-Type': 'application/octet-stream', 'Cache-Control': 'no-store'};
    if (response === 'missing') res.writeHead(404, headers).end('not staged');
    else if (response === 'redirect') res.writeHead(302, {Location: '/api/mcp/document'}).end();
    else if (response === 'oversized') {
      res.writeHead(200, headers).write(Buffer.alloc(2 * 1024 * 1024, 0x20));
      res.end('1');
    } else if (response === 'bad UTF-8') res.writeHead(200, headers).end(Buffer.from([0xff]));
    else res.writeHead(200, headers).end(archive);
  } else if (path === '/') {
    res.writeHead(200, {'Content-Type': 'text/html'}).end(`<!doctype html>
      <button id=go>Open</button><script type=module>
      import {openBundledLibraryTab} from '/web_bundled_library.js';
      document.cookie = 'fixture=never-send-to-archive';
      window.localDraft = 'unsaved in the opener';
      document.getElementById('go').onmousedown = e => {
        window.trusted = e.isTrusted && navigator.userActivation.isActive;
        openBundledLibraryTab('en-US');
      };
      window.ready = true;
      </script>`);
  } else res.writeHead(404).end();
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;
const reader = "import('/web_bundled_library.js').then(m=>m.fetchBundledLibrary())";
const comments = "import('/web_bundled_comments.js')";

try {
  const receipt = await withChrome(async (main) => {
    // root is the actual host route. Extra query values are never forwarded by
    // the JS launcher. The Rust offer/route policy has its own tests.
    await main.cdp('Page.navigate', {url: `${origin}/?fixture=never-copy&theme=dark`});
    await until(() => main.js('window.ready'), 'transport fixture ready');
    await main.click([30, 20]);
    assert.equal(await main.js('window.trusted'), true);
    const dest = `${origin}/?openpencil-library=starter&locale=en-US`;
    const library = await openTab(main.debugPort, candidate => candidate === dest);
    try {
      assert.equal(await library.js('window.opener === null && top === self'), true);
      assert.notEqual(await main.js('location.href'), dest);
      assert.equal(await main.js('window.localDraft'), 'unsaved in the opener');
      const text = await library.js(reader);
      assert.equal(sha(Buffer.from(text)), sha(archive));
      assert.equal(JSON.parse(text).pages[0].children[1].id, 'starter-catalog');
      assert.equal(requests.find(r => r.path === '/pkg/assets/starter-library.op').cookie, null);
      for (response of ['missing', 'redirect', 'oversized', 'bad UTF-8']) {
        assert.equal(await library.js(`(async()=>{
          try { await ${reader}; return false; } catch { return true; }
        })()`), true, response);
      }
      assert.ok(!requests.some(r => r.path.startsWith('/api/')), 'no archive diversion or API request');

      const read = `${comments}.then(m=>m.readBundledComments())`;
      const write = (base, value) => `${comments}.then(m=>m.saveBundledComments(${JSON.stringify(base)},${JSON.stringify(value)}))`;
      const a = '{"version":1,"library":"openpencil-starter","threads":[]}';
      const b = a + ' ';
      assert.equal(await library.js(read), null);
      assert.equal(await main.js(read), null);
      const races = await Promise.all([library.js(write(null, a)), main.js(write(null, b))]);
      assert.equal(races.filter(Boolean).length, 1, 'real cross-tab IDB CAS');
      const winner = races[0] ? a : b;
      assert.equal(await main.js(read), winner);
      assert.equal(await library.js(read), winner);
      assert.equal(await library.js(write(null, a)), false, 'stale absence cannot overwrite');
      await library.cdp('Page.reload');
      await until(() => library.js('window.ready'), 'reload library tab');
      assert.equal(await library.js(read), winner, 'a cold tab reads the persisted bytes');

      // Put a non-string corrupt record directly into the disposable profile.
      await main.js(`new Promise((resolve,reject)=>{
        const req=indexedDB.open('openpencil-bundled-comments',1);
        req.onsuccess=()=>{
          const db=req.result,tx=db.transaction('libraries','readwrite');
          tx.objectStore('libraries').put({corrupt:true},'starter-v1');
          tx.oncomplete=()=>{db.close();resolve()}; tx.onabort=()=>reject(tx.error);
        };
      })`);
      for (const operation of [read, write(winner, a)]) {
        assert.equal(await library.js(`(async()=>{
          try { await ${operation}; return false; } catch { return true; }
        })()`), true);
      }
      const blockedCount = requests.filter(r => r.path === '/pkg/assets/starter-library.op').length;
      return {browser: await main.js('navigator.userAgent'),
        trustedPopup: true, openerless: true, archiveBytes: archive.length, archiveSha256: sha(archive),
        archiveRequests: blockedCount, daemonRequests: 0, crossTabCasWinners: 1, corruptStoreRejected: true};
    } finally { library.close(); }
  });
  await withChrome(async (independent) => {
    await independent.cdp('Page.navigate', {url: origin + '/'});
    await until(() => independent.js('window.ready'), 'independent Chrome profile');
    assert.equal(await independent.js(`${comments}.then(m=>m.readBundledComments())`), null);
  });
  console.log(JSON.stringify({...receipt, newProfileStartsEmpty: true}));
} finally { await new Promise(resolve => server.close(resolve)); }
