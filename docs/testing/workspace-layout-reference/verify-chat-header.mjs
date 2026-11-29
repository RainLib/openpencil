// Replay the pinned Chat header on the exact optimized CanvasKit package.
import assert from 'node:assert/strict';
import {mkdir, realpath, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {guardNetwork, localBoot} from '../r118-model-picker/network.mjs';
import {hashFile, sha} from '../r137-linear-box/model.mjs';

const [outArg, bundleArg, daemonArg, fixtureArg, ...mode] = process.argv.slice(2);
assert(outArg && bundleArg && daemonArg && fixtureArg, 'Usage: node verify-chat-header.mjs OUTPUT BUNDLE DAEMON FIXTURE.op');
const out = resolve(outArg), bundle = await realpath(bundleArg), daemon = await realpath(daemonArg);
const fixture = await realpath(fixtureArg);
process.env.OPENPENCIL_REPLAY_DAEMON = daemon;
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
await mkdir(out, {recursive: true});
const wasm = await hashFile(join(bundle, 'op_host_web_bg.wasm'));
const report = {wasm, daemon: await hashFile(daemon), views: []};
const baseId = 0x000F_0000_0000_0000;
const [sessions, expand, newChat, originalChat] = [0, 1, 2, 6].map(id => baseId + id);
const chat = 7000;
const historyTab = 1015;

function controls() {
  return Array.from(document.querySelectorAll('[data-op-a11y-id]'), element => {
    const [x, y, right, bottom] = (element.dataset.opBounds || '').split(',').map(Number);
    return {id: Number(element.dataset.opA11yId), name: element.ariaLabel, role: element.getAttribute('role'),
      open: element.getAttribute('aria-expanded'), pressed: element.getAttribute('aria-pressed'),
      box: [x, y, right - x, bottom - y]};
  }).filter(e => e.box[2] > 0 && e.box[3] > 0);
}

const center = ({box: [x, y, w, h]}) => [x + w / 2, y + h / 2];

async function replay(b, base, file, width, height) {
  const allowed = localBoot(base);
  let allowDocumentPush = false;
  const net = await guardNetwork(b, (url, method) => allowed(url, method) || allowDocumentPush
    && url.origin === base && method === 'POST' && url.pathname === '/api/mcp/document');
  await b.size(width, height, 2);
  await b.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
  const actual = base + '/pkg/op_host_web_bg.wasm';
  await until(() => b.events.some(e => e.method === 'Network.responseReceived'
    && e.params.response.url === actual && e.params.response.status === 200), 'CanvasKit Wasm');
  assert.equal(sha(Buffer.from(await (await fetch(actual)).arrayBuffer())), wasm);
  const all = () => b.js(`(${controls})()`);
  const lookup = async (value, role) => (await all()).find(e =>
    (e.id === value || e.name === value) && (!role || e.role === role));
  const find = (value, role) => until(() => lookup(value, role), String(value), 12000);
  const click = async (value, role) => b.click(center(await find(value, role)));
  const current = () => b.js('Number(document.activeElement.dataset.opA11yId)');
  const isOpen = (target, open) => until(async () => (await lookup(target))?.open === String(open),
    `${target} expanded=${open}`);
  const shot = async name => {
    await b.move([width - 14, 48]);
    await b.stable();
    const data = await b.shot();
    if (name) await writeFile(join(out, `${width}-${name}.png`), Buffer.from(data, 'base64'));
    return screenPng(data);
  };
  const doc = async () => (await get(base, '/api/mcp/document')).document;
  const before = await doc(), digest = await hashFile(file);
  assert(before.pages.flatMap(page => page.children).some(n => n.id === 'sample-catalog'));
  await until(async () => {
    if (await lookup(1010)) return true;
    const sidebar = await lookup(1022);
    if (sidebar?.pressed === 'false') await b.click(center(sidebar));
    return false;
  }, 'mounted editor workspace');
  await click(1011);
  await find('Workspace component catalog', 'treeitem');
  await b.key('!', 'Digit1', 8);
  await b.stable();
  await click(1010);
  await isOpen(expand, false);
  await click('Comment mode', 'button');
  const dock = (await find('Comments', 'group')).box;
  await b.key('!', 'Digit1', 8);
  await b.stable();
  const normal = (await find(chat)).box;
  const start = await find(expand);
  assert.deepEqual(start.box.slice(2), [28, 28]);
  if (width === 1280) assert.deepEqual(start.box, [346, 106.5, 28, 28]);
  const collapsed = await shot('chat-comments');
  const [dividerX, dividerY] = [(normal[0] + 60) * 2, (start.box[1] + 40) * 2];
  assert.deepEqual([...collapsed.pixel(dividerX, dividerY).slice(0, 3)], [51, 51, 57], 'header divider paint');
  const zoom = (await find(43510)).name;

  // Text goes through the browser's focused input, not a state or API hook.
  await b.click([normal[0] + 40, height - 74]);
  await until(() => b.js(`document.activeElement.id === 'op-ime-input'`), 'real draft IME focus');
  await b.cdp('Input.insertText', {text: 'Preserve canvas draft'});
  await shot('typed-focused');
  await b.key('Tab', 'Tab', 8);
  await until(async () => await current() === expand, 'Shift+Tab from the draft');
  const typed = await shot('typed');
  const pixelDelta = (a, z) => {
    let changed = 0;
    for (let y = (height - 94) * 2; y < (height - 53) * 2; y += 2) {
      for (let x = 24 * 2; x < Math.min(140, normal[2] - 16) * 2; x += 2) {
        if (Math.abs(a.pixel(x, y)[0] - z.pixel(x, y)[0]) > 20) changed++;
      }
    }
    return changed;
  };
  const draftedPixels = pixelDelta(collapsed, typed);
  assert(draftedPixels > 50, `draft is visibly painted (${draftedPixels} samples changed)`);
  await b.key('Enter');
  await isOpen(expand, true);
  const expanded = (await find(chat)).box;
  assert(expanded[2] > normal[2] + 45);
  assert(expanded[0] + expanded[2] + 12 < dock[0], 'expanded chat leaves a usable canvas band');
  assert.deepEqual((await find('Comments', 'group')).box, dock);
  assert.equal((await find(43510)).name, zoom);
  await shot('expanded');
  await b.key(' ', 'Space');
  await isOpen(expand, false);
  assert.deepEqual((await find(chat)).box, normal);
  await b.click(center(start));
  await isOpen(expand, true);
  await b.key('Escape');
  await isOpen(expand, false);
  assert.deepEqual((await find(chat)).box, normal);

  await click(sessions);
  await isOpen(sessions, true);
  await click(newChat);
  await isOpen(sessions, false);
  const newDraftPixels = pixelDelta(typed, await shot());
  assert(newDraftPixels > 50, 'the new conversation does not inherit the draft');
  await click(sessions);
  await isOpen(sessions, true);
  await click(originalChat);
  await isOpen(sessions, false);
  const restoredPixels = pixelDelta(typed, await shot('restored-draft'));
  assert(restoredPixels < 12, `original draft survived the session switch (${restoredPixels})`);
  let historyCheck;
  if (mode.includes('--chat-history')) {
    const entry = await find(historyTab, 'button');
    assert.equal(entry.name, 'Chat history');
    assert.equal(entry.pressed, 'false');
    assert.deepEqual(entry.box, [20, 68, 29, 29]);
    assert.equal((await find(1010)).box[0], 52, 'a separate leading history slot');
    await click(1011);
    await find('Workspace component catalog', 'treeitem');
    await click(historyTab);
    await until(async () => (await lookup(historyTab))?.pressed === 'true', 'history tab active');
    assert.equal((await find(1010)).pressed, 'false');
    await isOpen(sessions, true);
    await find(newChat);
    assert.deepEqual((await find('Comments', 'group')).box, dock);
    await click('Resolved', 'button');
    assert.equal((await find(historyTab)).pressed, 'true', 'right-dock input does not dismiss history');
    await click('Open', 'button');
    await shot('history-comments');
    await b.key('Escape');
    await isOpen(sessions, false);
    assert.equal((await find(historyTab)).pressed, 'false');
    assert.equal((await find(1010)).pressed, 'true');
    const pixelsAfterHistory = pixelDelta(typed, await shot('history-restored'));
    assert(pixelsAfterHistory < 12, 'history navigation retained the original draft');
    assert.equal((await find(43510)).name, zoom);
    historyCheck = {entry: entry.box, chatStart: 52, independentOfComments: true,
      opensFromLayers: true, escapeRestores: true, pixelsAfterHistory};
  }
  assert.deepEqual(await doc(), before);
  assert.equal(await hashFile(file), digest);
  const templateCheck = width === 1280 ? await checkTemplates() : undefined;
  const landed = net.result();
  assert(landed.delivered.every(([, origin]) => origin === base));
  assert(!landed.blocked.some(([method, , path]) => method === 'POST' && /^\/api\/(?:ai|chat)(?:\/|$)/.test(path)));
  report.views.push({viewport: [width, height], dpr: 2, expand: start.box, dividerY: dividerY / 2 - 0.5,
    normal, expanded, dock, zoom, draftedPixels, newDraftPixels, restoredPixels, documentUnchangedByChat: true,
    templateCheck, historyCheck});

  async function checkTemplates() {
    const catalogue = '/pkg/assets/scene-templates-v1.toml';
    const first = 'screenshot-tutorial';
    const thumb = `/pkg/assets/scene_template_previews/${first}.jpg`;
    const template = `/pkg/assets/scene_templates/${first}.op`;
    const received = path => until(() => b.events.find(e => e.method === 'Network.responseReceived'
      && e.params.response.url === base + path && e.params.response.status === 200), path, 12000);
    const count = path => net.result().delivered.filter(([method, , route]) => method === 'GET' && route === path).length;
    assert.equal(count(catalogue), 0, 'the bound editor did not fetch template metadata during boot');
    await click(42100);
    const [x, y] = (await find(42101)).box;
    await received(catalogue);
    await received(thumb);
    await shot('templates');
    const meta = await (await fetch(base + catalogue)).text();
    const entries = Array.from(meta.matchAll(/^id = "([a-z0-9-]+)"$/gm), match => match[1]);
    assert.equal(entries[0], first);
    assert(entries.length >= 96 && new Set(entries).size === entries.length);
    allowDocumentPush = true;
    await b.click([x + 70, y + 265]);
    await received(template);
    const imported = await until(async () => {
      const file = await doc();
      const children = file.pages?.[0]?.children ?? [];
      return children.length >= before.pages[0].children.length + 5 && children;
    }, 'five editable template boards', 10000);
    assert(imported.some(n => n.id === 'sample-catalog'), 'inserting the template kept the existing design');
    assert.equal(count(catalogue), 1, 'one metadata request across open and insert');
    assert.equal(await hashFile(file), digest, 'the working copy was not saved');
    return {entries: entries.length, first, templateBoards: imported.length - before.pages[0].children.length,
      metadataFetchedOnlyAfterOpen: true, preservedExistingDesign: true};
  }
}

for (const [width, height] of [[1280, 1130], [820, 760]]) {
  await withDaemon(bundle, false, (base, file) => withChrome(b => replay(b, base, file, width, height)), fixture);
  console.log(`Verified pinned Chat header at ${width} × ${height}`);
}
await writeFile(join(out, 'chat-header-receipt.json'), JSON.stringify(report, null, 2) + '\n');
