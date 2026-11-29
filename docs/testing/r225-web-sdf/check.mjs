// No dependencies, browser profile, dev server, or checked-in binary needed.
// Each lane starts a fresh headless Chrome against an ephemeral loopback origin.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const chrome = process.env.R225_CHROME || (process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome');
const extraArgs = JSON.parse(process.env.R225_CHROME_ARGS || '[]');
assert.ok(Array.isArray(extraArgs) && extraArgs.every((arg) => typeof arg === 'string'));
const repo = new URL('../../../', import.meta.url);
const generatedFill = process.argv.includes('--generated-fill');
const penEffect = process.argv.includes('--pen-effect');
assert.ok(!(generatedFill && penEffect), 'select one host fixture');
const fillFixture = new URL('../pen-sdf-web-fill/fixture.mjs', import.meta.url);
const entry = penEffect ? new URL('../pen-effect-web/fixture.mjs', import.meta.url)
  : generatedFill ? fillFixture : new URL('fixture.mjs', import.meta.url);
const routes = new Map([
  ['/fixture.mjs', entry],
  ['/offset-capture.mjs', new URL('offset-capture.mjs', import.meta.url)],
  ['/op_ck_pen_sdf.js', new URL('crates/op-host-web/src/op_ck_pen_sdf.js', repo)],
  ['/witness.json', new URL('../r224-sdf-kernels/witness.json', import.meta.url)],
  ...['canvaskit.js', 'canvaskit.wasm'].map((name) =>
    [`/canvaskit/${name}`, new URL(`crates/op-host-web/assets/canvaskit/${name}`, repo)]),
  ...['analytic', 'coordinates', 'seed', 'jump', 'distance', 'gaussian', 'scharr'].map((name) =>
    [`/sksl/${name}`, new URL(`crates/op-editor-ui/src/pen_sdf/${name}.sksl`, repo)]),
]);
if (generatedFill || penEffect) {
  for (const file of ['bridge', 'bridge_geometry', 'bridge_text', 'bridge_raster_text',
    'bridge_font_style', 'bridge_video', 'image_cache', 'texture_pipeline', 'pen_sdf']) {
    const name = `op_ck_${file}.js`;
    routes.set(`/host/${name}`, new URL(`crates/op-host-web/src/${name}`, repo));
  }
}
if (penEffect) routes.set('/fill-fixture.mjs', fillFixture);
const types = {
  js: 'text/javascript', mjs: 'text/javascript', wasm: 'application/wasm', json: 'application/json',
};
const html = (dpr) => `<!doctype html>
<meta charset="utf-8">
<title>OpenPencil R225 WebGL field fixture</title>
<canvas id="fixture" width="${320 * dpr}" height="${192 * dpr}"></canvas>
<script src="/canvaskit/canvaskit.js"></script>
<script type="module">
  import('./fixture.mjs').then(({verify}) => verify(${dpr})).then(
    (value) => ({value}), (e) => ({error: e.stack || String(e)}),
  ).then((result) => fetch('/result', {method: 'POST', body: JSON.stringify(result)}));
</script>`;

async function lane(dpr) {
  const profile = await mkdtemp(join(tmpdir(), 'openpencil-r225-'));
  let child;
  let exited;
  let timer;
  let stderr = '';
  let complete;
  let fail;
  const outcome = new Promise((resolve, reject) => { complete = resolve; fail = reject; });
  const server = createServer(async (req, res) => {
    try {
      if (req.method === 'POST' && req.url === '/result') {
        const body = [];
        let bytes = 0;
        for await (const chunk of req) {
          bytes += chunk.length;
          if (bytes > 32768) throw new Error('oversized fixture result');
          body.push(chunk);
        }
        const result = JSON.parse(Buffer.concat(body).toString('utf8'));
        res.writeHead(204).end();
        if (result.error) fail(new Error(result.error));
        else complete(result.value);
      } else if (req.method === 'GET' && req.url === '/') {
        res.writeHead(200, { 'Content-Type': 'text/html' }).end(html(dpr));
      } else if (req.method === 'GET' && routes.has(req.url)) {
        const asset = routes.get(req.url);
        const type = types[asset.pathname.split('.').at(-1)] || 'text/plain';
        res.writeHead(200, { 'Content-Type': type }).end(await readFile(asset));
      } else {
        res.writeHead(404).end();
      }
    } catch (error) {
      res.end();
      fail(error);
    }
  });
  try {
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    const url = `http://127.0.0.1:${server.address().port}/`;
    child = spawn(chrome, [
      ...extraArgs,
      '--headless=new', '--no-first-run', '--no-default-browser-check',
      '--disable-background-networking', '--disable-component-update', '--disable-sync',
      '--disable-default-apps', '--no-proxy-server',
      '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1',
      `--user-data-dir=${profile}`, `--force-device-scale-factor=${dpr}`,
      url,
    ], { stdio: ['ignore', 'ignore', 'pipe'] });
    exited = new Promise((resolve) => {
      child.once('error', (err) => { fail(err); resolve(); });
      child.once('exit', (code, signal) => {
        fail(new Error(`Chrome exited before the ${dpr}x report (${code ?? signal})`));
        resolve();
      });
    });
    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (data) => { stderr = (stderr + data).slice(-3000); });
    timer = setTimeout(() => fail(new Error(`Chrome did not complete the ${dpr}x fixture`)), 25000);
    return await outcome;
  } catch (err) {
    if (stderr) console.error(stderr);
    throw err;
  } finally {
    clearTimeout(timer);
    if (child?.pid) child.kill();
    if (exited) {
      const kill = setTimeout(() => child.kill('SIGKILL'), 1500);
      await exited;
      clearTimeout(kill);
    }
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
    await rm(profile, { recursive: true, force: true, maxRetries: 4, retryDelay: 100 });
  }
}

for (const dpr of [1, 2]) {
  const result = await lane(dpr);
  console.log(JSON.stringify(result, null, 2));
}
