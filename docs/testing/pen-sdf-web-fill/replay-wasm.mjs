// Run the interactive wasm-bindgen fixture in the repository's disposable Chrome.
import assert from 'node:assert/strict';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';

const fixture = new URL(process.argv[2]);
const testName = process.argv[3] ?? 'pen_generated_fill_editor_painter_on_canvas_kit';
assert.match(testName, /^pen_[a-z_]+$/);
assert.equal(fixture.hostname, '127.0.0.1', 'use the local wasm-bindgen test origin');
assert.equal(fixture.protocol, 'http:');
assert.ok(fixture.port && !fixture.username && !fixture.password);

await withChrome(async ({cdp, js}) => {
  await cdp('Network.setBlockedURLs', {urls: ['https://*']});
  await cdp('Page.navigate', {url: fixture.href});
  let output = '';
  try {
    await until(async () => {
      output = await js("document.querySelector('#output')?.textContent || ''");
      return /test result: (?:ok|FAILED)/.test(output);
    }, 'Wasm browser test result', 25_000);
  } finally {
    console.log(output);
  }
  assert.match(output, new RegExp(`test .*${testName}.* ok`));
  assert.match(output, /test result: ok\. 1 passed; 0 failed/);
  const renderer = await js(`(() => {
    const gl = document.createElement('canvas').getContext('webgl2');
    const ext = gl?.getExtension('WEBGL_debug_renderer_info');
    return ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : '';
  })()`);
  console.log(JSON.stringify({browser: await js('navigator.userAgent'), renderer}));
});
