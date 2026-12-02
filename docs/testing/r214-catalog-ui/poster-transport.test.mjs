import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';

const source = await readFile(new URL('../../../crates/op-host-web/src/shader_poster_fetch.js', import.meta.url));
const {fetchShaderPoster} = await import('data:text/javascript;base64,' + source.toString('base64'));
const url = 'https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com/goodies/shader-library/images/87e9bb52d3d9d199ddf4.webp';
const stream = (...chunks) => new ReadableStream({
  start(c) {
    chunks.forEach(chunk => c.enqueue(Uint8Array.from(chunk)));
    c.close();
  },
});
const reply = extra => ({ok:true, url, headers:new Headers({'content-type':'image/webp'}),
  body:stream([1,2],[3,4]), ...extra});

test('uses a bounded anonymous no-redirect fetch and returns bytes in order', async t => {
  t.mock.method(globalThis, 'fetch', async (actual, options) => {
    assert.equal(actual, url);
    assert.equal(options.credentials, 'omit');
    assert.equal(options.redirect, 'error');
    assert.equal(options.referrerPolicy, 'no-referrer');
    assert(options.signal instanceof AbortSignal);
    return reply({});
  });
  assert.deepEqual(await fetchShaderPoster(url, 4), Uint8Array.of(1,2,3,4));
});

test('rejects a changed origin or non-WebP response', async t => {
  let response = reply({url:'https://example.com/other.webp'});
  t.mock.method(globalThis, 'fetch', async () => response);
  await assert.rejects(fetchShaderPoster(url, 4), /unavailable/);
  response = reply({headers:new Headers({'content-type':'text/html'})});
  await assert.rejects(fetchShaderPoster(url, 4), /unavailable/);
});

test('untrusted or absent Content-Length cannot bypass the stream cap', async t => {
  let response = reply({headers:new Headers({'content-type':'image/webp', 'content-length':'5'})});
  t.mock.method(globalThis, 'fetch', async () => response);
  await assert.rejects(fetchShaderPoster(url, 4), /unavailable/);
  response = reply({body:stream([1,2,3],[4,5])});
  await assert.rejects(fetchShaderPoster(url, 4), /size cap/);
});
