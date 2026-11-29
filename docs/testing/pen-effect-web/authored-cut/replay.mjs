// Replay a supported authored .pen through the real file-bound Web product.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork, localBoot} from '../../r118-model-picker/network.mjs';
import {assertAuthoredCut, measureAuthoredCut} from './measure.mjs';
import {digest, pullAuthoredDocument, withAuthoredProject} from './with-project.mjs';

const [pkgArg, serverArg, outArg] = process.argv.slice(2);
assert.ok(pkgArg && serverArg && outArg, 'Usage: node replay.mjs BUNDLE WEB_SERVER OUTPUT');
const pkg = resolve(pkgArg), server = resolve(serverArg), out = resolve(outArg);
const editorHash = digest(await readFile(join(pkg, 'op_host_web_bg.wasm')));
await mkdir(out, {recursive: true});
await withAuthoredProject(server, pkg, async project => {
  const {base} = project;
  const response = await fetch(base + '/pkg/op_host_web_bg.wasm', {signal: AbortSignal.timeout(10_000)});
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
    await pullAuthoredDocument(project);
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
});
console.log('Actual file-bound .pen materialized both shader siblings and displayed the padded earlier cut.');
