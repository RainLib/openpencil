#!/usr/bin/env node
// Read-only bundle and daemon. A disposable Chrome gets draw receipts and an
// optional exact-font response. All edits are normal input on a scratch .op.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {isDeepStrictEqual as equal} from 'node:util';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {bridgeResponses, bridgeSeamOwner, readPackageBridge, traceCanvas} from '../../../tools/canvaskit-bridge-sources.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';

const [pkg, output, ...flags] = process.argv.slice(2);
assert(pkg && output && flags.every(flag => ['--observe', '--r112'].includes(flag)),
  'Usage: node replay.mjs PACKAGE OUT [--observe] [--r112]');
const verify = !flags.includes('--observe');
const r112 = flags.includes('--r112');
const out = resolve(output);
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const publicInterHash = '0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8';
const fontFile = process.env.OPENPENCIL_R105_PUBLIC_INTER;
const publicInter = fontFile ? await readFile(fontFile) : null;
if (publicInter) assert.equal(sha(publicInter), publicInterHash, 'Inter bytes from the Pen audit');
const wantedFontHash = sha(publicInter ?? await readFile(join(pkg, 'assets/fonts/Inter-VF.ttf')));
const bridge = await readPackageBridge(pkg);
const replace = (source, seam, action) => {
  assert.equal(source.split(seam).length, 2, `trace seam ${seam}`);
  return source.replace(seam, () => action(seam));
};
const single = 'Text for alignment';
const hard = 'R105 short\n\nR105 wider hard-break line\n';
const edited = 'R105 typed a wider line using real input\n\nR105 second line';
const traceWords = Array.from(new Set([single, 'Text', 'Text for', 'for', 'for alignment', 'alignment', 'alignme', 'nt',
  ...hard.split('\n'), ...edited.split('\n')])).filter(Boolean);
const traceStart = '    drawText(t, family, x, y, sz, weight, italic, r, g, b, a) {';
const fallback = '        drawScriptRun(t, x, y, sz, weight, italic, r, g, b, a);';
const end = '    drawShapedText(t, family, x, y, sz, weight, italic, r, g, b, a) {';
const register = "      bundledTypefaces.set(key, { tf, family: String(family || '') });";
const textModule = bridgeSeamOwner(bridge, traceStart);
let tracedBridge = replace(textModule.source, traceStart, seam => seam + `
      const tracked = ${JSON.stringify(traceWords)}.includes(t.trimEnd());
      const receipt = (advance, face, metrics) => {
        if (!tracked) return;
        const m = ${traceCanvas}.getTotalMatrix(), dpr = window.devicePixelRatio;
        const screen = [(m[0]*x + m[1]*y + m[2])/dpr, (m[3]*x + m[4]*y + m[5])/dpr];
        const entries = (window.r105Paint ||= []);
        if (entries.length < 5000) entries.push({text:t,family,x,y,size:sz,advance,face,metrics,screen,
          scale:Math.hypot(m[0],m[3])/dpr});
      };`);
// Scope both edits to drawText, not the fallback call inside drawShapedText.
const startAt = tracedBridge.indexOf(traceStart), endAt = tracedBridge.indexOf(end);
let tracedDraw = replace(tracedBridge.slice(startAt, endAt), fallback, seam => `
        const advance = ${seam.trim()}
        receipt(advance, tracked && allSegmentsUseBrowserTextFallback(segments(t)) ? 'Canvas2D' : 'fallback');`);
tracedDraw = replace(tracedDraw, '      }\n    },\n', seam => `      }
      receipt(cx - x, familyEntry.key, tracked ? registeredFamilyFont(familyEntry.key, familyEntry.tf, sz, italic).getMetrics() : null);
    },\n`);
tracedBridge = tracedBridge.slice(0, startAt) + tracedDraw + tracedBridge.slice(endAt);
textModule.source = replace(tracedBridge, register, seam => seam + `
      if (key === 'inter') crypto.subtle.digest('SHA-256', Uint8Array.from(bytes)).then(value => {
        window.r105Font = Array.from(new Uint8Array(value), b => b.toString(16).padStart(2, '0')).join('');
      });`);

const text = (id, name, x, y, content, fontFamily) => ({type: 'text', id, name, x, y, content,
  textGrowth: 'auto', fontSize: 16, fill: [{type: 'solid', color: '#FFFFFF'}],
  ...(fontFamily ? {fontFamily} : {})});
const fixture = {version: '1.0.0', pages: [{id: 'r105-page', name: 'Intrinsic text', children: [
  text('single', 'R105 Default single', 24, 32, single),
  text('inter', 'R105 Inter control', 310, 32, single, 'Inter'),
  text('hard', 'R105 Hard breaks', 24, 156, hard),
]}]};
await mkdir(out, {recursive: true});
const fixturePath = join(out, 'fixture.op');
await writeFile(fixturePath, JSON.stringify(fixture, null, 2) + '\n');
const wasm = join(pkg, 'op_host_web_bg.wasm');
const receipt = {mode: verify ? 'verify' : 'observe', pkg: resolve(pkg),
  wasmSha256: sha(await readFile(wasm)), bridgeSha256: sha(bridge.entry.original), textBridgeSha256: sha(textModule.original),
  expectedFontSha256: wantedFontHash, fontLane: publicInter ? 'Pen public Inter TTF' : 'Stock bundled Inter', cases: {}};
const record = () => writeFile(join(out, 'receipt.json'), JSON.stringify(receipt, null, 2) + '\n');
const close = (measured, expected, label) => assert.ok(Math.abs(measured - expected) <= 0.003,
  `${label}: ${measured} (actual) versus ${expected} (paint)`);

await withDaemon(pkg, false, (base, file) => withChrome(async b => {
  assert.notEqual(new URL(base).port, '4310');
  await b.size(1298, 1029, 2);
  const jsResponses = bridgeResponses(bridge, base);
  const fontUrl = new URL('/pkg/assets/fonts/Inter-VF.ttf', base).href;
  const fulfill = (requestId, body, contentType) => b.cdp('Fetch.fulfillRequest', {requestId,
    responseCode: 200, responseHeaders: [{name: 'Content-Type', value: contentType}],
    body: Buffer.from(body).toString('base64')});
  let fontRequest, inspected = b.events.length;
  const failures = [];
  const pump = setInterval(() => {
    while (inspected < b.events.length) {
      const e = b.events[inspected++];
      if (e.method !== 'Fetch.requestPaused') continue;
      const {request, requestId} = e.params;
      if (request.url === fontUrl) fontRequest = requestId;
      else if (jsResponses.has(request.url)) {
        void fulfill(requestId, jsResponses.get(request.url), 'application/javascript').catch(error => failures.push(error.message));
      }
    }
  }, 10);
  try {
    await b.cdp('Fetch.enable', {patterns: [...jsResponses.keys(), fontUrl].map(urlPattern => ({urlPattern, requestStage: 'Request'}))});
    await b.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'});
    const doc = async () => (await get(base, '/api/mcp/document')).document;
    const node = (d, id) => d.pages[0].children.find(n => n.id === id);
    const when = (id, test, label) => until(async () => {
      const found = node(await doc(), id);
      return found && test(found) && found;
    }, label, 8000);
    const surface = () => b.js(`Array.from(document.querySelectorAll('[data-op-a11y-id]'), e => ({
      id:e.dataset.opA11yId, label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
      selected:e.getAttribute('aria-selected'), box:e.dataset.opBounds.split(',').map(Number)
    }))`);
    const row = async name => (await surface()).find(e => e.role === 'treeitem' && e.label === name);
    const mid = ({box:[l,t,r,d]}) => [(l+r)/2, (t+d)/2];
    const select = async name => {
      await b.click(mid(await until(() => row(name).catch(() => null), name + ' row', 18000)));
      await until(async () => (await row(name))?.selected === 'true', name + ' selected');
    };
    const by = async id => (await surface()).find(e => e.id === String(id));
    const pane = () => until(() => by(2000), 'live Text Inspector');
    const modeAt = async index => {
      const {box: [left, top]} = await pane();
      return [left + 16 + (index + 0.5) * 191/3, top + 394];
    };
    const undo = () => b.key('z', 'KeyZ', 2);
    const snap = async name => {
      await b.stable();
      await writeFile(join(out, name + '.png'), Buffer.from(await b.shot(), 'base64'));
    };
    const authoredAuto = (n, family) => {
      assert.equal(n.textGrowth, 'auto');
      assert(!Object.hasOwn(n, 'width') && !Object.hasOwn(n, 'height'), 'both auto axes remain absent');
      if (family) assert.equal(n.fontFamily, family);
      else assert(!Object.hasOwn(n, 'fontFamily'), 'fallback is not an authored font');
    };
    const draw = (x, y, face, count, keep = () => true) => until(async () => {
      const all = await b.js('window.r105Paint || []');
      const rows = all.filter(r => Math.abs(r.x - x) < 0.01 && y < r.y && r.y < y + 118 && r.face === face && keep(r.text));
      const perLine = [...new Map(rows.map(r => [r.y, r])).values()].sort((a,c) => a.y - c.y);
      return perLine.length >= count && perLine;
    }, `${face} actual draw at (${x},${y}) with ${count} nonempty line(s)`, 16000);
    const clearDraw = () => b.js('window.r105Paint = []');
    const freeze = async (id, name, lines, expectedHeight, expectedWidth = Math.max(...lines.map(l => l.advance))) => {
      const before = await doc();
      await snap(name);
      await b.click(await modeAt(2));
      const fixed = await when(id, n => n.textGrowth === 'fixed-width-height', name + ' Fixed size');
      assert.ok(fixed.width > 0 && fixed.height > 0);
      assert.equal(fixed.fontFamily, node(before, id).fontFamily);
      await undo();
      await until(async () => equal(await doc(), before), name + ' one Undo restores authored fields');
      receipt.cases[name] = {size: [fixed.width, fixed.height], expected: [expectedWidth, expectedHeight], lines,
        delta: [fixed.width - expectedWidth, fixed.height - expectedHeight]};
      await record();
      if (verify) {
        close(fixed.width, expectedWidth, name + ' width versus actual draw');
        close(fixed.height, expectedHeight, name + ' height versus line pitch');
        assert(lines.every(l => l.size === 16), name + ' keeps authored 16 px');
      }
    };

    await select('R105 Default single');
    await until(() => fontRequest, 'Inter delayed at the real registration request', 15000);
    const original = await doc();
    authoredAuto(node(original, 'single'));
    const first = await draw(24, 32, 'Canvas2D', 1);
    assert.deepEqual(first.map(l => l.text), [single]);
    await freeze('single', 'default-single', first, 16 * 1.2);

    await select('R105 Inter control');
    const cold = await draw(310, 32, 'Canvas2D', 1);
    assert.deepEqual(cold.map(l => l.text), [single]);
    authoredAuto(node(await doc(), 'inter'), 'Inter');
    await freeze('inter', 'inter-cold', cold, 16 * 1.2);
    if (publicInter) await fulfill(fontRequest, publicInter, 'font/ttf');
    else await b.cdp('Fetch.continueRequest', {requestId: fontRequest});
    await until(() => b.js('window.r105Font'), 'actual Inter registration hash', 15000);
    receipt.registeredInterSha256 = await b.js('window.r105Font');
    assert.equal(receipt.registeredInterSha256, wantedFontHash);
    const warm = await draw(310, 32, 'bundled:inter', 1);
    assert.deepEqual(await doc(), original, 'font-ready was not a document edit');
    const {ascent, descent, leading} = warm[0].metrics;
    const pitch = Math.round(descent - ascent + (leading ?? 0));
    if (publicInter) {
      close(warm[0].advance, 138, 'exact public Inter control advance');
      assert.equal(pitch, 19, 'exact public Inter control pitch');
    }
    await freeze('inter', 'inter-ready', warm, pitch);
    if (verify) {
      assert.notEqual(receipt.cases['inter-ready'].size[0], receipt.cases['inter-cold'].size[0],
        'live width invalidates on a different actual font advance');
      close(warm[0].y - 32, Math.round(-ascent), 'registered face baseline');
    }

    await b.click(await modeAt(1));
    await when('inter', n => n.textGrowth === 'fixed-width', 'Auto height selected by the real Inspector');
    const {box:[left, top]} = await pane();
    await clearDraw();
    await b.click([left + 67, top + 326]);
    await until(() => b.js('document.activeElement.id === "op-ime-input"'), 'real width input');
    await b.key('a', 'KeyA', 2);
    await b.cdp('Input.insertText', {text: '68'});
    await b.key('Enter');
    await when('inter', n => n.width === 68 && !Object.hasOwn(n, 'height'), 'authored W68 and automatic H');
    const wrapped = await draw(310, 32, 'bundled:inter', r112 && publicInter ? 3 : 2, line => line !== single);
    assert.equal(wrapped.map(l => l.text).join('').replace(/\s+/g, ''), single.replace(/\s+/g, ''));
    if (publicInter) assert.deepEqual(wrapped.map(l => l.text.trimEnd()),
      r112 ? ['Text for', 'alignme', 'nt'] : ['Text for', 'alignment'],
      'the fixed-width control uses its expected wrapping policy');
    await freeze('inter', 'inter-wrap-68', wrapped, pitch * wrapped.length, 68);
    await undo();
    await undo();
    await until(async () => equal(await doc(), original), 'restore both Auto axes after the W68 control');

    await select('R105 Hard breaks');
    const multiline = await draw(24, 156, 'Canvas2D', 2);
    assert.deepEqual(multiline.map(l => l.text), hard.split('\n').filter(Boolean));
    close(multiline[1].y - multiline[0].y, 2 * 16 * 1.2, 'painted blank-line pitch');
    await freeze('hard', 'hard-breaks', multiline, 4 * 16 * 1.2);
    const clicked = [multiline[0].screen[0] + 20 * multiline[0].scale,
      multiline[0].screen[1] - 7 * multiline[0].scale];
    await b.click(clicked);
    await b.click(clicked, {clicks: 2});
    await until(() => b.js('document.activeElement.id === "op-ime-input"'), 'inline text edit via actual double-click');
    await clearDraw();
    await b.key('a', 'KeyA', 2);
    const [firstEditLine, , lastEditLine] = edited.split('\n');
    await b.cdp('Input.insertText', {text: firstEditLine});
    await b.key('Enter');
    await b.key('Enter');
    await b.cdp('Input.insertText', {text: lastEditLine});
    await when('hard', n => n.content === edited, 'actual text input updated the document');
    await select('R105 Hard breaks');
    const changed = await draw(24, 156, 'Canvas2D', 2, line => line === firstEditLine || line === lastEditLine);
    assert.deepEqual(changed.map(l => l.text), edited.split('\n').filter(Boolean));
    authoredAuto(node(await doc(), 'hard'));
    await freeze('hard', 'after-typing', changed, 3 * 16 * 1.2);
    if (verify) assert(receipt.cases['after-typing'].size[0] > receipt.cases['hard-breaks'].size[0]);

    const saveStart = b.events.length;
    await b.click(mid(await until(() => by(43540), 'File menu button')));
    await b.click(mid(await until(async () => (await surface()).find(e => e.role === 'menuitem' && e.label === 'Save'), 'File Save')));
    const saved = await until(() => b.events.slice(saveStart).find(e => e.method === 'Network.responseReceived' &&
      new URL(e.params.response.url).pathname === '/api/file/save'), 'Save receipt');
    assert.equal(saved.params.response.status, 200);
    const disk = JSON.parse(await readFile(file, 'utf8'));
    for (const [id, family] of [['single'], ['hard'], ['inter', 'Inter']]) authoredAuto(node(disk, id), family);
    assert.equal(node(disk, 'hard').content, edited);
    receipt.disk = {automaticFieldsPreserved: true, editedContent: node(disk, 'hard').content};
    assert.deepEqual(failures, []);
    assert.equal(sha(await readFile(wasm)), receipt.wasmSha256, 'served package was replaced during replay');
    await record();
  } finally {
    clearInterval(pump);
    await b.cdp('Fetch.disable');
  }
}), fixturePath);
console.log(JSON.stringify(Object.fromEntries(Object.entries(receipt.cases).map(([name, data]) => [name, data.size]))));
