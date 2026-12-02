// Two real browser identities on the actual opt-in review service.
import assert from 'node:assert/strict';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join} from 'node:path';
import {until, withChrome} from '../../replay-layer-tree-browser.mjs';
import {guardNetwork} from '../../../docs/testing/r118-model-picker/network.mjs';
import {checkoutSnapshot, withSnapshotDaemon} from './verify-thread-api.mjs';

const [binary, output] = process.argv.slice(2);
assert(binary && output, 'Usage: node verify-browser.mjs DAEMON OUTPUT');
await mkdir(output, {recursive: true});
const captures = [];

const point = ({x, y, width, height}, u = 0.5, v = 0.5) => [x + u * width, y + v * height];
const rectArray = ({x, y, width, height}) => [x, y, width, height];
const finish = browser => browser.stable();

function page(browser) {
  const query = selector => `document.querySelector(${JSON.stringify(selector)})`;
  const facts = selector => browser.js(`(() => {
    const element = ${query(selector)};
    if (!element) return null;
    const {x,y,width,height} = element.getBoundingClientRect();
    return {x,y,width,height,visible: !element.closest('[hidden]') && width > 0 && height > 0,
      text:element.textContent, label:element.getAttribute('aria-label')};
  })()`);
  const see = selector => until(async () => {
    const value = await facts(selector);
    return value?.visible && value;
  }, 'visible ' + selector, 12000);
  const hide = selector => until(async () => !(await facts(selector))?.visible, 'hidden ' + selector);
  const has = (selector, text) => until(async () => (await facts(selector))?.text.includes(text), selector + ' includes ' + text);
  const click = async selector => browser.click(point(await see(selector)));
  const type = string => browser.cdp('Input.insertText', {text: string});
  const key = (value, code = value, modifiers = 0) => browser.key(value, code, modifiers);
  const raster = () => see('#preview');
  const navigate = url => browser.cdp('Page.navigate', {url});
  const waitImage = () => until(() => browser.js(`(()=>{
    const image = document.querySelector('#preview');
    return image && !image.hidden && image.complete && image.naturalWidth > 0;
  })()`), 'loaded authenticated image', 12000);
  return {facts, see, hide, has, click, type, key, raster, navigate, waitImage};
}

async function boot(browser, origin, token, [w, h]) {
  const guard = await guardNetwork(browser, (url, method) => url.origin === origin && (
    method === 'GET' && ['/api/auth/status', '/favicon.ico'].includes(url.pathname)
    || /^(?:\/api)?\/review(?:\/|$)/.test(url.pathname)
  ));
  await browser.cdp('Log.enable');
  await browser.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  await browser.size(w, h, 2);
  await browser.cdp('Network.setCookie', {url: origin, name: 'op_hub_session', value: token, path: '/', sameSite: 'Strict'});
  return guard;
}

async function screenshot(browser, name) {
  await finish(browser);
  await writeFile(join(output, name + '.png'), Buffer.from(await browser.shot(), 'base64'));
}

async function expectsHttp(browser, since, suffix, status) {
  const event = await until(() => browser.events.slice(since).find(e => e.method === 'Network.responseReceived'
    && new URL(e.params.response.url).pathname.endsWith(suffix)), suffix + ' HTTP receipt', 12000);
  assert.equal(event.params.response.status, status, suffix);
}

async function cursorWheel(browser, [x, y], deltaY) {
  await browser.cdp('Input.dispatchMouseEvent', {type: 'mouseWheel', x, y, deltaX: 0, deltaY, modifiers: 0});
  await finish(browser);
}

async function interactions(b, ui, prefix, w, h) {
  const rail = rectArray(await ui.see('.tool-group'));
  const more = rectArray(await ui.see('#more-button'));
  const dock = rectArray(await ui.see('#comments-dock'));
  const railX = w === 1280 ? 394 : getCompactX(await ui.see('#context'));
  assert.deepEqual(rail, [railX, (h - 208) / 2, 36, 164]);
  assert.deepEqual(more, [railX, rail[1] + 172, 36, 36]);
  assert.deepEqual(dock, [w - 288, 56, 280, h - 64]);
  await ui.has('#comments-empty-title', 'No comments yet');
  await screenshot(b, prefix + '-review');

  const original = await ui.raster();
  const pixel = point(original, 0.47, 0.45);
  await cursorWheel(b, pixel, -96);
  const zoomed = await ui.raster();
  assert(zoomed.width > original.width, 'real wheel zooms the captured raster');
  const zoomError = point(zoomed, 0.47, 0.45).map((value, axis) => Math.abs(value - pixel[axis]));
  assert(Math.max(...zoomError) < 1.1, `cursor anchor moved ${zoomError} CSS px`);

  await ui.key('h', 'KeyH');
  await until(() => b.js(`document.querySelector('#viewport').dataset.tool === 'hand'`), 'Hand tool');
  const start = [railX + 62, h / 2];
  await b.drag(start, [start[0] + 25, start[1] + 32]);
  const panned = await ui.raster();
  const pan = [panned.x - zoomed.x, panned.y - zoomed.y];
  assert(Math.abs(pan[0] - 25) < 0.8 && Math.abs(pan[1] - 32) < 0.8, `real drag pan ${pan}`);
  await ui.key('0', 'Digit0');
  await until(async () => Math.abs((await ui.raster()).width - original.width) < 0.25, 'fit resets camera');

  await ui.click('#variables-button');
  await ui.see('#variables-panel');
  await ui.has('#variables-list', 'review-surface');
  await ui.has('#variables-list', '#e2eee3');
  await ui.key('Escape');
  await ui.hide('#variables-panel');
  await ui.key('f', 'KeyF');
  await ui.see('#layer-query');
  await ui.type('Private hidden review memo');
  await ui.see('#find-empty');
  // Chromium's headless KeyA does not run macOS's platform editing command
  // automatically in every build. Dispatch the actual edit command.
  await b.cdp('Input.dispatchKeyEvent', {type: 'rawKeyDown', key: 'a', code: 'KeyA',
    windowsVirtualKeyCode: 65, commands: ['selectAll']});
  await b.cdp('Input.dispatchKeyEvent', {type: 'keyUp', key: 'a', code: 'KeyA', windowsVirtualKeyCode: 65});
  assert.equal(await b.js(`document.querySelector('#layer-query').selectionStart`), 0);
  assert.equal(await b.js(`document.querySelector('#layer-query').selectionEnd`), 'Private hidden review memo'.length);
  await ui.type('Checkout amount');
  await ui.has('#layer-results', 'Checkout amount');
  await ui.key('Enter');
  await ui.has('#selected-layer', 'Checkout amount');
  await ui.see('#layer-highlight');
  await screenshot(b, prefix + '-find');
  await ui.key('0', 'Digit0');
  return {rail, more, dock, zoomError, pan};
}

function getCompactX(context) { return context.x + context.width + 8; }

async function replay(lab, owner, viewer, viewport) {
  const {origin, request, tokens} = lab;
  const [w,h] = viewport;
  const prefix = String(w);
  const [og, vg] = await Promise.all([boot(owner, origin, tokens.Owner, viewport), boot(viewer, origin, tokens.Viewer, viewport)]);
  const o = page(owner), v = page(viewer);
  await request('Owner', '/api/mcp/document', await checkoutSnapshot());
  const live = async () => (await request('Owner', '/api/mcp/document')).text();
  const draft = await live();
  await o.navigate(origin + '/review');
  await o.click('#viewer');
  await o.type('Viewer');
  const publishStart = owner.events.length;
  await o.click('#publish-form button[type=submit]');
  await expectsHttp(owner, publishStart, '/api/review', 201);
  await o.see('#published-link');
  const link = await owner.js(`document.querySelector('#published-link').href`);
  const api = '/api' + new URL(link).pathname;
  await o.click('#published-link');
  await v.navigate(link);
  await Promise.all([o.waitImage(), v.waitImage()]);
  await v.has('#role', 'Read-only');
  await v.hide('#manage');
  await v.hide('#download');
  const metrics = await interactions(viewer, v, prefix, w, h);

  await v.key('c', 'KeyC');
  await until(() => viewer.js(`document.querySelector('#viewport').dataset.tool === 'comment'`), 'Comment tool');
  const image = await v.raster();
  await viewer.click([point(image)[0], image.y - 17]);
  await v.hide('#comment-form');
  const target = point(image, 0.3, 0.60);
  await viewer.click(target);
  await v.see('#draft-pin');
  await v.see('#comment');
  await v.type('Should not publish');
  await v.key('Escape');
  await v.hide('#comment-form');
  await v.hide('#draft-pin');
  const view = async () => (await request('Viewer', api)).json();
  assert.equal((await view()).comments.length, 0);

  await viewer.click(target);
  await v.see('#comment');
  await v.type('Please check the payment total.');
  const postedAt = viewer.events.length;
  await v.click('#comment-form button[type=submit]');
  await expectsHttp(viewer, postedAt, '/comment', 201);
  const posted = (await view()).comments[0];
  assert.equal(posted.version, 1);
  assert(Math.abs(posted.anchor.x - 0.3) < 0.005 && Math.abs(posted.anchor.y - 0.60) < 0.005);
  const pin = '#pins button';
  await v.see(pin);
  await cursorWheel(viewer, target, -68);
  const pinCenter = point(await v.see(pin));
  const projected = point(await v.raster(), posted.anchor.x, posted.anchor.y);
  const pinError = pinCenter.map((at, i) => Math.abs(at - projected[i]));
  assert(Math.max(...pinError) < 1.1, `pin drift ${pinError}`);
  await v.click('#toggle-markers');
  await v.hide(pin);
  await v.see('#comments button');
  await v.click('#toggle-markers');
  await v.click(pin);
  await v.has('#thread-root', posted.text);
  await v.hide('#resolve');
  await v.click('#thread-back');
  await v.click('#comments button');
  await v.click('#reply');
  await v.type('The amount needs a stronger label.');
  const replyAt = viewer.events.length;
  await v.click('#reply-form button[type=submit]');
  await expectsHttp(viewer, replyAt, '/reply', 201);
  await v.has('#replies', 'The amount needs a stronger label.');
  await screenshot(viewer, prefix + '-thread');

  await o.click('#refresh');
  await o.click('#comments button');
  await o.has('#replies', 'The amount needs a stronger label.');
  const resolvedAt = owner.events.length;
  await o.click('#resolve');
  await expectsHttp(owner, resolvedAt, '/resolve', 200);
  await o.hide('#comments button');
  await o.click('#comments-resolved');
  await o.click('#comments button');
  await o.has('#resolve', 'Reopen');
  await v.click('#refresh');
  await v.click('#comments-resolved');
  await v.click('#comments button');
  await v.hide('#resolve');
  await o.click('#resolve');
  await o.click('#comments-open');
  await o.see('#comments button');
  assert.equal(await live(), draft, 'reviewers did not edit the owner document');

  await request('Owner', '/api/mcp/document', await checkoutSnapshot('$52.00'));
  await o.click('#manage');
  await o.click('#update-form input[name=comments]');
  await o.click('#update-form input[name=download]');
  const updatedAt = owner.events.length;
  await o.click('#update-form button[type=submit]');
  await expectsHttp(owner, updatedAt, '/update', 200);
  await o.hide('#owner-tools');
  await v.click('#refresh');
  await v.has('#version', 'Version 2');
  await v.see('#download');
  assert.equal(await viewer.js(`document.querySelector('#download').getAttribute('href')`), `${api}/download/2`);
  await v.hide('#reply-form');
  await v.hide(pin);
  await v.click('#comments-open');
  await v.has('#comments', 'No marker on this canvas');
  await v.hide('#general-comment');
  const download = await request('Viewer', `${api}/download/2`);
  assert.match(await download.text(), /\$52\.00/);
  await screenshot(viewer, prefix + '-old-thread');

  await o.click('#manage');
  const revokeAt = owner.events.length;
  await o.click('#revoke');
  await expectsHttp(owner, revokeAt, '/revoke', 200);
  await v.click('#refresh');
  await v.hide('#review');
  assert.equal(await viewer.js(`document.querySelector('#preview').hasAttribute('src')`), false);
  await request('Viewer', new URL(link).pathname, undefined, 404);
  for (const b of [owner, viewer]) assert(!b.events.some(e => e.method === 'Log.entryAdded' && e.params.entry.source === 'security'), 'no browser CSP violations');
  for (const g of [og, vg]) assert(g.result().delivered.every(receipt => receipt[1] === origin));
  return {viewport, dpr: 2, ...metrics, anchor: posted.anchor, pinError, cancelledDraft: true,
    published: 201, comment: 201, reply: 201, resolution: 200, updatedVersion: 2, revoked: 404,
    oldPinHidden: true, ownerArtworkUnchanged: true};
}

for (const size of [[1280, 1130], [820, 760]]) {
  await withSnapshotDaemon(binary, lab => withChrome(owner => withChrome(async viewer => {
    captures.push(await replay(lab, owner, viewer, size));
  })));
  console.log(`Verified read-only snapshot and feedback at ${size.join('x')}`);
}
await writeFile(join(output, 'receipt.json'), JSON.stringify({
  daemon: createHash('sha256').update(await readFile(binary)).digest('hex'), lanes: captures,
}, null, 2) + '\n');
