// Exercise the initial locale of the real CanvasKit editor, not a mocked translator.
import assert from 'node:assert/strict';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [outputArg, packageArg, daemonArg] = process.argv.slice(2);
assert(outputArg && packageArg && daemonArg, 'Usage: node replay.mjs OUTPUT WEB_PACKAGE DAEMON');
const out = resolve(outputArg), bundle = await realpath(packageArg);
process.env.OPENPENCIL_REPLAY_DAEMON = await realpath(daemonArg);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out, {recursive: true});
const fixture = fileURLToPath(new URL('../fixtures/editor-left-assets.op', import.meta.url));
const wasm = await hashFile(join(bundle, 'op_host_web_bg.wasm'));
const catalogFile = join(bundle, 'assets/i18n/zh-CN.json');
const catalogBytes = await readFile(catalogFile);
const catalog = JSON.parse(catalogBytes);
const keys = Object.keys(catalog).sort();
const fr = JSON.parse(await readFile(join(bundle, 'assets/i18n/fr.json')));
assert.deepEqual(keys, Object.keys(fr).sort(), 'complete runtime locale key set');
assert(keys.length >= 2349);
assert.equal(catalog['leftPanel.tab.components'], '组件');
assert.equal(catalog['leftPanel.tab.libraries'], '组件库');

function observeFirstRail() {
  const byId = id => document.querySelector('[data-op-a11y-id="'+id+'"]');
  const observer = new MutationObserver(() => {
    const c = byId(1013), l = byId(1014);
    const labels = [c?.getAttribute('aria-label'), l?.getAttribute('aria-label')];
    if (!labels.every(Boolean)) return;
    const seen = performance.getEntriesByName(location.origin + '/pkg/assets/i18n/zh-CN.json');
    window.testFirstRail = {labels, at:performance.now(), responseEnd:seen.at(-1)?.responseEnd ?? null};
    observer.disconnect();
  });
  observer.observe(document, {subtree:true, childList:true, attributes:true, attributeFilter:['aria-label']});
}

const report = {wasm, catalog:sha(catalogBytes), catalogKeys:keys.length, lanes:[]};
for (const [lane, override] of [['en-US','en-US'], ['zh-CN','zh-CN'], ['default',null]]) {
  const chinese = override !== 'en-US';
  const expected = chinese ? ['组件','组件库'] : ['Components','Libraries'];
  await withDaemon(bundle, false, base => withChrome(async b => {
    await b.size(1298, 900, 2);
    const gate = await guardNetwork(b, localBoot(base));
    await b.cdp('Network.setCacheDisabled',{cacheDisabled:true});
    await b.cdp('Runtime.enable');
    await b.cdp('Page.addScriptToEvaluateOnNewDocument',{source:`(${observeFirstRail})()`});
    await b.cdp('Page.navigate',{url:base+'/?theme=dark'+(override?'&locale='+override:'')});
    const responses = path => b.events.filter(e => e.method==='Network.responseReceived'
      && e.params.response.url === base + path);
    const one = await until(() => responses('/pkg/op_host_web_bg.wasm')[0], 'real Wasm response', 16000);
    assert.equal(one.params.response.status,200);
    assert.equal(sha(Buffer.from(await (await fetch(base + '/pkg/op_host_web_bg.wasm')).arrayBuffer())),wasm);
    const first = await until(() => b.js('window.testFirstRail'), 'first named editor rail', 18000);
    const catalogPath = '/pkg/assets/i18n/zh-CN.json';
    if (JSON.stringify(first.labels)!==JSON.stringify(expected)) {
      const timing = await b.js(`({search:location.search,resource:performance.getEntriesByName(location.origin+'${catalogPath}').map(e=>e.toJSON())})`);
      const diag = {lane,override,first,timing,catalogResponses:responses(catalogPath).map(e=>({
        status:e.params.response.status,mimeType:e.params.response.mimeType,requestId:e.params.requestId,
      })), catalogRequests:gate.result().delivered.filter(([,origin,path])=>origin===base&&path===catalogPath),
      exceptions:b.events.filter(e=>e.method==='Runtime.exceptionThrown').length};
      await writeFile(join(out,lane+'-failure.json'),JSON.stringify(diag,null,2)+'\n');
      await writeFile(join(out,lane+'-failure.png'),Buffer.from(await b.shot(),'base64'));
    }
    assert.deepEqual(first.labels,expected, 'no first-semantic-frame English fallback on a successful zh-CN load');
    await b.stable();
    const localeResults = responses(catalogPath);
    if (chinese) {
      assert(first.responseEnd > 0 && first.responseEnd <= first.at,'the asset completed before the first localized rail');
      assert.equal(localeResults.length,1,'one initial locale fetch');
      const [{params:{requestId,response}}] = localeResults;
      assert.equal(response.status,200);
      await until(() => b.events.some(e => e.method==='Network.loadingFinished' && e.params.requestId===requestId),
        'actual zh-CN transfer completed');
      const body = await b.cdp('Network.getResponseBody',{requestId});
      assert.equal(sha(Buffer.from(body.body,body.base64Encoded?'base64':'utf8')),report.catalog);
    } else assert.equal(localeResults.length,0,'embedded English makes no catalog request');
    await writeFile(join(out,lane+'.png'),Buffer.from(await b.shot(),'base64'));
    await until(() => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]')).some(e=>e.getAttribute('aria-label')==='Canvas board')`),
      'the signed-out fixture reaches the Layer list');
    const button = await b.js(`document.querySelector('[data-op-a11y-id="1013"]').dataset.opBounds.split(',').map(Number)`);
    await b.click([(button[0]+button[2])/2,(button[1]+button[3])/2]);
    await until(() => b.js(`document.querySelector('[data-op-a11y-id="1013"]').getAttribute('aria-pressed')==='true'`),
      'localized Components tab opens with a real click');
    await until(() => b.js(`Array.from(document.querySelectorAll('[aria-label]')).some(e=>e.getAttribute('aria-label').includes('Button / Primary'))`),
      'same-document component still listed');
    assert.equal(responses(catalogPath).length,localeResults.length,'no duplicate locale fetch during tab action');
    const {delivered} = gate.result();
    assert(delivered.every(([,origin])=>origin===base));
    report.lanes.push({lane,override,first,catalogResponses:localeResults.length,openedComponents:true,outboundDelivered:0});
  }), fixture);
}
await writeFile(join(out,'receipt.json'),JSON.stringify(report,null,2)+'\n');
