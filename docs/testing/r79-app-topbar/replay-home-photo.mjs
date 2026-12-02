#!/usr/bin/env node
// Verify the existing Studio card after moving its JPEG out of Web Wasm.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { screenPng } from '../../../tools/replay-editor-pixels.mjs';
import { repo, withDaemon } from '../r60-slides-rail/harness.mjs';

const [bundle, output] = process.argv.slice(2);
assert(bundle && output, 'Usage: node replay-home-photo.mjs /web-package /output');
await mkdir(output, { recursive: true });
const path = '/pkg/assets/home_examples/coffee-demo.jpg';
const source = await readFile(join(repo, 'crates/op-editor-ui/assets/home_examples/coffee-demo.jpg'));
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const hash = digest(await readFile(join(resolve(bundle), 'op_host_web_bg.wasm')));
const placeholder = Buffer.from([243, 233, 221]);

function photoChange(before, after) {
  let changed = 0;
  const box = [before.width, before.height, 0, 0];
  const colors = new Set();
  for (let y = 400; y < before.height; y++) {
    for (let x = before.width * .35 | 0; x < before.width * .7; x++) {
      if (!before.pixel(x, y).equals(placeholder)) continue;
      const pixel = after.pixel(x, y);
      if (pixel.equals(placeholder)) continue;
      colors.add(pixel.readUIntBE(0, 3));
      changed++;
      box[0] = Math.min(x, box[0]);
      box[1] = Math.min(y, box[1]);
      box[2] = Math.max(x + 1, box[2]);
      box[3] = Math.max(y + 1, box[3]);
    }
  }
  return { changed, box, uniqueColors: colors.size };
}

await withDaemon(bundle, false, base => withChrome(async b => {
  const asset = base + path;
  const events = (method, predicate = () => true) => b.events
    .filter(event => event.method === method && predicate(event.params))
    .map(event => event.params);
  const requests = () => events('Network.requestWillBeSent', e => e.request.url === asset);
  const point = ([x, y, r, b]) => [(x + r) / 2, (y + b) / 2];
  const controls = () => b.js(`[...document.querySelectorAll('[data-op-a11y-id]')].map(e=>({
    id:e.dataset.opA11yId, label:e.getAttribute('aria-label'),
    box:e.dataset.opBounds?.split(',').map(Number)
  }))`);
  const hit = async label => b.click(point((await until(async () => (await controls())
    .find(e => e.box && (e.id === label || e.label === label)), label, 20000)).box));
  await b.size(1400, 1050, 2);
  await b.cdp('Fetch.enable', { patterns: [{ urlPattern: asset, requestStage: 'Request' }] });
  await b.cdp('Page.navigate', { url: base + '/?theme=dark&locale=en-US' });
  await b.stable();
  await hit('43540');
  assert.equal(requests().length, 0, 'file editor must not load this Home-only image');
  await hit('Drafting table');
  const [paused] = await until(() => {
    const pending = events('Fetch.requestPaused', e => e.request.url === asset);
    return pending.length && pending;
  }, 'real Studio card requests its photo', 15000);
  await b.move([20, 60]);
  await delay(700);
  await b.stable();
  const pending = await b.shot();
  const before = screenPng(pending);
  await writeFile(join(output, 'placeholder.png'), Buffer.from(pending, 'base64'));
  await b.cdp('Fetch.continueRequest', { requestId: paused.requestId });
  const response = await until(() => events('Network.responseReceived',
    e => e.response.url === asset)[0], 'photo response');
  assert.equal(response.response.status, 200);
  // The daemon can serve raw asset bytes, which the editor reads as ArrayBuffer.
  assert(['image/jpeg', 'application/octet-stream'].includes(response.response.mimeType));
  await until(() => events('Network.loadingFinished', e => e.requestId === response.requestId)[0],
    'photo request finished');
  const payload = await b.cdp('Network.getResponseBody', { requestId: response.requestId });
  assert(payload.base64Encoded);
  assert.deepEqual(Buffer.from(payload.body, 'base64'), source, 'HTTP response equals the original photo');
  const { painted, optics } = await until(async () => {
    const painted = await b.shot();
    const optics = photoChange(before, screenPng(painted));
    return optics.changed >= 256 && optics.uniqueColors >= 32 && { painted, optics };
  }, 'placeholder is replaced by the decoded coffee photo');
  const [x0, y0, x1, y1] = optics.box;
  assert(x1 - x0 <= 160 && y1 - y0 <= 230, 'pixel change is local to the phone');
  assert.equal(requests().length, 1, 'placeholder painting must not duplicate the request');
  await writeFile(join(output, 'painted.png'), Buffer.from(painted, 'base64'));
  const receipt = { browser: (await b.cdp('Browser.getVersion')).product, hash, path,
    route: 'File → Drafting table', viewport: [1400, 1050, 2], beforeRequests: 0,
    requests: requests().length, status: response.response.status, mime: response.response.mimeType,
    sourceBytes: source.length, photoSha256: digest(source), optics };
  await writeFile(join(output, 'complete.json'), JSON.stringify(receipt, null, 2) + '\n');
  console.log(JSON.stringify(receipt));
}));
