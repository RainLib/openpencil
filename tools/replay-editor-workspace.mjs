#!/usr/bin/env node
// Disposable Chrome + only a loopback OpenPencil daemon. No user browser
// profile, document credentials or automation dependency is involved.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {firstBoardOrigin, screensContain} from './replay-editor-pixels.mjs';

const [, , rawUrl, output, variant = 'r1'] = process.argv;
const url = new URL(rawUrl);
assert.equal(url.hostname, '127.0.0.1', 'Use a disposable loopback daemon with a copy of the fixture');
assert.ok(output, 'Usage: replay-editor-workspace.mjs URL OUTPUT_DIR [r1|baseline]');
assert.ok(['r1', 'baseline'].includes(variant));
const browser = process.env.OPENPENCIL_CHROME_BIN ?? [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome', '/usr/bin/chromium',
].find(existsSync);
assert.ok(browser, 'Set OPENPENCIL_CHROME_BIN');
await mkdir(output, {recursive: true});
const profile = await mkdtemp(join(tmpdir(), 'op-r1-browser-'));
const chrome = spawn(browser, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
  '--disable-component-update', '--disable-sync', '--enable-unsafe-swiftshader', '--lang=en-US',
  'about:blank',
], {stdio: 'ignore'});
let ws;

async function until(fn, description, timeout = 20000) {
  const deadline = Date.now() + timeout;
  do {
    const value = await fn();
    if (value) return value;
    await wait(50);
  } while (Date.now() < deadline);
  throw Error(`Timed out: ${description}`);
}

try {
  const port = await until(async () => {
    try { return (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0]; }
    catch { return null; }
  }, 'isolated Chrome debugger');
  const [page] = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, {once: true});
    ws.addEventListener('error', reject, {once: true});
  });
  let next = 0;
  const pending = new Map();
  const events = [];
  ws.addEventListener('message', ({data}) => {
    const entry = JSON.parse(data);
    if (entry.method === 'Page.fileChooserOpened' || entry.method === 'Network.responseReceived') events.push(entry);
    const request = pending.get(entry.id);
    if (!request) return;
    pending.delete(entry.id);
    if (entry.error) request.reject(Error(JSON.stringify(entry.error)));
    else request.resolve(entry.result);
  });
  const cdp = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++next;
    pending.set(id, {resolve, reject});
    ws.send(JSON.stringify({id, method, params}));
  });
  const evalJs = async (expression) => {
    const r = await cdp('Runtime.evaluate', {expression, returnByValue: true, awaitPromise: true});
    if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const shot = async (name) => {
    const {data} = await cdp('Page.captureScreenshot', {format: 'png'});
    await writeFile(join(output, `${name}.png`), Buffer.from(data, 'base64'));
    return data;
  };
  const doc = async () => (await fetch(new URL('api/mcp/document', url))).json();
  const pointer = (type, x, y, button = 'none', modifiers = 0) => cdp('Input.dispatchMouseEvent', {
    type, x, y, button, modifiers, clickCount: type === 'mouseMoved' ? 0 : 1,
  });
  const click = async (x, y, modifiers = 0) => {
    await pointer('mouseMoved', x, y);
    await pointer('mousePressed', x, y, 'left', modifiers);
    await pointer('mouseReleased', x, y, 'left', modifiers);
  };
  const key = async (key, code, modifiers = 0) => {
    const windowsVirtualKeyCode = {'Enter': 13, 'Escape': 27, ' ': 32, 'Tab': 9, 'ArrowRight': 39}[key] ?? key.toUpperCase().charCodeAt(0);
    for (const type of ['rawKeyDown', 'keyUp']) {
      await cdp('Input.dispatchKeyEvent', {type, key, code, modifiers, windowsVirtualKeyCode});
    }
  };
  const lookup = (id) => evalJs(`(() => {
    const node = document.querySelector('[data-op-a11y-id="${id}"]');
    if (!node) return null;
    const bounds = node.dataset.opBounds?.split(',').map(Number);
    return {id: ${id}, label: node.getAttribute('aria-label'), bounds,
      pressed: node.getAttribute('aria-pressed')};
  })()`);
  const focus = (id) => evalJs(`document.querySelector('[data-op-a11y-id="${id}"]').focus()`);
  const active = () => evalJs(`document.activeElement.dataset.opA11yId ?? document.activeElement.id`);
  const layerByLabel = label => until(() => evalJs(`(() => {
    const selected = [...document.querySelectorAll('[role=treeitem]')].find(e =>
      e.getAttribute('aria-label') === ${JSON.stringify(label)});
    return selected?.dataset.opA11yId;
  })()`), `visible layer ${label}`);
  const overlaps = (a,b) => a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
  const waitPressed = (id, pressed) => until(async () => (await lookup(id))?.pressed === String(pressed), `control ${id} pressed=${pressed}`);
  const centers = async (id) => {
    const {bounds: [x, y, endX, endY]} = await lookup(id);
    return [(x + endX) * 0.5, (y + endY) * 0.5];
  };
  const media = (reduce) => cdp('Emulation.setEmulatedMedia', {
    features: [{name:'prefers-color-scheme',value:'dark'}, {name:'prefers-reduced-motion',value:reduce ? 'reduce' : 'no-preference'}],
  });
  const collect = async () => Object.fromEntries(await Promise.all([
    ['sidebar',3010],['layersTab',1011],['chatTab',1010],['slidesTab',1012],['collapseInspector',2010],
    ['tree',1000],['canvas',4000],['toolbar',3000],['chat',7000],['inspector',2000],['header',5000],['status',6000],['goodies',42100],['dashboard',43100],
  ].map(async ([name,id]) => [name,await lookup(id)])));
  const armRailTrace = () => evalJs(`(() => {
    const start = performance.now();
    const frames = [];
    window.opR1RailTrace = frames;
    const sample = () => {
      const now = performance.now();
      const bounds = (id) => document.querySelector('[data-op-a11y-id="'+id+'"]')?.dataset.opBounds?.split(',').map(Number);
      const rail = bounds(3010), composer = bounds(7000);
      if (rail && composer) frames.push({t:Math.round(now-start),rail,composer,focus:document.activeElement.dataset.opA11yId ?? document.activeElement.id});
      if (now-start < 420) requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
  })()`);

  await cdp('Page.enable');
  await cdp('Network.enable');
  const evidence = [];
  for (const [width, height] of [[1298, 1029], [820, 760]]) {
    await cdp('Emulation.setDeviceMetricsOverride', {width, height, deviceScaleFactor: 2, mobile:false});
    await media(false);
    await cdp('Page.navigate', {url: url.href});
    await until(async () => {
      try { return await lookup(4000); } catch { return false; }
    }, 'wasm CanvasKit editor');
    const viewport = await evalJs(`({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,scale:visualViewport.scale,
      dark:matchMedia('(prefers-color-scheme: dark)').matches, backing:document.querySelector('canvas').width})`);
    assert.deepEqual(viewport, {width,height,dpr:2,scale:1,dark:true,backing:width*2});
    const measurements = {viewport};
    const pause = () => wait(300);
    // Align the first board to the recorded public coordinate using real
    // pixels. The 820 px case uses the product's Fit command instead.
    if (width === 1298) {
      const findBoard = async () => firstBoardOrigin((await cdp('Page.captureScreenshot',{format:'png'})).data,2);
      const [x,y] = await until(findBoard, 'first editable board appears at native zoom');
      const [dx,dy] = [330-x,230-y];
      await pointer('mouseMoved', 700, 460);
      await pointer('mousePressed', 700, 460, 'middle');
      // CDP requires the held buttons mask on move.
      await cdp('Input.dispatchMouseEvent', {type:'mouseMoved', x:700+dx, y:460+dy, button:'middle', buttons:4});
      await pointer('mouseReleased', 700+dx, 460+dy, 'middle');
      await pause();
      measurements.boardOrigin = await findBoard();
      // A 1 CSS px tolerance on each axis covers the raster edge's antialiasing.
      assert.ok(measurements.boardOrigin?.every((value,i) => Math.abs(value-[330,230][i]) <= 1),
        `same editable world anchor as the reference, found ${measurements.boardOrigin}`);
    } else {
      await key('1','Digit1',8);
    }
    await pause();
    await shot(`${variant}-${width}-layers`);
    // The existing fixture includes two pages and one expanded frame; its
    // Rectangle is the fourth list row. A real Inspector must appear.
    const tree = (await lookup(1000))?.bounds;
    await click((tree?.[0] ?? 8) + 84, tree ? tree[1] + 178 : 274);
    await pause();
    if (!(await lookup(2000))) {
      await click(92,274);
      await pause();
    }
    assert.ok(await lookup(2000), 'Selecting the fixture must open the actual inspector');
    await pointer('mouseMoved', width * 0.5, height * 0.7);
    await pause();
    await shot(`${variant}-${width}-selected`);
    if (variant === 'baseline') {
      evidence.push({...measurements, ...await collect()});
      continue;
    }
    measurements.open = await collect();
    assert.ok(!overlaps(measurements.open.chat.bounds, measurements.open.tree.bounds));
    assert.ok(!overlaps(measurements.open.chat.bounds, measurements.open.inspector.bounds));
    const sidebarBefore = await centers(3010);
    const assetsX = width - 112 + 9;
    const assetsY = 16;
    await shot(`r1-${width}-hover-rest`);
    await pointer('mouseMoved', assetsX, assetsY);
    await wait(50);
    const intermediate = await shot(`r1-${width}-hover-mid`);
    await wait(180);
    const settled = await shot(`r1-${width}-hover-end`);
    assert.notEqual(intermediate, settled, 'Chrome paints through the measured hover interval');

    await focus(5000);
    await key('Tab', 'Tab');
    const firstHeaderAction = await until(async () => {
      const target = await active();
      return ['43540', '43100'].includes(target) && target;
    }, 'Tab reaches the first visible header control');
    if (firstHeaderAction === '43540') {
      assert.ok(await lookup(43540), 'The new File trigger is a real control before Dashboard');
      await key('Tab', 'Tab');
    }
    await until(async () => await active() === '43100', 'Tab reaches the visible Dashboard action');
    if (width === 1298) {
      await key('Enter', 'Enter');
      await until(async () => !!(await lookup(43101)) && !(await lookup(42100)),
        'Dashboard owns the modal accessibility tree');
      await key('Escape','Escape');
      await until(async () => !(await lookup(43101)) && (await active()) === '43100',
        'Dashboard returns focus to its trigger after closing');
    }
    await key('Tab', 'Tab');
    await until(async () => await active() === '42100', 'Tab reaches the visible Goodies action');
    if (width === 1298) {
      await key('Enter', 'Enter');
      await until(async () => !!(await lookup(42101)) && !(await lookup(43100)),
        'Goodies owns the modal accessibility tree once Dashboard closes');
      await key('Escape','Escape');
      await until(async () => !(await lookup(42101)) && (await active()) === '42100',
        'Goodies returns focus to its own trigger');
    }
    await key('Tab', 'Tab');
    // Current builds expose Play as a real, visible keyboard stop in the
    // title bar. Keep the legacy replay usable with a pre-Play package too.
    if (await lookup(1021)) {
      await until(async () => await active() === '1021', 'Tab reaches the visible presentation action');
      measurements.presentationFocusAfterGoodies = await lookup(1021);
      await key('Tab', 'Tab');
    }
    await until(async () => await active() === '3010', 'Tab reaches the visible sidebar toggle');
    await armRailTrace();
    await key('Enter','Enter');
    await waitPressed(3010,false);
    assert.equal(await active(), '3010', 'focus returns to the moved sidebar toggle');
    assert.equal(await lookup(1000), null);
    await until(async () => (await centers(3010))[0] === 26, 'sidebar finishes its measured move');
    assert.ok((await centers(3010))[0] < sidebarBefore[0]);
    await pause();
    measurements.closeTrace = await evalJs('window.opR1RailTrace');
    assert.ok(measurements.closeTrace.some(({rail}) => rail[0] > 12 && rail[0] < measurements.open.sidebar.bounds[0]),
      'Normal-motion browser must publish an intermediate rail hit box');
    measurements.closed = await collect();
    if (width === 1298) {
      assert.ok(!overlaps(measurements.closed.chat.bounds, measurements.closed.status.bounds));
    } else {
      // R94 matched Pen's narrow dock above the percentage button. Exercise
      // the actual pointer hit where the polygons overlap, not a false
      // no-overlap rule that would move the entire toolbar away from Pen.
      const zoom = await lookup(43510);
      const [x,y,,bottom] = zoom.bounds;
      const point = [x+5,(y+bottom)*.5];
      const [l,t,r,b] = measurements.closed.chat.bounds;
      assert.ok(point[0]>l && point[0]<r && point[1]>t && point[1]<b);
      await click(...point);
      assert.equal((await lookup(43510)).label, zoom.label);
      assert.equal(await lookup(43511), null);
      measurements.coveredZoom = { point, focus:await active(), unchanged:zoom.label };
      assert.notEqual(measurements.coveredZoom.focus, 'op-ime-input', 'blank dock cannot focus the draft');
      await click(l+200,(t+b)*.5);
      await until(async()=>await active()==='op-ime-input','the actual editable field takes focus');
      await key('Escape', 'Escape');
    }
    await pointer('mouseMoved', width / 2, height * 0.7);
    await wait(50);
    await shot(`r1-${width}-closed`);
    await click(...await centers(3010));
    await waitPressed(3010,true);

    await focus(2010);
    await key(' ','Space');
    await waitPressed(2010,false);
    assert.equal(await lookup(2000), null);
    assert.equal(await active(), '2010', 'collapse restores focus to the disclosure');
    await key('Enter','Enter');
    await waitPressed(2010,true);
    assert.ok(await lookup(2000));

    await click(...await centers(1010));
    await waitPressed(1010,true);
    assert.equal(await lookup(1000), null, 'Layers does not remain accessible under Chat');
    await until(async () => await active() === 'op-ime-input', 'Chat tab gives the composer IME focus');
    await cdp('Input.insertText', {text: 'R1 editable draft'});
    await pause();
    await shot(`r1-${width}-chat`);
    measurements.chat = await collect();
    await focus(1011);
    await key('Enter','Enter');
    await waitPressed(1011,true);
    await until(async () => await active() !== 'op-ime-input', 'Layers releases the composer focus');

    await key('f','KeyF',4);
    const imeOwnsFocus = () => evalJs('document.activeElement?.id === "op-ime-input"');
    await until(imeOwnsFocus, 'find takes actual IME focus');
    await cdp('Input.insertText',{text:'square-card'});
    await key('Enter','Enter');
    await until(async () => !(await imeOwnsFocus()), 'find returns focus');
    assert.ok(await lookup(2000));

    await media(true);
    await pointer('mouseMoved', assetsX, assetsY);
    await pause();
    assert.ok(await evalJs(`matchMedia('(prefers-reduced-motion: reduce)').matches`));
    await shot(`r1-${width}-reduced-motion`);
    await focus(3010);
    await armRailTrace();
    await key('Enter', 'Enter');
    await waitPressed(3010,false);
    await until(async () => (await centers(3010))[0] === 26, 'reduced-motion sidebar click');
    await pause();
    measurements.reducedTrace = await evalJs('window.opR1RailTrace');
    assert.equal(measurements.reducedTrace.filter(({rail}) => rail[0] > 12 && rail[0] < measurements.open.sidebar.bounds[0]).length, 0);
    await key('Enter', 'Enter');
    await waitPressed(3010,true);
    if (width === 820) {
      const reachPage = (index) => until(async () => (await doc()).activePageIndex === index, `daemon receipt for page ${index}`);
      const clickPage = async (index) => {
        const {bounds:[left,,,bottom]} = await lookup(1000);
        // The two-page fixture fits in the workbench's actual Pages footer,
        // below the independently scrolling Layers tree.
        const count = (await doc()).document.pages.length;
        assert.equal(count, 2);
        await click(left + 80, bottom - 8 - (count - index - .5) * 32);
      };
      await clickPage(1);
      await reachPage(1);
      await shot('r1-820-empty-page');
      await clickPage(0);
      await reachPage(0);
      assert.equal((await doc()).scenario, 'slides');

      // No-selection Play now starts at the nearest visible slide. Select
      // the actual white frame to make this two-slide sequence deterministic.
      await click(...await centers(await layerByLabel('Frame 1')));
      await until(async()=> (await lookup(2000))?.label==='Frame','Frame 1 selected before Play');
      await click(width - 34, 26);
      await until(async () => !(await lookup(3010)) && !(await lookup(7000)) &&
        !(await lookup(42100)) && !(await lookup(43100)), 'editor-only accessibility stops hidden in Play');
      await pause();
      const first = await shot('r1-820-play-one');
      await key(' ','Space');
      await pause();
      const second = await shot('r1-820-play-two');
      assert.ok(screensContain(first,[255,255,255]), 'Play starts on the white board');
      assert.ok(screensContain(second,[40,55,94]), 'Next slide paints the blue board');
      await key('Escape','Escape');
      await waitPressed(3010,true);
      assert.equal((await doc()).scenario, 'slides');
      await shot('r1-820-play-return');

      const copy = process.env.OPENPENCIL_R1_DOCUMENT_COPY;
      if (copy) {
        // Import on the existing empty page so the sampled pixels belong
        // to the SVG and no authored slide is touched by the import.
        await clickPage(1);
        await reachPage(1);
        const svgPath = join(profile, 'r1-import.svg');
        await writeFile(svgPath, '<svg xmlns="http://www.w3.org/2000/svg" width="90" height="60"><rect x="0" y="0" width="90" height="60" fill="#04b788"/></svg>');
        await cdp('Page.setInterceptFileChooserDialog', {enabled:true});
        const pickFile = async (file, start, description) => {
          const chooser = await until(() => events.slice(start).find(e => e.method === 'Page.fileChooserOpened'), description);
          await cdp('DOM.setFileInputFiles', {backendNodeId: chooser.params.backendNodeId, files:[file]});
        };
        // Follow the visible rail and the animated import row's actual bounds
        // instead of assuming a particular primitive menu's row height.
        const beforeImport = events.length;
        await click(...await centers(71000));
        await until(async () => {
          const bounds = (await lookup(71001))?.bounds;
          return bounds && bounds[2] - bounds[0] >= 185.8;
        }, 'Primitives menu reaches its stable bounds');
        await click(...await centers(71105));
        await pickFile(svgPath, beforeImport, 'SVG import from the primitives rail');
        await until(async () => (await lookup(2000))?.label === 'Frame', 'import selects an editable viewport frame');
        const imported = await until(async () => {
          const page = (await doc()).document.pages[1];
          return page.children.find(item => item.name === 'r1-import.svg' && item.type === 'frame');
        }, 'daemon receives the editable SVG tree');
        assert.equal(imported.children[0].type, 'rectangle');
        await shot('r1-820-import-at-editor-zoom');
        // Play now restores the editor's fit zoom. On the narrow viewport
        // the selected SVG can be smaller than the screenshot sampling grid.
        // Invoke the real Zoom to Selection action before checking its fill.
        await key('2', 'Digit2', 8);
        const importShot = await until(async () => {
          const {data} = await cdp('Page.captureScreenshot', {format:'png'});
          return screensContain(data, [4,183,136], 8) && data;
        }, 'selected SVG paints after Zoom to Selection');
        await writeFile(join(output, 'r1-820-import.png'), Buffer.from(importShot, 'base64'));
        await clickPage(0);
        await reachPage(0);

        // The copy is explicitly the daemon's disposable bound document.
        // Read only that path, and select it through the real file chooser.
        const rectX = (value) => value.pages[0].children[0].children[0].x;
        const old = rectX(JSON.parse(await readFile(copy, 'utf8')));
        await click(...await centers(await layerByLabel('Rectangle')));
        await until(async () => (await lookup(2000))?.label === 'Rect', 'actual rectangle selection');
        await key('ArrowRight', 'ArrowRight');
        // Current builds publish the same targets the shared File view paints.
        // The historical R1 bundle still has only the old anchor and row metrics.
        const clickFileAction = async (id, legacyY) => {
          const center = ({bounds: [x0,y0,x1,y1]}) => [(x0+x1)/2, (y0+y1)/2];
          const trigger = await lookup(43540);
          if (trigger) {
            await click(...center(trigger));
            const row = await until(() => lookup(id), 'File menu action');
            await click(...center(row));
          } else {
            await click(32, 26);
            await click(80, legacyY);
          }
        };
        await clickFileAction(43564, 46 + 6 + 120 + 9 + 15);
        await until(() => events.find(e => e.params?.response?.url === new URL('api/file/save', url).href && e.params.response.status === 200), 'save HTTP receipt');
        const saved = await until(async () => {
          const file = JSON.parse(await readFile(copy,'utf8'));
          return rectX(file) === old + 1 && file.editorMeta?.scenario === 'slides' && file;
        }, 'edited .op persisted with deck metadata');
        assert.ok(saved.pages[1].children.some(item => item.name === 'r1-import.svg' && item.children.length === 1));
        const beforeOpen = events.length;
        await clickFileAction(43563, 46 + 6 + 90 + 15);
        await pickFile(copy, beforeOpen, 'Open file chooser');
        await until(async () => !!(await lookup(1000)) && !(await lookup(2000)), 'reopened file returns to the workspace');
        await shot('r1-820-reopened');
        measurements.file = {beforeX:old, persistedX:rectX(saved), pages:saved.pages.length,
          scenario:saved.editorMeta.scenario, editableSvg:imported.children[0].type};
      }
    }
    evidence.push(measurements);
  }
  await writeFile(join(output, `${variant}.json`), JSON.stringify(evidence,null,2) + '\n');
  console.log(`${variant} replay passed at both widths`);
} finally {
  ws?.close();
  chrome.kill();
  await Promise.race([new Promise((resolve) => chrome.once('exit',resolve)),wait(2000)]);
  await rm(profile,{recursive:true,force:true});
}
