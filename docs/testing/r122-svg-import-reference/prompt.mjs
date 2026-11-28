#!/usr/bin/env node
// Check cold loading of the unchanged Prompt Center catalogue and artwork.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { withDaemon } from '../r60-slides-rail/harness.mjs';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';

const [bundle, output, mode = 'candidate'] = process.argv.slice(2);
assert(bundle && output && ['baseline', 'candidate'].includes(mode));
const route = '/pkg/assets/prompt_center.toml';
const preview = '/pkg/assets/prompt_center_previews/gallery-wander.jpg';
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const source = await readFile(new URL('../../../crates/op-editor-core/assets/prompt_center.toml', import.meta.url));
await mkdir(output, { recursive: true });

let receipt;
await withDaemon(bundle, false, base => withChrome(async b => {
  await b.size(1298, 1029, 2);
  await b.cdp('Network.setBypassServiceWorker', { bypass: true });
  await b.cdp('Network.setBlockedURLs', { urls: ['https://*/*', '*/api/ai/*'] });
  await b.cdp('Page.navigate', { url: base + '/?locale=en-US&theme=dark' });
  const region = id => b.js(`document.querySelector('[data-op-a11y-id="${id}"]')?.dataset.opBounds`);
  const rect = (await until(() => region(1010), 'Agent tab')).split(',').map(Number);
  await b.click([(rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2]);
  await until(async () => (await region(7000))?.startsWith('8,95,'), 'open Agent rail');
  const response = (path, start = 0) => b.events.slice(start).filter(e =>
    e.method === 'Network.responseReceived' && new URL(e.params.response.url).pathname === path);
  assert.equal(response(route).length, 0, 'editor/Agent startup does not request the catalogue');
  const start = b.events.length;
  // Physical click on the Library glyph in the fixed no-provider Agent footer.
  await b.click([198, 1002]);
  let catalog = null;
  if (mode === 'candidate') {
    const { params } = await until(() => response(route, start)[0], 'staged catalogue response');
    assert.equal(params.response.status, 200);
    await until(() => b.events.find(e => e.method === 'Network.loadingFinished' &&
      e.params.requestId === params.requestId), 'catalogue download completed');
    const { body, base64Encoded } = await b.cdp('Network.getResponseBody', { requestId: params.requestId });
    const bytes = Buffer.from(body, base64Encoded ? 'base64' : 'utf8');
    assert.deepEqual(bytes, source);
    catalog = { status: 200, sha256: sha(bytes), requests: response(route).length };
    assert.equal(catalog.requests, 1);
  }
  const { params } = await until(() => response(preview, start)[0], 'first rendered card requested its artwork');
  assert.equal(params.response.status, 200);
  // Let the decoded image and modal paint settle, keeping only the first card.
  for (let i = 0; i < 12; i++) await b.stable();
  const { data } = await b.cdp('Page.captureScreenshot', {
    format: 'png', clip: { x: 194, y: 286, width: 290, height: 181, scale: 0.5 },
  });
  const image = Buffer.from(data, 'base64');
  await writeFile(join(output, 'prompt-card.png'), image);
  if (mode === 'baseline') assert.equal(response(route).length, 0);
  receipt = { mode, catalog, firstPreview: preview, firstPreviewStatus: 200, firstCardSha256: sha(image) };
}));
assert(receipt);
await writeFile(join(output, 'prompt.json'), JSON.stringify(receipt, null, 2) + '\n');
console.log(JSON.stringify(receipt));
