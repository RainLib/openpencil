// Exercise the built-in Web sidebar in disposable browser and daemon profiles.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdir, readFile, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [output, pkg, daemon, mode = 'candidate'] = process.argv.slice(2);
assert(output && pkg && daemon && ['before', 'candidate'].includes(mode),
  'Usage: node web-sidebar-replay.mjs OUT PKG WEB_SERVER [before|candidate]');
const out = resolve(output);
const bundle = await realpath(pkg);
process.env.OPENPENCIL_REPLAY_DAEMON = await realpath(daemon);
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out, {recursive: true});
const wasm = await hashFile(join(bundle, 'op_host_web_bg.wasm'));
const report = {mode, wasm, lanes: {}};
const root = '[data-op-live-browser]';
const toolbar = '[aria-label="Browser sidebar controls"]';
const address = 'input[aria-label="Browser sidebar address"]';
const paths = new Set(['/index.html', '/detail.html', '/pulse', '/favicon.ico']);

async function withSite(run) {
  const file = fileURLToPath(new URL('session-fixture.py', import.meta.url));
  const child = spawn('python3', ['-B', file], {stdio: ['ignore', 'pipe', 'inherit']});
  const ended = once(child, 'exit');
  const lines = createInterface({input: child.stdout});
  try {
    const [start] = await once(lines, 'line', {signal: AbortSignal.timeout(7000)});
    const origin = new URL(start).origin;
    const events = async () => {
      const response = await fetch(origin + '/events', {cache: 'no-store'});
      assert(response.ok);
      return response.json();
    };
    const mount = async (path, n) => until(async () => {
      const state = await events();
      const last = state.events.filter(e => e.event === 'load').at(-1);
      return state.loads === n && last?.path === path && last;
    }, `fixture load ${n} from ${path}`, 10000);
    return await run(origin, events, mount);
  } finally {
    lines.close();
    child.kill('SIGTERM');
    await ended;
  }
}

for (const [name, view] of [['wide', [1298, 900, 2]], ['narrow', [760, 760, 2]]]) {
  report.lanes[name] = await withSite((origin, events, mount) =>
    withDaemon(bundle, false, (base, file) => withChrome(async b => {
      const delivered = localBoot(base);
      await guardNetwork(b, (u, m) => delivered(u, m) ||
        m === 'GET' && u.origin === origin && paths.has(u.pathname));
      await b.size(...view);
      await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
      await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
      const wasmUrl = base + '/pkg/op_host_web_bg.wasm';
      await until(() => b.events.some(e => e.method === 'Network.responseReceived' &&
        e.params.response.url === wasmUrl && e.params.response.status === 200), 'served candidate Wasm', 15000);
      assert.equal(sha(Buffer.from(await (await fetch(wasmUrl)).arrayBuffer())), wasm);
      const fileBefore = sha(await readFile(file));
      const docBefore = (await get(base, '/api/mcp/document')).document;
      const geometry = async (selector, label) => b.js(`(() => {
        const nodes = document.querySelectorAll(${JSON.stringify(selector)});
        for (const e of nodes) {
          if (e.disabled || (${JSON.stringify(label ?? null)} !== null &&
              e.textContent.trim() !== ${JSON.stringify(label ?? '')})) continue;
          const rect = e.dataset.opBounds?.split(',').map(Number);
          const r = rect?.length === 4 ? {left:rect[0],top:rect[1],right:rect[2],bottom:rect[3]} :
            e.getBoundingClientRect().toJSON();
          if (r.right <= r.left || r.bottom <= r.top || r.right > innerWidth || r.bottom > innerHeight) continue;
          return r;
        }
        return null;
      })()`);
      const click = async (selector, label) => {
        const r = await until(() => geometry(selector, label), label ?? selector, 10000);
        await b.click([(r.left + r.right) / 2, (r.top + r.bottom) / 2]);
      };
      const command = label => click(toolbar + ' button', label);
      const clickGlobe = () => click('[data-op-a11y-id="1024"]');
      const enter = async url => {
        await click(address);
        const mod = await b.js('navigator.platform.includes("Mac") ? 4 : 2');
        await b.cdp('Input.dispatchKeyEvent', {
          type: 'rawKeyDown', key: 'a', code: 'KeyA', modifiers: mod,
          windowsVirtualKeyCode: 65, commands: ['SelectAll'],
        });
        await b.cdp('Input.dispatchKeyEvent', {
          type: 'keyUp', key: 'a', code: 'KeyA', modifiers: mod, windowsVirtualKeyCode: 65,
        });
        await b.cdp('Input.insertText', {text: url});
        assert.equal(await b.js(`document.querySelector(${JSON.stringify(address)}).value`), url);
        await command('Go');
      };
      const shot = async label => {
        await b.stable();
        const data = Buffer.from(await b.shot(), 'base64');
        await writeFile(join(out, name + '-' + label + '.png'), data);
        return sha(data);
      };
      const selected = async () => (await get(base, '/api/mcp/selection')).selectedIds ?? [];
      assert.deepEqual(await selected(), []);
      if (mode === 'before') {
        await until(() => geometry('[data-op-a11y-id="3010"]'), 'mounted editor chrome', 10000);
        const globe = await geometry('[data-op-a11y-id="1024"]');
        assert.equal(globe, null, 'baseline does not expose an independent globe');
        assert.equal(await geometry(address), null);
        assert.equal((await events()).loads, 0);
        return {view, independentSidebar: false, editor: await shot('before')};
      }
      await clickGlobe();
      await until(() => geometry(address), 'independent sidebar address');
      assert.equal((await events()).loads, 0, 'opening a blank sidebar does not start a page load');
      const empty = await shot('sidebar-empty');
      await enter(origin + '/index.html');
      const first = await mount('/index.html', 1);
      await until(() => geometry(root + ' iframe'), 'live isolated page');
      assert(await b.js(`(() => {
        const frame=document.querySelector(${JSON.stringify(root + ' iframe')});
        return frame.credentialless && frame.getAttribute('sandbox') === 'allow-scripts allow-forms'
          && frame.contentDocument === null;
      })()`));
      const pane = await geometry(root + ' iframe');
      const loaded = await shot('sidebar-loaded');
      await enter(origin + '/detail.html');
      const second = await mount('/detail.html', 2);
      await command('Back');
      await mount('/index.html', 3);
      await command('Forward');
      await mount('/detail.html', 4);
      await command('Reload');
      await mount('/detail.html', 5);
      await command('Close sidebar');
      await until(async () => !(await geometry(address)), 'closed sidebar');
      assert.equal(await b.js('document.activeElement?.id'), 'op');
      assert.deepEqual(await selected(), []);
      assert.deepEqual((await get(base, '/api/mcp/document')).document, docBefore);
      assert.equal(sha(await readFile(file)), fileBefore);
      return {view, pane, empty, loaded, mounts: [first.mount, second.mount], loads: 5};
    })));
  console.log('PASS Web Browser sidebar', mode, name);
}
await writeFile(join(out, 'receipt.json'), JSON.stringify(report, null, 2) + '\n');
