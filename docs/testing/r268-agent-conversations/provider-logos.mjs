#!/usr/bin/env node
// The first provider surface must remain interactive while its own art loads.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { until, withChrome } from '../../../tools/replay-layer-tree-browser.mjs';
import { get, withDaemon } from '../r60-slides-rail/harness.mjs';
import { guardNetwork, localBoot } from '../r118-model-picker/network.mjs';

const [bundle, out] = process.argv.slice(2);
assert(bundle && out && process.env.OPENPENCIL_REPLAY_DAEMON, 'daemon, package and output required');
const route = '/pkg/assets/provider-logos-v1.txt';
const snapshot = fileURLToPath(new URL('../r82-scale-tool/fixture.op', import.meta.url));
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const fixtureModels = {
  version:2,
  builtin_agents:['openai-compat','anthropic'].map(kind => ({
    id:`r268-${kind}`, preset:'custom', kind, enabled:true, api_key:'local-test-not-a-key',
    display_name:`R268 ${kind}`, model:`r268-test-${kind}`, base_url:'http://127.0.0.1:9/v1',
  })),
  image_gen_profiles:[], active_image_gen_profile_id:null, openverse_oauth:null,
};
const original = await readFile(new URL('../../../crates/op-editor-ui/assets/provider-logos-v1.txt', import.meta.url));
const wasm = await readFile(join(bundle, 'op_host_web_bg.wasm'));
const paths = original.toString().trimEnd().split('\n');
assert.equal(paths.length, 6);
for (const path of paths) assert(!wasm.includes(path), 'path was still embedded');
await mkdir(out, { recursive: true });

await withDaemon(bundle, false, async (base, file) => {
  const authored = await get(base, '/api/mcp/document');
  const disk = await readFile(file);
  await withChrome(async b => {
    await b.size(1298, 1029, 2);
    await b.cdp('Emulation.setEmulatedMedia', { features:[{name:'prefers-color-scheme',value:'dark'}] });
    const gate = await guardNetwork(b, localBoot(base));
    await b.cdp('Page.addScriptToEvaluateOnNewDocument', {source: `
      if (location.origin === ${JSON.stringify(base)}) localStorage.setItem(
        'openpencil-rust-web-settings::anon', '{"version":1,"locale":"en-US"}'
      );
      const packRoute = ${JSON.stringify(route)};
      const originalPaths = ${JSON.stringify(paths)};
      const audit = window.logoAudit = { requests:0, statuses:[], drawn:[], release:null };
      const open = XMLHttpRequest.prototype.open, send = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open = function(method, url) {
        this.providerPack = new URL(url, location.href).pathname === packRoute;
        return open.apply(this, arguments);
      };
      XMLHttpRequest.prototype.send = function(...args) {
        if (!this.providerPack) return send.apply(this, args);
        audit.requests++;
        this.addEventListener('loadend', () => audit.statuses.push(this.status), {once:true});
        audit.release = () => { audit.release = null; send.apply(this, args); return true; };
      };
      let init;
      Object.defineProperty(window, 'CanvasKitInit', {
        configurable:true,
        get:() => init,
        set:fn => { init = async options => {
          const ck = await fn(options);
          const parse = ck.Path.MakeFromSVGString;
          ck.Path.MakeFromSVGString = function(d) {
            const i = originalPaths.indexOf(d);
            if (i >= 0 && !audit.drawn.includes(i)) audit.drawn.push(i);
            return parse.call(this, d);
          };
          return ck;
        }; },
      });
    `});
    const url = base + '/?theme=dark&locale=en-US';
    await b.cdp('Page.navigate', {url});
    const button = (names) => b.js(`[...document.querySelectorAll('button[data-op-a11y-id]')]
      .find(e => ${JSON.stringify(names)}.includes(e.ariaLabel) && e.dataset.opBounds)
      ?.dataset.opBounds.split(',').map(Number) || null`);
    const click = async (label, names) => {
      const [x,y,r,bottom] = await until(() => button(names), label);
      await b.click([(x+r)/2, (y+bottom)/2]);
    };
    const chooser = ['Choose model'];
    await until(() => button(['Sidebar']), 'editor boot');
    assert.equal(await b.js('logoAudit.requests'), 0, 'anonymous startup requested optional artwork');
    const firstPage = await b.js('performance.timeOrigin');
    await b.js(`localStorage.setItem('openpencil-rust-web-credentials::anon',
      ${JSON.stringify(JSON.stringify(fixtureModels))}); true`);
    await b.cdp('Page.navigate', {url});
    await until(() => b.js(`performance.timeOrigin !== ${firstPage}`), 'fresh saved-model page');
    await until(() => button(['Sidebar']), 'editor with saved local model fixtures');
    if (!await button(chooser)) await click('show the floating composer', ['Sidebar']);
    try {
      await until(() => button(chooser), 'editor boot and composer');
    } catch (error) {
      const labels = await b.js(`[...document.querySelectorAll('button[data-op-a11y-id]')].map(e=>e.ariaLabel)`);
      throw new Error(`${error.message} (${labels?.slice(0, 24).join(', ') || 'no canvas controls'})`);
    }
    await click('open the real model chooser', chooser);
    await until(() => b.js(`[...document.querySelectorAll('[role="option"]')]
      .some(e=>e.ariaLabel?.includes('r268-test-openai-compat'))`), 'actual saved model option');
    await until(() => b.js('logoAudit.release !== null'), 'provider picker requested the artwork');
    assert.deepEqual(await b.js('logoAudit.drawn'), []);
    const before = Buffer.from(await b.shot(), 'base64');
    assert(await b.js('logoAudit.release()'));
    const drawn = await until(() => b.js('logoAudit.drawn.length >= 2 ? logoAudit.drawn : null'),
                              'CanvasKit drew provider paths after installation');
    assert(drawn.includes(0) && drawn.includes(1), drawn);
    assert.deepEqual(await b.js('logoAudit.statuses'), [200]);
    assert.equal(await b.js('logoAudit.requests'), 1, 'one loader request for all visible providers');
    const after = Buffer.from(await b.shot(), 'base64');
    assert.notEqual(digest(before), digest(after));
    assert.deepEqual(Buffer.from(await (await fetch(base + route)).arrayBuffer()), original);
    assert.deepEqual((await get(base, '/api/mcp/document')).document, authored.document);
    assert.deepEqual(await readFile(file), disk);
    assert(!gate.result().delivered.some(req => req[1] !== base || req[2].startsWith('/api/ai/')));
    await writeFile(join(out, 'providers-loaded.png'), after);
    await writeFile(join(out, 'provider-logos.json'), JSON.stringify({
      editorSha256:digest(wasm), rawPackBytes:original.length, packSha256:digest(original),
      requests:1, startupRequests:0, loadStatus:200, sourcePathOrdinals:drawn,
      noDesignWrite:true,
    }, null, 2) + '\n');
  });
}, snapshot);
console.log('Provider artwork remained out of startup and painted the original SVG paths on demand');
