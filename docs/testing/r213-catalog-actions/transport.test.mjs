import assert from 'node:assert/strict';
import test from 'node:test';

import {
  fetchShaderCatalogAsset,
  mintShaderClipboardScope,
  writeShaderCatalogFill,
} from '../../../crates/op-host-web/src/shader_source_authoring.js';

const app = 'https://app.pen.dev/goodies/shader-library';
const source = app + '/assets/ascii-echo.glsl';
const example = app + '/examples/ascii-echo.pen.json';

test('browser catalogue reads bounded text from the exact resource class without credentials', async (t) => {
  const requests = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    requests.push({ url, init });
    return new Response(url === source ? 'synthetic glsl' : '[]');
  });
  assert.equal(await fetchShaderCatalogAsset(source, 128), 'synthetic glsl');
  assert.equal(await fetchShaderCatalogAsset(example, 128), '[]');
  assert.deepEqual(requests.map(({ url }) => url), [source, example]);
  for (const {init} of requests) {
    assert.equal(init.method, 'GET');
    assert.equal(init.credentials, 'omit');
    assert.equal(init.redirect, 'error');
    assert.equal(init.referrerPolicy, 'no-referrer');
    assert.equal(init.headers, undefined);
    assert.ok(init.signal instanceof AbortSignal);
  }
  for (const url of [
    source + '?tracking=1', source + '#variant', source + '\n',
    app + '/assets/../x.glsl', app + '/examples/wrong.glsl',
    app + '/assets/%2Ffoo.glsl', 'https://example.invalid/assets/ascii-echo.glsl',
    'https://user@app.pen.dev/goodies/shader-library/assets/ascii-echo.glsl',
  ]) {
    await assert.rejects(fetchShaderCatalogAsset(url, 128), /Invalid Shader catalogue asset/);
  }
  assert.equal(requests.length, 2, 'rejected paths never reached fetch');
  await assert.rejects(fetchShaderCatalogAsset(source, 2), /resource is too large/);
});

test('clipboard writes one HTML-only item synchronously and does not fake success', async () => {
  const stash = new Map();
  const install = (name, value) => {
    stash.set(name, Object.getOwnPropertyDescriptor(globalThis, name));
    Object.defineProperty(globalThis, name, {configurable: true, value});
  };
  const activation = {isActive: true};
  const writes = [];
  const fake = {
    userActivation: activation,
    clipboard: {
      write(items) { writes.push(items); return Promise.resolve(); },
      writeText() { assert.fail('plain text is not a property clipboard'); },
    },
  };
  try {
    install('isSecureContext', true);
    install('navigator', fake);
    install('ClipboardItem', class ClipboardItem {
      constructor(types) { this.types = types; }
    });
    assert.match(mintShaderClipboardScope(), /^[a-f0-9]{32}$/);
    const property = Buffer.from(JSON.stringify({
      fills: {
        type: 'shader', enabled: true, url: 'file:///scratch/shaders/ascii-echo.glsl',
        uniforms: {u_rows: 68.08, u_paper: '#004a25ff', u_ink: '#57f7ffff'},
      },
    })).toString('base64');
    const html = `<span data-pen-property-clipboard="${property}"></span>`;
    const write = writeShaderCatalogFill(html);
    assert.equal(writes.length, 1, 'Clipboard.write was called before the promise resolved');
    await write;
    assert.equal(writes[0].length, 1);
    const formats = writes[0][0].types;
    assert.deepEqual(Object.keys(formats), ['text/html']);
    assert.equal(formats['text/html'].type, 'text/html');
    assert.equal(await formats['text/html'].text(), html);

    activation.isActive = false;
    assert.throws(() => writeShaderCatalogFill(html), /active trusted gesture/);
    assert.equal(writes.length, 1);
    activation.isActive = true;
    fake.clipboard.write = () => Promise.reject(new Error('host declined'));
    await assert.rejects(writeShaderCatalogFill(html), /host declined/);
  } finally {
    for (const [name, descriptor] of stash) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor);
      else delete globalThis[name];
    }
  }
});
