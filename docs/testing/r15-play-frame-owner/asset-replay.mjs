#!/usr/bin/env node
// Separately exercise async load/install wakes, not in the paired timing data.
import assert from 'node:assert/strict';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { openChrome, waitFor } from '../r11-render-performance/cdp.mjs';

const [url, dest] = process.argv.slice(2);
const origin = new URL(url);
assert(origin.protocol === 'http:' && origin.hostname === '127.0.0.1');
const output = resolve(dest);
await mkdir(output, { recursive: true });
const executable = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const browser = await openChrome(executable, output);
const cdp = (method, args) => browser.call(method, args);
const save = (path, payload) => writeFile(join(output, path), JSON.stringify(payload, null, 2) + '\n');
async function evaluate(expression) {
  const ret = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (ret.exceptionDetails) throw new Error(ret.exceptionDetails.exception?.description ?? ret.exceptionDetails.text);
  return ret.result.value;
}
async function picture(name, rgb) {
  const { data } = await cdp('Page.captureScreenshot', { format: 'png', fromSurface: true });
  await writeFile(join(output, name + '.png'), Buffer.from(data, 'base64'));
  return rgb ? evaluate(`r15.bounds(${JSON.stringify(data)}, ${JSON.stringify(rgb)})`) : null;
}
async function click(x, y) {
  await cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, button: 'none', buttons: 0 });
  await cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', buttons: 1, clickCount: 1 });
  await cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', buttons: 0, clickCount: 1 });
}
const start = label => evaluate(`r15.start(${JSON.stringify(label)}, false)`);
const stop = () => evaluate('r15.stop()');

try {
  await cdp('Page.enable');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1298, height: 1029, deviceScaleFactor: 2, mobile: false });
  await cdp('Page.addScriptToEvaluateOnNewDocument', { source: await readFile(new URL('./asset-probe.js', import.meta.url), 'utf8') });
  const nav = await cdp('Page.navigate', { url: origin.origin + '/?theme=dark&locale=en-US' });
  assert(!nav.errorText, nav.errorText);
  await waitFor(() => evaluate('window.r11?.ready'), 'CanvasKit did not mount', 50000);
  await waitFor(() => evaluate('r15Assets.gate().pending'), 'the bundled CJK font was not requested');
  await evaluate('r11.load("routed")');
  await sleep(900);
  await start('font pending, rest');
  await sleep(330);
  const quiet = await stop();
  assert.equal(quiet.submits.length, 0, 'did not wait for idle before the delayed font response');
  await start('font completion without editor input');
  await evaluate('r15Assets.releaseFont()');
  await waitFor(() => evaluate('r15Assets.gate().done'), 'font response did not complete');
  await sleep(390);
  const font = { gate: await evaluate('r15Assets.gate()'), quiet, response: await stop() };
  await save('font.json', font);
  assert(font.gate.status === 200 && font.response.submits.some(f => f.begin >= font.gate.readyAt));
  assert(!font.response.events.length);
  await picture('after-font');

  const media = await evaluate('r15Assets.createMedia()');
  assert(media.videoBytes > 300);
  await start('file/drop install and bounded image decode');
  await evaluate('r15Assets.loadMedia()');
  await sleep(570);
  const didLoad = await stop();
  const pixels = await picture('image-installed', [13, 204, 116]);
  await save('io-image.json', { trace: didLoad, pixels, media });
  assert(didLoad.submits.length > 0 && pixels?.[4] > 4000);

  await start('enter media preview');
  await click(1264, 26);
  await waitFor(() => evaluate('r15.state().controls.includes("Exit preview")'), 'media Play did not open');
  await waitFor(() => evaluate('r15Assets.video()?.readyState >= 2 && !r15Assets.video()?.paused'), 'actual video did not start');
  await sleep(540);
  const entered = await stop();
  await start('static Play with independently decoding DOM video');
  const first = await evaluate('r15Assets.video()');
  await sleep(360);
  const last = await evaluate('r15Assets.video()');
  const active = await stop();
  await picture('video-play');
  await start('exit media preview');
  await click(26, 1003);
  await waitFor(() => evaluate('!r15.state().controls.includes("Exit preview") && !r15Assets.video()'), 'video DOM was retained on close');
  await sleep(330);
  const closed = await stop();
  await save('video.json', { entered, active, closed, first, last, removed: !await evaluate('r15Assets.video()') });
  assert(first && last && last.decoded > first.decoded, 'no new decoded video frames');
  assert.equal(active.submits.length, 0, 'static media Play was driving independent CanvasKit frames');
  console.log('Delayed font woke an idle canvas, I/O+image decoded visible pixels, and DOM video advanced without repainting a static stage.');
} finally {
  await Promise.race([browser.close(), sleep(3500)]);
}
process.exit(0);
