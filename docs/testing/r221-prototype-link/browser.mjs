#!/usr/bin/env node
// R221: real CDP pointer/keyboard input on a new managed loopback daemon.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdir, readFile, writeFile} from 'node:fs/promises';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {until, withChrome} from '../../../tools/replay-layer-tree-browser.mjs';
import {screenPng} from '../../../tools/replay-editor-pixels.mjs';
import {get, withDaemon} from '../r60-slides-rail/harness.mjs';
import {inspect, SAVE, sha} from './inspect.mjs';

const [candidate, output] = process.argv.slice(2);
assert(candidate && output && process.env.OPENPENCIL_REPLAY_DAEMON,
  'Usage: OPENPENCIL_REPLAY_DAEMON=/path/to/op-host-web-server node browser.mjs CANDIDATE_BUNDLE NEW_OUT');
const bundle = resolve(candidate), out = resolve(output);
await mkdir(out); // Refuse to reuse an evidence directory or touch existing documents.
process.env.OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER = '0';
const assets = new URL('../r141-prototype-canvas-reference/', import.meta.url);
const seed = fileURLToPath(new URL('two-screen.op', assets));
const verify = fileURLToPath(new URL('verify.mjs', assets));
const seedHash = sha(await readFile(seed));
const binary = join(bundle, 'op_host_web_bg.wasm');
const wasm = sha(await readFile(binary));
execFileSync(process.execPath, [verify, seed, 'baseline']);

const PAGE = ['Page A', 'Page B'];
const PAGE_ID = ['r141-page-a', 'r141-page-b'];
const SOURCE = 'r141-go-b';
const NEW_GRIP = 'Drag prototype link · On tap';
const GRIP = 'Retarget prototype link · On tap';
const DEST = 'Drop target · Page B / B · /b';
const LINKED = 'Linked screen · Page B / B · /b';
const center = ([l, t, r, b]) => [(l + r) / 2, (t + b) / 2];
const screen = (doc, i) => doc.pages[i].children[0];
const hotspot = (doc, i) => screen(doc, i).children[0];
const rgb = {A: [[27, 79, 119], [247, 198, 94]], B: [[116, 45, 86], [127, 224, 203]]};

function bounds(image, color, dpr, clip = [12, 50, image.width / dpr - 13, image.height / dpr - 13]) {
  let l = image.width, t = image.height, r = -1, b = -1, count = 0;
  for (let y = Math.ceil(clip[1]) * dpr; y <= Math.floor(clip[3]) * dpr; y += dpr) {
    for (let x = Math.ceil(clip[0]) * dpr; x <= Math.floor(clip[2]) * dpr; x += dpr) {
      if (!image.pixel(x, y).every((channel, i) => Math.abs(channel - color[i]) <= 1)) continue;
      l = Math.min(l, x); t = Math.min(t, y); r = Math.max(r, x); b = Math.max(b, y); count++;
    }
  }
  return count > 120 ? [l, t, r, b].map(x => x / dpr) : null;
}

function paintedHotspot(image, name, dpr) {
  const [surface, fill] = rgb[name];
  const frame = bounds(image, surface, dpr);
  // The Inspector's fill swatch uses the exact same color as the selected
  // artwork. Only pixels inside the independently painted Frame count.
  return {frame, cta: frame && bounds(image, fill, dpr, frame)};
}

function pixelDelta(a, b, rect, dpr) {
  let changed = 0;
  for (let y = Math.max(0, Math.ceil(rect[1] * dpr)); y < Math.min(a.height, rect[3] * dpr); y++) {
    for (let x = Math.max(0, Math.ceil(rect[0] * dpr)); x < Math.min(a.width, rect[2] * dpr); x++) {
      if (a.pixel(x, y).some((value, i) => Math.abs(value - b.pixel(x, y)[i]) > 18)) changed++;
    }
  }
  return changed;
}

function observeTrusted() {
  window.r221Events = [];
  for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'gotpointercapture',
    'lostpointercapture', 'mousedown', 'mouseup', 'blur', 'visibilitychange', 'keydown']) {
    addEventListener(type, e => {
      if (e.isTrusted && (type !== 'pointermove' || e.buttons & 1)) {
        window.r221Events.push({type, xy: 'clientX' in e ? [e.clientX, e.clientY] : null,
          tag: e.target?.tagName, buttons: e.buttons ?? null, pointerId: e.pointerId ?? null,
          key: e.key ?? null, stamp: e.timeStamp});
      }
    }, true);
  }
}

async function session(browser, base, file, view, dir, cold = false) {
  const url = new URL(base), [w, h, dpr] = view;
  assert(url.protocol === 'http:' && url.hostname === '127.0.0.1' && url.port && url.port !== '4336' && !/^431[0-8]$/.test(url.port));
  const originalBytes = sha(await readFile(file));
  const {paint, allowSave, receipt} = await inspect(browser, base, bundle, wasm, cold);
  await browser.size(...view);
  await browser.cdp('Emulation.setFocusEmulationEnabled', {enabled: true});
  await browser.cdp('Page.addScriptToEvaluateOnNewDocument', {source: `(${observeTrusted})()`});
  assert(!(await browser.cdp('Page.navigate', {url: base + '/?locale=en-US&theme=dark'})).errorText);
  const mod = await until(() => browser.js('document.readyState!=="loading" && (navigator.platform.includes("Mac")?4:2)'), 'editor loaded');
  await until(() => browser.events.some(e => e.method === 'Network.responseReceived'
    && e.params.response.url === base + '/pkg/op_host_web_bg.wasm' && e.params.response.status === 200), 'browser used the candidate Wasm');
  assert.deepEqual(await browser.js('[innerWidth,innerHeight,devicePixelRatio]'), view);
  const doc = async () => {
    const live = (await get(base, '/api/mcp/document')).document;
    delete live.editorMeta;
    return live;
  };
  const selection = () => get(base, '/api/mcp/selection');
  const rows = () => browser.js(`[...document.querySelectorAll('[data-op-a11y-id][data-op-bounds]')].map(e=>({
    id:Number(e.dataset.opA11yId), label:e.getAttribute('aria-label'), role:e.getAttribute('role'),
    selected:e.getAttribute('aria-selected'), expanded:e.getAttribute('aria-expanded'), pressed:e.getAttribute('aria-pressed'),
    box:e.dataset.opBounds.split(',').map(Number)
  })).filter(r=>r.box[2]>r.box[0]&&r.box[3]>r.box[1])`);
  const lookup = async (label, role) => (await rows()).find(r => (r.label === label || r.id === label) && (!role || r.role === role));
  const visible = (label, role) => until(() => lookup(label, role), 'visible ' + label, 12000);
  const click = async (label, role) => { await browser.click(center((await visible(label, role)).box)); await browser.stable(); };
  const sidebar = async open => {
    const pressed = String(open);
    const toggled = (await visible(1022, 'button')).pressed !== pressed;
    if (toggled) await click(1022, 'button');
    await until(async () => (await lookup(1022, 'button'))?.pressed === pressed, 'sidebar ' + (open ? 'open' : 'closed'));
    // The toggle state precedes the 150 ms slide. The paint tap can still
    // report a transient or offscreen Pages row during that transition.
    if (toggled) { await delay(150); await browser.stable(); }
  };
  const text = async () => (await paint()).filter(([, , x, y]) => x >= w - 300 && y >= 48 && y < h - 9);
  const findText = async label => (await text()).find(r => typeof label === 'string' ? r[0].trim() === label : label.test(r[0].trim()));
  const painted = label => until(() => findText(label), 'Inspector paint ' + label, 7000);
  const clickText = async label => {
    const [, , x, y] = await painted(label);
    await browser.click([x + 4, y - 4]); await browser.stable();
  };
  const reveal = async () => {
    // In compact chrome, Layers and the Inspector deliberately share space.
    if (!await lookup(2010, 'button')) await sidebar(false);
    const header = await visible(2010, 'button');
    if (header.expanded === 'false') await click(2010, 'button');
    await painted('Context');
    if (!await findText('Motion & Interactions')) await clickText('Context');
    if (!await findText('+ Add interaction')) await clickText('Motion & Interactions');
    await painted('+ Add interaction');
  };
  const select = async label => {
    await sidebar(true);
    await click(label, 'treeitem');
    await until(async () => (await lookup(label, 'treeitem'))?.selected === 'true', 'selected ' + label);
  };
  const pagePoint = async i => {
    const row = await until(async () => {
      const list = (await paint()).filter(([, , x, y]) => x >= 8 && x < Math.min(350, w / 2) && y >= 50 && y < h);
      const header = list.find(r => r[0].trim() === 'Pages');
      return header && list.find(r => r[0].trim() === PAGE[i] && r[3] > header[3]);
    }, 'painted document page ' + PAGE[i]);
    return [row[2] + 10, row[3] - 4];
  };
  const page = async i => {
    await sidebar(true);
    const point = await pagePoint(i);
    const before = (await paint()).filter(row => ['Pages', ...PAGE].includes(row[0].trim()));
    await browser.click(point);
    try {
      await visible(i === 0 ? 'A' : 'B', 'treeitem');
    } catch (error) {
      await capture(`page-${i}-failure`);
      await writeFile(join(dir, `page-${i}-failure.json`), JSON.stringify({
        point, before, after: (await paint()).filter(row => ['Pages', ...PAGE].includes(row[0].trim())),
        selected: await selection(), ui: await rows(),
      }, null, 2));
      throw error;
    }
    // A coalesced page change plus new selection is one mirror POST, but the
    // daemon clears selection when it changes pages. Let the actual page click
    // reach the daemon before selecting a layer. Do not prime it via an API write.
    await until(async () => (await selection()).activePageId === PAGE_ID[i], 'daemon observed ' + PAGE[i]);
  };
  const register = async i => {
    await select(i === 0 ? 'A' : 'B'); await reveal(); await clickText('Mark as screen');
    const path = i === 0 ? '/' : '/b';
    await until(async () => screen(await doc(), i).screen === path, 'registered ' + path);
    await painted('Screen: ' + path);
  };
  const capture = async tag => {
    await browser.stable();
    const png = await browser.shot(), image = screenPng(png);
    assert.deepEqual([image.width, image.height], [w * dpr, h * dpr]);
    if (tag) await writeFile(join(dir, tag + '.png'), Buffer.from(png, 'base64'));
    return image;
  };
  const centerLayer = async () => {
    await browser.key('@', 'Digit2', 8); // Zoom to selection.
    await browser.key('0', 'Digit0', mod); // Real Reset zoom at the work area center.
    await browser.stable();
  };
  const handle = async label => {
    await centerLayer();
    if (!await lookup(label)) {
      const inspector = await lookup(2010, 'button');
      if (inspector?.expanded === 'true') await click(2010, 'button');
      await centerLayer();
    }
    return visible(label);
  };
  const play = async prefix => {
    const before = await doc(), original = sha(await readFile(file));
    await click('Preview', 'button'); await visible('Exit preview', 'button');
    const states = [];
    const stage = async (name, tag) => {
      const painted = await until(async () => {
        const image = await capture();
        const {frame, cta} = paintedHotspot(image, name, dpr);
        const other = bounds(image, rgb[name === 'A' ? 'B' : 'A'][0], dpr);
        return frame && cta && !other && {frame, cta};
      }, 'painted Play screen ' + name, 14000);
      await capture(prefix + tag);
      states.push({name, frame: painted.frame, click: center(painted.cta)});
      return painted;
    };
    const a = await stage('A', 'play-a');
    const blank = [center(a.frame)[0], a.frame[1] + (a.cta[1] - a.frame[1]) / 2];
    await browser.click(blank); await delay(1200);
    const blankResult = await capture();
    assert(bounds(blankResult, rgb.A[0], dpr) && !bounds(blankResult, rgb.B[0], dpr), 'blank A background does not navigate');
    await browser.click(center(a.cta));
    const b = await stage('B', 'play-b');
    await browser.click(center(b.cta));
    await stage('A', 'play-return');
    await browser.key('Escape'); await visible('Preview', 'button');
    assert.deepEqual(await doc(), before, 'Play does not author or repair a route');
    assert.equal(sha(await readFile(file)), original, 'Play does not alter disk');
    return states;
  };

  let result;
  if (cold) {
    await page(0); await select('Go to B'); await handle(GRIP); await visible(LINKED);
    await capture('cold-connection');
    result = {play: await play('cold-')};
    assert.equal(sha(await readFile(file)), originalBytes);
  } else {
    await page(1); await register(1);
    await page(0); await register(0);
    await page(1); await select('Back to A'); await reveal();
    await clickText('+ Add interaction'); await clickText(/^On tap$/i);
    await clickText(/^Navigate(?: to)?$/); await clickText('Go back');
    await until(async () => hotspot(await doc(), 1).events?.onTap?.[0]?.pop === null, 'stored Go back');
    await page(0); await select('Go to B');
    await until(async () => (await selection()).selectedIds.join() === SOURCE, 'daemon observed the selected source');
    const gripRow = await handle(NEW_GRIP), grip = center(gripRow.box);
    const baseline = await doc();
    assert.deepEqual([screen(baseline, 0).screen, screen(baseline, 1).screen], ['/', '/b']);
    assert(!hotspot(baseline, 0).events);
    const source = await capture('source');
    const {frame, cta: gold} = paintedHotspot(source, 'A', dpr);
    assert(gold, 'identifiable selected gold layer inside the painted Frame');
    const distance = Math.hypot(Math.max(gold[0] - grip[0], 0, grip[0] - gold[2]),
      Math.max(gold[1] - grip[1], 0, grip[1] - gold[3]));
    const sourceGeometry = {gripBounds: gripRow.box, frame, gold, distance};
    await writeFile(join(dir, 'source-geometry.json'), JSON.stringify(sourceGeometry, null, 2) + '\n');
    assert(distance > 9 && distance < 33, `painted grip is adjacent to the real source geometry ${JSON.stringify(sourceGeometry)}`);
    const traceBase = await browser.js('r221Events.length');
    const begin = async from => {
      await browser.move(from);
      assert.equal(await browser.js('document.querySelector("canvas").style.cursor'), 'grab');
      await browser.down(from);
      return (await visible(DEST)).box;
    };
    const move = async to => { await browser.move(to, {buttons: 1}); await browser.stable(); };
    const selectionChecks = {};
    const reset = async tag => {
      await until(async () => !await lookup(DEST), 'tray gone after ' + tag);
      await delay(2200); // The daemon document mirror flushes on a two-second tick.
      assert.deepEqual(await doc(), baseline, tag + ' leaves canonical geometry and events unchanged');
      const actual = await capture(tag);
      const {activePageId, selectedIds} = await selection();
      const selectedRows = (await rows()).filter(row => row.role === 'treeitem' && row.selected === 'true').map(row => row.label);
      assert.deepEqual(selectedIds, [SOURCE], tag + ' preserves the mirrored source');
      assert.equal(activePageId, PAGE_ID[0], tag + ' stays on the source page');
      assert.deepEqual(selectedRows, ['Go to B'], tag + ' preserves the live selection');
      selectionChecks[tag] = {activePageId, selectedIds, selectedRows};
      assert.deepEqual(paintedHotspot(actual, 'A', dpr), {frame, cta: gold}, 'no visual movement of the source or its Frame');
    };
    let box = await begin(grip);
    const blank = [grip[0], Math.min(h - 95, Math.max(grip[1] + 100, gold[3] + 55))];
    await move(blank);
    assert(pixelDelta(source, await capture('held-blank'), [blank[0]-5, blank[1]-6, blank[0]+5, blank[1]+5], dpr) > 4,
      'the held connection draws at the physical pointer on blank canvas');
    await browser.up(blank); await reset('empty-drop');
    box = await begin(grip); await move(center(box));
    await browser.key('Escape');
    await until(async () => !await lookup(DEST), 'Escape removes the draft before release');
    await capture('escaped-while-held'); await move(blank); await move(center(box));
    await browser.up(center(box)); await reset('escape-drop');
    box = await begin(grip); await move(center(box));
    // Release over the real Page B navigation row with no preceding move.
    // A stale hover endpoint must not win over the actual pointer-up.
    await browser.up(await pagePoint(1)); await reset('wrong-drop');

    // Headless Chrome can emit lostpointercapture at the first subsequent
    // move after Page.captureScreenshot. Finish the neutral image with Esc
    // so it cannot perturb the real held motion into the destination.
    const neutralBox = await begin(grip);
    const neutral = await capture('held-tray');
    assert.deepEqual((await lookup(DEST))?.box, neutralBox, 'neutral image has a visible target');
    await browser.key('Escape'); await browser.up(grip); await reset('neutral-capture-cancel');

    let beforeRelease;
    try {
      box = await begin(grip);
      assert.deepEqual(box, neutralBox, 'both images measure the same destination');
      await move(center(box));
      const highlighted = await capture('held-valid');
      assert.deepEqual((await lookup(DEST))?.box, box, 'the live destination stays visible while hovered');
      assert(pixelDelta(neutral, highlighted, box, dpr) > 40, 'actual destination hover paints');
      await delay(2200);
      assert.deepEqual(await doc(), baseline, 'held-valid still does not author');
      beforeRelease = await lookup(DEST);
      assert.deepEqual(beforeRelease?.box, box, 'the painted destination survives until release');
      await browser.up(center(box));
      await visible(LINKED);
    } catch (error) {
      await capture('valid-release-failure');
      await writeFile(join(dir, 'valid-release-failure.json'), JSON.stringify({
        release: center(box), beforeRelease, sourceGeometry, selectionChecks,
        afterRelease: (await rows()).filter(row => row.selected === 'true' || [NEW_GRIP, GRIP, DEST, LINKED].includes(row.label)),
        events: hotspot(await doc(), 0).events ?? null,
        console: browser.events.filter(e => ['Runtime.exceptionThrown','Log.entryAdded'].includes(e.method)),
        trusted: await browser.js(`r221Events.slice(${traceBase})`),
      }, null, 2) + '\n');
      throw error;
    }
    await until(async () => hotspot(await doc(), 0).events?.onTap?.[0]?.push === '"/b"', 'canvas creates one navigate action');
    const linked = await doc();
    assert.deepEqual(hotspot(linked, 0).events, {onTap: [{push: '"/b"'}]});
    await capture('committed');
    const retarget = center((await visible(GRIP)).box);
    box = await begin(retarget); await move(center(box)); await browser.up(center(box)); await visible(LINKED);
    assert.deepEqual(await doc(), linked, 'releasing onto the same target is a no-op');
    await browser.key('z', 'KeyZ', mod); await visible(NEW_GRIP);
    await until(async () => !hotspot(await doc(), 0).events, 'single Undo removes the link');
    assert.deepEqual(await doc(), baseline); assert(!await lookup(LINKED)); await capture('undo');
    await browser.key('Z', 'KeyZ', mod | 8); await visible(LINKED);
    await until(async () => hotspot(await doc(), 0).events?.onTap?.[0]?.push === '"/b"', 'single Redo restores the link');
    await capture('redo');
    const trusted = await browser.js(`r221Events.slice(${traceBase})`);
    assert(trusted.some(e => e.type === 'pointerdown' && e.tag === 'CANVAS' && e.xy.every((p, i) => Math.abs(p-grip[i]) <= 1)));
    assert(trusted.some(e => e.type === 'pointerup' && e.tag === 'CANVAS'));
    assert(trusted.some(e => e.type === 'keydown' && e.key === 'Escape'));

    await reveal(); await painted('On tap'); await painted(/^Navigate(?: to)?$/); await painted('/b');
    await clickText('Transition · Default'); await clickText('Fade'); await clickText('ms');
    await browser.key('a', 'KeyA', mod); await browser.cdp('Input.insertText', {text: '800'}); await browser.key('Enter');
    await until(async () => hotspot(await doc(), 0).events?.onTap?.[0]?.push?.transition?.durationMs === 800, 'Inspector Fade 800 ms');
    result = {sourceGeometry, selectionChecks, trusted, play: await play('')};
    assert.equal(sha(await readFile(file)), originalBytes, 'no file write before File Save');
    allowSave();
    const since = browser.events.length;
    await click('File menu', 'button'); await click('Save', 'menuitem');
    const response = await until(() => browser.events.slice(since).find(e => e.method === 'Network.responseReceived'
      && new URL(e.params.response.url).pathname === SAVE), 'browser’s File Save response');
    assert.equal(response.params.response.status, 200);
    const bytes = await readFile(file);
    execFileSync(process.execPath, [verify, file]);
    await writeFile(join(dir, 'saved.op'), bytes);
    result.save = {status: 200, sha256: sha(bytes)};
  }
  return {...result, view, base, network: receipt(), trustedRun: await browser.js('r221Events')};
}

for (const view of [[1100, 760, 2], [760, 760, 2]]) {
  const dir = join(out, view[0].toString());
  await mkdir(dir);
  const run = async (source, cold) => {
    let result;
    // Both harnesses run and clean up their callbacks without forwarding a value.
    await withDaemon(bundle, false, (base, file) => withChrome(async browser => {
      result = await session(browser, base, file, view, dir, cold);
    }), source);
    assert(result, 'disposable session produced a witness');
    return result;
  };
  const authoring = await run(seed, false);
  await writeFile(join(dir, 'authoring.json'), JSON.stringify({wasm, seedHash, ...authoring}, null, 2) + '\n');
  const reopened = await run(join(dir, 'saved.op'), true);
  await writeFile(join(dir, 'cold-open.json'), JSON.stringify({wasm, seedHash, ...reopened}, null, 2) + '\n');
}
assert.equal(sha(await readFile(seed)), seedHash);
assert.equal(sha(await readFile(binary)), wasm);
