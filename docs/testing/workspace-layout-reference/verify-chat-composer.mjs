// R173. Use fixture.mjs and an already-built, optimized package.
// OPENPENCIL_R173_SKIP_SEND=1 records the local transport check as not run.
import assert from 'node:assert/strict';
import {mkdir, realpath, stat, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {withChrome, until} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';
import {catalogPath, model, streamPath, withChatLoopback} from './chat-composer-loopback.mjs';

const args = process.argv.slice(2);
assert.equal(args.length, 4, 'Usage: node verify-chat-composer.mjs OUTPUT BUNDLE DAEMON FIXTURE.op');
const out = resolve(args[0]);
const [bundle, daemon, fixture] = await Promise.all(args.slice(1).map(path => realpath(path)));
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out, {recursive: true});
const wasmFile = join(bundle, 'op_host_web_bg.wasm');
const [wasm, daemonSha, fixtureSha] = await Promise.all([wasmFile, daemon, fixture].map(hashFile));
const wasmBytes = (await stat(wasmFile)).size;
const dpr = 2;
const id = {
  layers: 1011, chatTab: 1010, sidebar: 1022, zoom: 43510, chat: 7000,
  expand: 0x000F_0000_0000_0001,
  add: 0x000D_0000_0000_0000, run: 43000, runDialog: 43001,
  model: 0x000C_0000_0000_0000, modelSearch: 0x000C_0000_0000_0002,
  action: 0x0010_0000_0000_0000,
};
const draft = 'Keep this composer draft';
// The real file picker accepts image formats, including plain-text SVG.
const attachment = {
  name: 'r173.svg',
  text: '<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="#2864fa"/></svg>\n',
};
const cardFill = [39, 39, 42];
const center = ([x, y, w, h]) => [x + w / 2, y + h / 2];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const rgb = (pixel, color) => color.every((v, i) => pixel[i] === v);
const aiPath = /^\/api\/(?:ai|chat)(?:\/|$)/;
const report = {schemaVersion: 1, wasmSha256: wasm, daemonSha256: daemonSha,
  fixtureSha256: fixtureSha, scope: 'Pinned composer only; no hosted account or Pen parity claim', views: []};
const captures = new Map();

// The lifetime helper tears down Chrome but does not return its callback result.
async function withChromeReceipt(replay) {
  let result;
  await withChrome(async browser => { result = await replay(browser); });
  assert(result, 'Chrome replay did not return a receipt');
  return result;
}

function readControls() {
  return [...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(element => {
    const [x, y, right, bottom] = element.dataset.opBounds.split(',').map(Number);
    return {
      id: Number(element.dataset.opA11yId), name: element.getAttribute('aria-label'),
      role: element.getAttribute('role'), description: element.getAttribute('aria-description'),
      disabled: element.getAttribute('aria-disabled') === 'true', tabIndex: element.tabIndex,
      open: element.getAttribute('aria-expanded'), pressed: element.getAttribute('aria-pressed'),
      box: [x, y, right - x, bottom - y],
    };
  }).filter(control => control.box[2] > 0 && control.box[3] > 0);
}

async function openBrowser(b, base, width, height, allowStream = () => false) {
  const local = localBoot(base);
  const net = await guardNetwork(b, (url, method) => local(url, method)
    || (url.origin === base && (method === 'GET' && url.pathname === catalogPath
      || method === 'POST' && url.pathname === streamPath && allowStream())));
  await b.size(width, height, dpr);
  await b.cdp('DOM.enable');
  await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  // Keep the real fetched body available, not just the name or a separate GET.
  // Chrome's inspector needs a new buffer pool after withChrome's default enable.
  await b.cdp('Network.disable');
  await b.cdp('Network.enable', {
    maxTotalBufferSize: wasmBytes * 8, maxResourceBufferSize: wasmBytes * 3,
  });
  await b.cdp('Network.setCacheDisabled', {cacheDisabled: true});
  await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
  const response = await until(() => b.events.find(e => e.method === 'Network.responseReceived'
    && e.params.response.url === base + '/pkg/op_host_web_bg.wasm'
    && e.params.response.status === 200), 'actual CanvasKit Wasm response', 15000);
  const requestId = response.params.requestId;
  await until(() => b.events.some(e => e.method === 'Network.loadingFinished'
    && e.params.requestId === requestId), 'Chrome finished loading actual Wasm', 15000);
  const {body, base64Encoded} = await b.cdp('Network.getResponseBody', {requestId});
  assert.equal(base64Encoded, true, 'Wasm must be a binary response');
  const bytes = Buffer.from(body, 'base64');
  assert.equal(bytes.length, wasmBytes);
  assert.equal(sha(bytes), wasm, 'bytes consumed by Chrome match the staged Wasm');

  const lookup = async (key, role) => (await b.js(`(${readControls})()`)).find(e =>
    (e.id === key || e.name === key) && (!role || e.role === role));
  const find = (key, role) => until(() => lookup(key, role), String(key), 10000);
  const click = async (key, role) => b.click(center((await find(key, role)).box));
  const opened = (key, open) => until(async () => (await lookup(key))?.open === String(open),
    `${key} expanded=${open}`);
  const absent = key => until(async () => !await lookup(key), `${key} dismissed`);
  const focusId = () => b.js('document.activeElement?.dataset.opA11yId ?? document.activeElement?.id');
  const focus = key => until(async () => await focusId() === String(key), `keyboard focus on ${key}`);
  const tabTo = async key => { await b.key('Tab'); await focus(key); };
  const caret = () => b.js(`(() => {
    const input = document.activeElement;
    return input?.id === 'op-ime-input' && !input.hasAttribute('data-op-a11y-id')
      ? [parseFloat(input.style.left), parseFloat(input.style.top)] : null;
  })()`);
  const draftFocus = () => until(caret, 'real composer IME focus');
  const shot = async (name, ready = () => true) => {
    await b.move([width - 14, 48]);
    const {data, png} = await until(async () => {
      await b.stable();
      const data = await b.shot();
      const png = screenPng(data);
      assert.deepEqual([png.width, png.height], [width * dpr, height * dpr]);
      return ready(png) && {data, png};
    }, 'settled paint for ' + (name ?? 'composer'), 8000);
    if (name) captures.set(`${width}-${name}.png`, Buffer.from(data, 'base64'));
    return png;
  };
  await until(async () => {
    if (await lookup(id.layers)) return true;
    const sidebar = await lookup(id.sidebar);
    if (sidebar?.pressed === 'false') await b.click(center(sidebar.box));
    return false;
  }, 'bound editor workspace', 15000);
  await click(id.layers);
  await find('Workspace component catalog', 'treeitem');
  await click(id.chatTab);
  await opened(id.expand, false);
  await click('Comment mode', 'button');
  const comments = (await find('Comments', 'group')).box;
  await b.key('!', 'Digit1', 8);
  await b.stable();
  return {net, lookup, find, click, opened, absent, focus, tabTo, caret, draftFocus, shot, comments};
}

// Compare projected hit/AX targets and screenshot pixels in CSS coordinates.
async function layout(ui, height, attached = false) {
  const [x, y, width, h] = (await ui.find(id.chat)).box;
  const bottom = y + h, right = x + width;
  const cardHeight = attached ? 119 : 91;
  const card = [x, bottom - cardHeight, width, cardHeight];
  assert.equal(bottom, height - 8, 'the detached card ends above the workspace inset');
  const row = await Promise.all([id.add, id.run, id.model, id.action].map(key => ui.find(key)));
  const boxes = row.map(e => e.box);
  assert.deepEqual(boxes, [
    [x + 7, bottom - 32.5, 24, 24], [right - 151, bottom - 32.5, 27, 24],
    [right - 122, bottom - 32.5, 83, 24], [right - 31, bottom - 30.5, 20, 20],
  ], 'one left Add and three right-anchored targets');
  assert(row.every(control => control.role === 'button'));
  const chip = [x + 11, bottom - 64, 80, 22];
  return {card, boxes, row, chip, chat: [x, y, width, h]};
}

function measurePaint(png, placement, {disabled = true, attached = false} = {}) {
  const {card: [x, y, w, h], boxes, chip} = placement;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let j = (y - 3) * dpr; j < (y + h + 3) * dpr; j++) {
    for (let i = x * dpr; i < (x + w) * dpr; i++) {
      if (!rgb(png.pixel(i, j), cardFill)) continue;
      x0 = Math.min(x0, i); x1 = Math.max(x1, i + 1);
      y0 = Math.min(y0, j); y1 = Math.max(y1, j + 1);
    }
  }
  const fillBounds = [x0, y0, x1 - x0, y1 - y0].map(v => v / dpr);
  // The stroked outline sits inside the rounded card, not in the fill run.
  assert(Math.abs(x0 / dpr - x) <= 2 && Math.abs(y0 / dpr - y) <= 2
    && Math.abs(x1 / dpr - x - w) <= 2 && Math.abs(y1 / dpr - y - h) <= 2,
  `detached painted fill ${fillBounds} inside logical card ${placement.card}`);
  assert(rgb(png.pixel((x + w / 2) * dpr, (y - 4) * dpr), [24, 24, 27]), 'workspace gap above card');

  const count = ([left, top, width, height], visible) => {
    let n = 0;
    for (let j = (top + 2) * dpr; j < (top + height - 2) * dpr; j++) {
      for (let i = (left + 2) * dpr; i < (left + width - 2) * dpr; i++) {
        if (visible(png.pixel(i, j))) n++;
      }
    }
    return n;
  };
  const ink = boxes.map((box, i) => count(box, pixel =>
    i === 3 && disabled ? rgb(pixel, [63, 63, 71]) : pixel[0] >= 80));
  assert(ink.every(n => n >= 32), `paint in each of the four target bounds: ${ink}`);
  const chipInk = attached ? count(chip, pixel => pixel[0] >= 80) : null;
  if (attached) assert(chipInk >= 32, 'uploaded attachment chip is painted in the strip');
  return {fillBounds, controlInkSamples: ink, chipInkSamples: chipInk};
}

const cardTopPainted = (png, [x, y, w]) =>
  rgb(png.pixel((x + w / 2) * dpr, (y + 5) * dpr), cardFill);

function draftDelta(previous, previousCard, next, nextCard) {
  let changed = 0;
  for (let y = 10; y < 43; y++) {
    for (let x = 10; x < Math.min(205, previousCard[2] - 12, nextCard[2] - 12); x++) {
      const a = previous.pixel((previousCard[0] + x) * dpr, (previousCard[1] + y) * dpr)[0];
      const b = next.pixel((nextCard[0] + x) * dpr, (nextCard[1] + y) * dpr)[0];
      if (Math.abs(a - b) > 25) changed++;
    }
  }
  return changed;
}

async function accessibility(b, target) {
  const {root} = await b.cdp('DOM.getDocument');
  const {nodeId} = await b.cdp('DOM.querySelector', {
    nodeId: root.nodeId, selector: `[data-op-a11y-id="${target}"]`,
  });
  assert(nodeId, 'real Chrome DOM node for the AX lookup');
  const {nodes} = await b.cdp('Accessibility.getPartialAXTree', {nodeId, fetchRelatives: false});
  const [node] = nodes;
  assert(node && !node.ignored && node.role.value === 'button');
  return {name: node.name.value, disabled: node.properties?.some(p =>
    p.name === 'disabled' && p.value.value === true) ?? false};
}

function aiAttempts(net) {
  const {delivered, blocked} = net.result();
  return [...delivered, ...blocked].filter(([, , path]) => aiPath.test(path));
}

async function upload(b, ui, path, keyboard = false) {
  await b.cdp('Page.setInterceptFileChooserDialog', {enabled: true});
  if (keyboard) {
    await ui.tabTo(id.add);
    await b.key('Enter');
  } else {
    await ui.click(id.add);
  }
  await ui.opened(id.add, true);
  assert((await ui.find('Pick a skill', 'menuitem')).disabled, 'unavailable skill stays truthful');
  const since = b.events.length;
  await ui.click('Add image or file', 'menuitem');
  const chooser = await until(() => b.events.slice(since).find(e =>
    e.method === 'Page.fileChooserOpened'), 'real browser attachment chooser');
  assert(chooser.params.backendNodeId);
  const {node} = await b.cdp('DOM.describeNode', {backendNodeId: chooser.params.backendNodeId});
  const accept = node.attributes[node.attributes.indexOf('accept') + 1] ?? '';
  assert(accept.split(',').includes('.svg'), 'fixture is an accepted real file type');
  await b.cdp('DOM.setFileInputFiles', {backendNodeId: chooser.params.backendNodeId, files: [path]});
  await ui.opened(id.add, false);
  await ui.draftFocus();
  return chooser.params.mode;
}

async function readyForText(b, ui, placement) {
  const [x, y] = placement.card;
  await b.click([x + 38, y + 28]);
  await ui.draftFocus();
  await b.cdp('Input.insertText', {text: draft});
  await b.stable();
}

async function replayUnconfigured(b, base, file, width, height) {
  const ui = await openBrowser(b, base, width, height);
  assert.deepEqual(await get(base, catalogPath), [], 'clean daemon really has no model');
  await until(() => b.events.some(e => e.method === 'Network.responseReceived'
    && e.params.response.url === base + catalogPath && e.params.response.status === 200),
  'browser received the empty model catalog');
  const normal = await layout(ui, height);
  if (width === 1280) assert.deepEqual(normal.card, [8, 1031, 378, 91]);
  const send = normal.row[3];
  assert(send.disabled && send.tabIndex === -1);
  assert.deepEqual(await accessibility(b, id.action), {name: 'Send message', disabled: true});
  assert.equal(normal.row[2].description, 'No models connected');
  const blank = await ui.shot('empty-no-model');
  const blankPaint = measurePaint(blank, normal);
  const zoom = (await ui.find(id.zoom)).name;
  await ui.click(id.action);
  await readyForText(b, ui, normal);

  const end = await ui.draftFocus();
  for (let i = 0; i < 6; i++) {
    for (const type of ['rawKeyDown', 'keyUp']) await b.cdp('Input.dispatchKeyEvent', {
      type, key: 'ArrowLeft', code: 'ArrowLeft', windowsVirtualKeyCode: 37,
    });
  }
  const interior = await until(async () => {
    const caret = await ui.caret();
    return caret?.[0] < end[0] - 6 && caret;
  }, 'physical keys moved the draft caret into the text');
  const typed = await ui.shot();
  assert(draftDelta(blank, normal.card, typed, normal.card) >= 60, 'typed draft was visibly painted');

  // Keyboard traversal traverses the real accessible footer targets.
  await ui.tabTo(id.add);
  await ui.tabTo(id.run);
  await b.key('Enter');
  await ui.find(id.runDialog);
  await ui.opened(id.run, true);
  await b.key('Escape');
  await ui.absent(id.runDialog);
  assert.deepEqual(await ui.draftFocus(), interior, 'Run restores the interior caret');
  for (const target of [id.add, id.run, id.model]) await ui.tabTo(target);
  await b.key('Enter');
  await ui.opened(id.model, true);
  await ui.focus(id.modelSearch);
  await ui.find('No models found');
  await b.cdp('Input.insertText', {text: 'Only in the model search'});
  await b.key('Escape');
  await ui.opened(id.model, false);
  assert.deepEqual(await ui.draftFocus(), interior, 'Model restores the interior caret');
  assert(draftDelta(typed, normal.card, await ui.shot(), normal.card) < 35, 'pickers did not edit the draft');

  const chooserMode = await upload(b, ui, file, true);
  const attached = await layout(ui, height, true);
  assert.deepEqual(attached.boxes, normal.boxes, 'attachments only grow the card upward');
  const typedAttached = await ui.shot('typed-attached', png => cardTopPainted(png, attached.card));
  const attachedPaint = measurePaint(typedAttached, attached, {attached: true});
  assert(draftDelta(typed, normal.card, typedAttached, attached.card) < 35, 'upload kept the typed draft');
  assert.equal((await ui.draftFocus())[0], interior[0], 'attachment kept horizontal caret');
  await ui.click(id.action);
  assert.deepEqual(await ui.draftFocus(), [interior[0], interior[1] - 28], 'disabled Send is inert');

  await b.key('Tab', 'Tab', 8);
  await ui.focus(id.expand);
  await b.key('Enter');
  await ui.opened(id.expand, true);
  const expanded = await layout(ui, height, true);
  assert(expanded.chat[2] > normal.chat[2] + 45);
  assert(expanded.chat[0] + expanded.chat[2] + 12 < ui.comments[0]);
  const expandedPaint = measurePaint(await ui.shot('expanded-attached'), expanded, {attached: true});
  await b.key(' ', 'Space');
  await ui.opened(id.expand, false);
  assert.deepEqual((await layout(ui, height, true)).chat, normal.chat);
  assert.deepEqual((await ui.find('Comments', 'group')).box, ui.comments);
  assert.equal((await ui.find(id.zoom)).name, zoom);
  await ui.tabTo('op-ime-input');
  assert.deepEqual(await ui.draftFocus(), [interior[0], interior[1] - 28]);
  await b.click([attached.chip[0] + attached.chip[2] - 8, center(attached.chip)[1]]);
  const removed = await ui.shot('attachment-removed', png =>
    cardTopPainted(png, normal.card) && !cardTopPainted(png, attached.card));
  const removedPaint = measurePaint(removed, normal);
  assert(draftDelta(typed, normal.card, removed, normal.card) < 35, 'removing a chip kept the draft');
  assert.deepEqual(await ui.draftFocus(), interior);

  const ai = aiAttempts(ui.net);
  assert(ai.length >= 1 && ai.every(([method, , path]) => method === 'GET' && path === catalogPath),
    'opening controls and clicking disabled Send did not start any AI request');
  assert(ui.net.result().delivered.every(([, origin]) => origin === base));
  return {
    comments: ui.comments, zoom, noModel: {tabIndex: send.tabIndex, chromeAXDisabled: true},
    empty: {card: normal.card, boxes: normal.boxes, ...blankPaint},
    typedAttached: {card: attached.card, boxes: attached.boxes, ...attachedPaint},
    expanded: {card: expanded.card, boxes: expanded.boxes, ...expandedPaint},
    removed: {card: normal.card, ...removedPaint}, chooserMode,
    keyboard: {checkedAnchors: [end, interior], runAndModelPreservedDraft: true, expandRestoredDraft: true},
    network: {catalogReads: ai.length, otherAiAttempts: 0},
  };
}

async function replaySendStop(b, base, loopback, file, width, height) {
  let admitTurn = false;
  const ui = await openBrowser(b, base, width, height, () => admitTurn);
  await until(async () => (await ui.lookup(id.model))?.description === model.displayName,
    'the browser picked the declared loopback catalog entry');
  const empty = await layout(ui, height);
  await readyForText(b, ui, empty);
  await ui.click(id.model);
  await ui.opened(id.model, true);
  await ui.click(model.displayName, 'option');
  await ui.opened(id.model, false);
  await ui.draftFocus();
  await upload(b, ui, file);
  const attached = await layout(ui, height, true);
  await ui.shot(undefined, png => cardTopPainted(png, attached.card));
  assert.deepEqual(await accessibility(b, id.action), {name: 'Send message', disabled: false});
  assert.deepEqual(loopback.streams, []);
  assert(aiAttempts(ui.net).every(([method, , path]) => method === 'GET' && path === catalogPath));
  for (const target of [id.add, id.run, id.model, id.action]) await ui.tabTo(target);
  admitTurn = true;
  await b.key('Enter');
  const turn = await until(() => loopback.streams[0], 'actual local AI POST with JSON');
  admitTurn = false;
  const body = turn.body;
  assert.equal(body.user, draft);
  assert.equal(body.model, model.value);
  assert.equal(body.builtinProviderId, model.builtinProviderId);
  assert.equal(body.credential, null);
  assert.deepEqual(body.attachments.map(att => [att.name, Buffer.from(att.data_base64, 'base64').toString()]),
    [[attachment.name, attachment.text]]);
  assert(body.document?.pages?.[0]?.children?.some(n => n.id === 'sample-catalog'));
  const open = await until(() => b.events.find(e => e.method === 'Network.responseReceived'
    && e.params.response.url === base + streamPath && e.params.response.status === 200), 'live SSE response');
  const requestId = open.params.requestId;
  await until(() => b.events.some(e => e.method === 'Network.dataReceived'
    && e.params.requestId === requestId && e.params.dataLength > 0), 'Chrome received SSE data');
  await until(async () => (await ui.lookup(id.action))?.name === 'Stop generating', 'painted Turn Stop');
  assert.equal(turn.aborted, false, 'stream still open before Stop');
  assert.deepEqual(await accessibility(b, id.action), {name: 'Stop generating', disabled: false});
  assert.deepEqual(await accessibility(b, id.run), {name: 'Run settings', disabled: true});
  const busy = await layout(ui, height);
  assert.deepEqual(busy.boxes, attached.boxes);
  const busyPaint = measurePaint(await ui.shot('busy-loopback'), busy, {disabled: false});
  await ui.click(id.action);
  await until(() => turn.aborted, 'SSE server observed an unfinished response close after Stop');
  const canceled = await until(() => b.events.find(e => e.method === 'Network.loadingFailed'
    && e.params.requestId === requestId && e.params.canceled), 'Chrome observed cancellation');
  await until(async () => (await ui.lookup(id.action))?.name === 'Send message', 'Stop returns to Send');
  assert.deepEqual(await accessibility(b, id.action), {name: 'Send message', disabled: true});
  const {delivered, blocked} = ui.net.result();
  assert.equal(delivered.filter(([method, , path]) => method === 'POST' && aiPath.test(path)).length, 1);
  assert(!blocked.some(([method, , path]) => method === 'POST' && aiPath.test(path)));
  assert(delivered.every(([, origin]) => origin === base));
  assert.equal(loopback.streams.length, 1);
  return {status: 'verified', requestPath: streamPath, model: model.displayName,
    catalogReads: loopback.catalogReads, attachmentReceived: attachment.name, noCredential: true,
    browserCancel: canceled.params.errorText, serverSawAbort: true, busy: {boxes: busy.boxes, ...busyPaint}};
}

for (const [width, height] of [[1280, 1130], [820, 760]]) {
  await withDaemon(bundle, false, async (base, file, scratch) => {
    const attachedFile = join(scratch, attachment.name);
    await writeFile(attachedFile, attachment.text, {flag: 'wx'});
    const before = (await get(base, '/api/mcp/document')).document;
    assert(before.pages[0].children.some(n => n.id === 'sample-catalog'), 'use fixture.mjs output');
    assert.equal(await hashFile(file), fixtureSha);
    const view = await withChromeReceipt(b => replayUnconfigured(b, base, attachedFile, width, height));
    const sendStop = process.env.OPENPENCIL_R173_SKIP_SEND === '1'
      ? {status: 'not-run', reason: 'OPENPENCIL_R173_SKIP_SEND=1; loopback browser Send/Stop remains'}
      : await withChatLoopback(base, (origin, loopback) =>
        withChromeReceipt(b => replaySendStop(b, origin, loopback, attachedFile, width, height)));
    const after = (await get(base, '/api/mcp/document')).document;
    assert(same(before, after), 'chat interaction left the daemon document unchanged');
    assert.equal(await hashFile(file), fixtureSha, 'isolated working file kept its exact SHA');
    report.views.push({viewport: [width, height], dpr, ...view, sendStop,
      boundDocumentSha256: sha(Buffer.from(JSON.stringify(after))), workingFileSha256: fixtureSha});
  }, fixture);
  console.log(`Verified pinned composer at ${width} × ${height}`);
}
assert.equal(await hashFile(fixture), fixtureSha);
assert.equal(await hashFile(wasmFile), wasm);
report.screenshots = Object.fromEntries([...captures].map(([name, bytes]) => [name, sha(bytes)]));
await Promise.all([...captures].map(([name, bytes]) => writeFile(join(out, name), bytes)));
await writeFile(join(out, 'chat-composer-receipt.json'), JSON.stringify(report, null, 2) + '\n');
