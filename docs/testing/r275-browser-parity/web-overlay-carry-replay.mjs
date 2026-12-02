// Real Chrome carry harness. A minimal host drives only the Rust-to-JS view messages.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {join, resolve} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {guardNetwork} from '../r118-model-picker/network.mjs';
import {sha} from '../r137-linear-box/model.mjs';
import {withSite} from './session-fixture-runner.mjs';

const [output, path = 'crates/op-host-web/src/live_browser_overlay.js'] = process.argv.slice(2);
assert(output, 'Usage: node web-overlay-carry-replay.mjs OUT [OVERLAY_JS]');
const out = resolve(output);
await mkdir(out, {recursive: true});
const moduleBytes = await readFile(path);
const report = {scope: 'DOM overlay contract only, not the application host', module: sha(moduleBytes), lanes: {}};
const selection = '[data-op-live-browser] iframe';
const allowedSite = new Set(['/index.html', '/detail.html', '/receipt.html', '/pulse', '/favicon.ico']);
const html = `<!doctype html><meta charset=utf-8><title>Overlay contract</title>
<style>body{margin:0;overflow:hidden}canvas{width:100vw;height:100vh;background:#e9eef2}</style>
<canvas id="op" tabindex="-1"></canvas><script type="module" src="/setup.js"></script>`;
const setup = `
import {createLiveBrowserOverlay as create, syncLiveBrowserOverlay as sync} from '/overlay.js';
const overlay = create(document.getElementById('op'), () => '', null);
const rect = {left: 72, top: 148, width: Math.min(680, innerWidth - 144), height: 476};
const view = {
  key: 'overlay-contract:0:browser', url: null, configured: true, authored: true, authorable: true,
  device: [390,844], pageZoom: 1, rect, clip: rect, toolbarTopLimit: 52,
  documentWidth: rect.width, documentHeight: rect.height,
  logicalWidth: innerWidth, logicalHeight: innerHeight, presentationRequested: false,
};
globalThis.contract = (url, command) => sync(overlay, JSON.stringify({
  view: {...view, url, presentationRequested: command === 'present'},
  sidebarAllowed: true, sidebarRequest: command === 'sidebar' ? 'show' : null, covered: false,
}));
`;
const content = new Map([
  ['/', ['text/html', html]],
  ['/setup.js', ['text/javascript', setup]],
  ['/overlay.js', ['text/javascript', moduleBytes]],
]);
const host = createServer((req, res) => {
  const served = req.method === 'GET' && content.get(req.url);
  if (!served) return res.writeHead(404).end();
  res.writeHead(200, {'Content-Type': served[0], 'Cache-Control': 'no-store'}).end(served[1]);
});
host.listen(0, '127.0.0.1');
await once(host, 'listening');
const base = 'http://127.0.0.1:' + host.address().port;

try {
  for (const [name, size] of [['wide', [1298, 900, 2]], ['narrow', [760, 760, 2]]]) {
    report.lanes[name] = await withSite((origin, events, mount) => withChrome(async b => {
      await guardNetwork(b, (u, m) => m === 'GET' &&
        (u.origin === base && (content.has(u.pathname) || u.pathname === '/favicon.ico') ||
        u.origin === origin && allowedSite.has(u.pathname)));
      await b.size(...size);
      await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
      await b.cdp('Page.navigate', {url: base});
      await until(() => b.js('typeof contract === "function"'), 'loaded overlay module', 10000);
      const url = origin + '/index.html';
      const sync = (step = '') => b.js(`contract(${JSON.stringify(url)}, ${JSON.stringify(step)})`);
      const frames = node => [node.frame, ...(node.childFrames ?? []).flatMap(frames)];
      const attached = new Map();
      const inside = async expression => {
        // Credentialless sandboxed frames can be out-of-process. Test the
        // owned site's DOM via its own debug target, never via the app origin.
        const {targetInfos} = await b.cdp('Target.getTargets');
        const guest = targetInfos.find(t => t.type === 'iframe' && t.url.startsWith(origin + '/'));
        if (guest) {
          try {
            if (!attached.has(guest.targetId)) {
              const {sessionId} = await b.cdp('Target.attachToTarget', {targetId:guest.targetId, flatten:true});
              attached.set(guest.targetId, sessionId);
            }
            const result = await b.cdp('Runtime.evaluate', {
              expression, returnByValue:true,
            }, attached.get(guest.targetId));
            return result.result.value ?? null;
          } catch (error) {
            if (!/Session with given id not found|No target with given id/i.test(error.message)) throw error;
            attached.delete(guest.targetId);
            return null;
          }
        }
        const {frameTree} = await b.cdp('Page.getFrameTree');
        const match = frames(frameTree).find(f => f.url.startsWith(origin + '/'));
        if (!match) return null;
        const {executionContextId} = await b.cdp('Page.createIsolatedWorld', {
          frameId: match.id, worldName: 'op-fixture-observer',
        });
        const result = await b.cdp('Runtime.evaluate', {
          contextId: executionContextId, expression, returnByValue: true,
        });
        return result.result.value ?? null;
      };
      const box = selector => b.js(`document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect().toJSON()`);
      const center = r => [r.x + r.width / 2, r.y + r.height / 2];
      const click = async selector => b.click(center(await until(() => box(selector), selector)));
      const clickLabel = async label => {
        const rect = await until(() => b.js(`[...document.querySelectorAll('[data-op-live-browser] button')]
          .find(e=>e.textContent===${JSON.stringify(label)})?.getBoundingClientRect().toJSON()`), label);
        await b.click(center(rect));
      };
      const clickSite = async selector => {
        const {x, y, viewport} = await until(() => inside(`(() => {
          const r = document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect();
          return r ? {x:r.x+r.width/2,y:r.y+r.height/2,viewport:[innerWidth,innerHeight]} : null;
        })()`), selector);
        const r = await box(selection);
        await b.click([r.x + x * r.width / viewport[0], r.y + y * r.height / viewport[1]]);
      };
      const wheel = async deltaY => {
        const [x, y] = center(await box(selection));
        await b.cdp('Input.dispatchMouseEvent', {type:'mouseWheel', x, y, deltaX:0, deltaY});
      };
      const page = () => inside(`(() => {
        const mount = document.querySelector('#mount')?.textContent;
        return mount ? {
          mount, path:location.pathname, draft:document.querySelector('[name=draft]').value,
          count:Number(document.querySelector('#count').value), scroll:scrollY, viewport:[innerWidth,innerHeight],
        } : null;
      })()`);
      const photo = async stage => {
        await b.stable();
        const bytes = Buffer.from(await b.shot(), 'base64');
        await writeFile(join(out, name + '-' + stage + '.png'), bytes);
        return sha(bytes);
      };
      const frameStayed = () => b.js(`(() => {
        const f=document.querySelector(${JSON.stringify(selection)});
        return f===window.fixtureFrame && f.credentialless && f.contentDocument===null &&
          f.getAttribute('sandbox')==='allow-scripts allow-forms';
      })()`);

      await sync();
      assert.equal((await events()).loads, 0);
      await click('[data-browser-activate]');
      await mount('/index.html', 1);
      await until(() => page(), 'first live iframe document');
      await b.js(`window.fixtureFrame=document.querySelector(${JSON.stringify(selection)})`);
      await clickSite('a[href="/detail.html"]');
      const detail = await mount('/detail.html', 2);
      await until(async () => (await page())?.mount === detail.mount, 'second live iframe document');
      for (const count of [1, 2]) {
        await clickSite('#increment');
        await until(async () => (await page())?.count === count, `fixture count ${count}`);
        await b.stable();
      }
      await clickSite('input[name=draft]');
      await b.cdp('Input.insertText', {text:'R275-no-reload'});
      await until(async () => (await page())?.draft === 'R275-no-reload', 'typed draft');
      await wheel(450);
      const before = await until(async () => {
        const value = await page();
        return value?.scroll > 100 && value;
      }, 'scrolled form inside Browser');
      assert.equal(before.draft, 'R275-no-reload');
      assert.equal(before.count, 2);
      assert.deepEqual(before.viewport, [390,844]);
      const canvas = await photo('canvas');
      await clickLabel('Exit to design');
      await sync('sidebar');
      const sidebarAddress = '[aria-label="Browser sidebar address"]';
      assert(await box(sidebarAddress));
      const toolbarPath = await b.js(`new URL(document.querySelector(${JSON.stringify(sidebarAddress)}).value).pathname`);
      assert(await frameStayed());
      assert.deepEqual(await page(), before);
      assert.equal((await events()).loads, 2);
      const sidebar = await photo('sidebar');
      await clickLabel('Close sidebar');
      assert.equal(await b.js('document.activeElement.id'), 'op');
      await sync('present');
      assert(await b.js('document.querySelector("[data-op-live-browser]").matches(":modal")'));
      assert(await frameStayed());
      assert.deepEqual(await page(), before);
      assert.equal((await events()).loads, 2);
      const present = await photo('present');
      await wheel(-900);
      await until(async () => (await page())?.scroll === 0, 'return to the live form');
      await clickSite('button:not([type])');
      const receipt = await mount('/receipt.html', 3);
      assert.deepEqual(receipt.receipt, {source: detail.mount, count: 2});
      assert.match(await until(() => inside("document.querySelector('main p')?.textContent"), 'draft receipt'),
        /R275-no-reload · Count: 2/);
      await clickLabel('Exit to design');
      assert.equal(await b.js('document.activeElement.id'), 'op');
      return {size, retained: before, toolbarPath, loadsThroughPresentation: 2,
        receipt:receipt.receipt, screenshots:{canvas,sidebar,present}};
    }));
    console.log('PASS Chrome overlay carry', name);
  }
  await writeFile(join(out, 'receipt.json'), JSON.stringify(report, null, 2) + '\n');
} finally {
  const closed = once(host, 'close');
  host.close();
  await closed;
}
