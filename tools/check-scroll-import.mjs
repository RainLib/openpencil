// Exercise the canonical extractor and extension scroll lifecycle in a real DOM.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {withChrome, until} from './replay-layer-tree-browser.mjs';
import {restoreScroll, settlePageForCapture} from '../packages/op-chrome-extension/capture.js';

const fixture = new URL('../crates/op-html/tests/fixtures/scrolling_catalog.html', import.meta.url);
const extractor = await readFile(new URL('../crates/op-html/assets/snapshot-extractor.js', import.meta.url), 'utf8');
const vendor = await readFile(new URL('../packages/op-chrome-extension/vendor/snapshot-extractor.js', import.meta.url), 'utf8');
assert.equal(extractor, vendor);
const output = extractor.indexOf('  var output = JSON.stringify(snapshot');
assert.ok(output > 0);
const capture = extractor.slice(0, output) + 'return snapshot;})(globalThis.openpencilSnapshotOptions)';
const html = await readFile(fixture, 'utf8');

await withChrome(async browser => {
  await browser.cdp('Emulation.setDeviceMetricsOverride', {width:992, height:835, deviceScaleFactor:1, mobile:false});
  for (const [selector, expected] of [[null,26], ['#catalog',26], ['article:nth-of-type(11)',1]]) {
    await browser.cdp('Page.navigate', {url:'data:text/html;charset=utf-8,' + encodeURIComponent(html)});
    await until(() => browser.js('document.querySelectorAll("article").length === 26'), 'catalog');
    await browser.js('document.getElementById("port").scrollTop = 1180');
    await until(() => browser.js('!!document.querySelector("article:nth-of-type(11) p")'), 'middle poster');
    const id = JSON.stringify(selector);
    await browser.js(`globalThis.openpencilSnapshotOptions = {
        root: ${id} && document.querySelector(${id}),
        inspectScrollport(port) { globalThis.openpencilCapture = {scrollport:port}; },
      };${extractor}`);
    assert.equal(await browser.js('globalThis.openpencilCapture.scrollport.id'), 'port');
    await browser.js('delete globalThis.openpencilSnapshotOptions.inspectScrollport');
    const previous = await browser.js(`(${settlePageForCapture})(1500, ${Boolean(selector)})`);
    const result = await browser.js(capture);
    await browser.js(`(${restoreScroll})(${JSON.stringify(previous)})`);
    assert.equal(await browser.js('document.getElementById("port").scrollTop'),1180);
    const nodes = [];
    function visit(node) {
      nodes.push(node);
      for (const child of node.children ?? []) visit(child);
    }
    visit(result.root);
    const posters = nodes.filter(n => n.kind === 'text' && n.text.startsWith('Poster '));
    assert.equal(posters.length, expected);
    if (expected === 26) {
      assert.equal(result.root.rect.h, 3435);
      const last = posters.find(n => n.text === 'Poster 25');
      assert.ok(last.rect.y - result.root.rect.y > 3000);
      const clip = nodes.find(n => n.rect.w === 95 && n.rect.h === 20);
      assert.equal(clip.styles.overflow, 'hidden');
    } else {
      assert.deepEqual([result.root.rect.w, result.root.rect.h], [468,216]);
      assert.ok(previous === null);
    }
  }
});
