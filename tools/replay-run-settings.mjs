#!/usr/bin/env node
// Replay R4 through mouse/key/IME on the product CanvasKit host. Only the
// models GET is a controlled catalog; the daemon and canvas are unmodified.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {copyFile, mkdir, mkdtemp, readFile, realpath, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as wait} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';

const [, , output, bundlePath, daemonPath = 'target/debug/op-host-web-server'] = process.argv;
assert.ok(output && bundlePath, 'Usage: replay-run-settings.mjs OUTPUT_DIR STAGED_BUNDLE_DIR [DAEMON_BIN]');
const browser = process.env.OPENPENCIL_CHROME_BIN ?? [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome', '/usr/bin/chromium',
].find(existsSync);
assert.ok(browser, 'Set OPENPENCIL_CHROME_BIN to a Chrome binary');
const repo = fileURLToPath(new URL('..', import.meta.url));
const bundle = await realpath(bundlePath);
assert.ok(existsSync(join(bundle, 'op_host_web_bg.wasm')), 'Use a wasm-bindgen --target web bundle');
await mkdir(output, {recursive: true});
const scratch = await mkdtemp(join(tmpdir(), 'op-r4-browser-'));
const TRIGGER = 43000, ROOT = 43001, CHILD = 43002, SEARCH = 43003;
const COUNT1 = 43011, COUNT2 = 43012, COUNT3 = 43013, WHOLE = 43021, EXPLORE = 43022;
const RESET = 43023, OFF = 43030, SLOT_B = 43041, EMBER = 44002, LEGACY = 44003;
const IME = 'op-ime-input';
const fixtureCatalog = [
  {provider:'codex-cli', value:'builtin:fixture:alpha:atlas', builtinProviderId:'fixture:alpha',
    displayName:'Fixture Atlas', providerDisplayName:'Loopback R4'},
  {provider:'codex-cli', value:'builtin:fixture:beta:ember', builtinProviderId:'fixture:beta',
    displayName:'Fixture Ember', providerDisplayName:'Loopback R4'},
  'legacy-fixture',
];
let daemon, chrome, socket;

async function until(fn, description, timeout = 15000) {
  const deadline = Date.now() + timeout;
  do {
    const result = await fn();
    if (result) return result;
    await wait(20);
  } while (Date.now() < deadline);
  throw Error(`Timed out: ${description}`);
}

try {
  const fixture = join(scratch, 'editor-ux-pair.op');
  await copyFile(join(repo, 'docs/testing/fixtures/editor-ux-pair.op'), fixture);
  daemon = spawn(resolve(daemonPath), [
    '--serve-web', '--managed', '--port', '0', '--file', fixture, '--config-root', join(scratch, 'config'),
  ], {
    cwd: repo,
    env: {...process.env, OPENPENCIL_WEB_BUNDLE_DIR: bundle,
      OPENPENCIL_CANVASKIT_DIR: join(repo, 'crates/op-host-web/assets/canvaskit')},
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  const {port} = await new Promise((done, reject) => {
    createInterface({input: daemon.stdout}).once('line', line => {
      try { done(JSON.parse(line)); } catch (e) { reject(e); }
    });
    daemon.once('error', reject);
    daemon.once('exit', code => reject(Error(`Managed daemon exited: ${code}`)));
  });
  assert.ok(port, 'Managed loopback daemon');
  const url = `http://127.0.0.1:${port}/?locale=en-US`;
  const profile = join(scratch, 'profile');
  chrome = spawn(browser, [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run',
    '--no-default-browser-check', '--disable-background-networking', '--disable-component-update',
    '--disable-sync', '--enable-unsafe-swiftshader', '--lang=en-US', 'about:blank',
  ], {stdio:'ignore'});
  const debugPort = await until(async () => {
    try { return (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0]; }
    catch { return null; }
  }, 'isolated Chrome debugger');
  const [tab] = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
  socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((done, reject) => {
    socket.addEventListener('open', done, {once:true});
    socket.addEventListener('error', reject, {once:true});
  });
  const pending = new Map();
  let seq = 0;
  let catalogGets = 0;
  const blocked = [];
  const call = (method, params = {}) => new Promise((done, reject) => {
    const id = ++seq;
    pending.set(id, {done,reject});
    socket.send(JSON.stringify({id,method,params}));
  });
  socket.addEventListener('message', ({data}) => {
    const msg = JSON.parse(data);
    if (msg.method === 'Fetch.requestPaused') {
      const {requestId, request} = msg.params;
      if (request.method === 'GET' && new URL(request.url).pathname === '/api/ai/models') {
        catalogGets++;
        void call('Fetch.fulfillRequest', {requestId, responseCode:200,
          responseHeaders:[{name:'Content-Type',value:'application/json'}],
          body:Buffer.from(JSON.stringify(fixtureCatalog)).toString('base64')});
      } else if (request.method === 'POST') {
        blocked.push(new URL(request.url).pathname);
        void call('Fetch.failRequest', {requestId, errorReason:'BlockedByClient'});
      } else {
        void call('Fetch.continueRequest', {requestId});
      }
      return;
    }
    const p = pending.get(msg.id);
    if (!p) return;
    pending.delete(msg.id);
    if (msg.error) p.reject(Error(JSON.stringify(msg.error)));
    else p.done(msg.result);
  });
  const js = async expression => {
    const r = await call('Runtime.evaluate', {expression,returnByValue:true,awaitPromise:true});
    if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const lookup = id => js(`window.opR4State(${id})`);
  const focus = () => js(`document.activeElement.dataset.opA11yId ?? document.activeElement.id`);
  const waitFocus = id => until(async () => await focus() === String(id), `focus on ${id}`);
  const mouse = (type, x, y, button = 'none') => call('Input.dispatchMouseEvent', {
    type,x,y,button,clickCount:type === 'mouseMoved' ? 0 : 1,
  });
  const pointer = async id => {
    const entry = await lookup(id);
    assert.ok(entry?.box, `on-canvas target ${id}`);
    const [x,y,w,h] = entry.box;
    return async () => {
      await mouse('mouseMoved', x+w/2, y+h/2);
      await mouse('mousePressed', x+w/2, y+h/2, 'left');
      await mouse('mouseReleased', x+w/2, y+h/2, 'left');
    };
  };
  const click = async id => (await pointer(id))();
  const clickAt = async (x,y,modifiers=0) => {
    await mouse('mouseMoved',x,y);
    for (const type of ['mousePressed','mouseReleased']) {
      await call('Input.dispatchMouseEvent',{type,x,y,button:'left',clickCount:1,modifiers});
    }
  };
  const key = async (key, code = key) => {
    const windowsVirtualKeyCode = {Enter:13,Escape:27,Tab:9,ArrowLeft:37,ArrowRight:39,ArrowDown:40}[key];
    assert.ok(windowsVirtualKeyCode, `test key ${key}`);
    for (const type of ['rawKeyDown','keyUp']) {
      await call('Input.dispatchKeyEvent', {type,key,code,windowsVirtualKeyCode});
    }
  };
  const motion = reduce => call('Emulation.setEmulatedMedia', {features:[
    {name:'prefers-color-scheme', value:'dark'},
    {name:'prefers-reduced-motion', value:reduce ? 'reduce' : 'no-preference'},
  ]});
  const shot = async (width, name) => {
    const {data} = await call('Page.captureScreenshot', {format:'png'});
    await writeFile(join(output, `canvas-${width}-${name}.png`), Buffer.from(data,'base64'));
  };
  const selectWideFixture = async () => {
    // Use the real editable selection on the repository fixture. The public
    // archive and our fixture have different pages and camera positions.
    const [left,top] = (await lookup(1000)).box;
    await clickAt(left+84,top+222);
    await wait(50);
    const layer = await lookup(2000);
    if (layer) return layer;
    const [x,y] = (await lookup(4000)).box;
    for (let attempt=0; attempt<3; attempt++) {
      await clickAt(x+140,y+115,2);
      await wait(110);
      const inspector = await lookup(2000);
      if (inspector) return inspector;
    }
    throw Error('The wide fixture Rectangle could not be selected');
  };
  const record = async (event, act) => {
    await js(`window.opR4Record(${JSON.stringify(event)})`);
    await act();
    const trace = await js('window.opR4Trace');
    assert.ok(trace.length > 3 && trace.some(f => f.t >= 200), 'complete rAF trace');
    return trace;
  };
  const settled = arr => arr.at(-1);
  const widthOf = selector => frame => frame[selector]?.[2];
  const intermediate = (frames, selector, finalWidth) => frames.some(f =>
    widthOf(selector)(f) > finalWidth * 0.949 && widthOf(selector)(f) < finalWidth - 0.05);
  const insideViewport = (rect, width, height) => rect?.[0] >= 0 && rect?.[1] >= 0
    && rect[0]+rect[2] <= width && rect[1]+rect[3] <= height;
  const waitValue = (id, property, value) => until(async () => (await lookup(id))?.[property] === value,
    `${id} ${property}=${value}`);
  const near = (actual, expected, label, tolerance = 0.6) => {
    assert.ok(actual && actual.every((v,i) => Math.abs(v - expected[i]) <= tolerance),
      `${label}: got ${JSON.stringify(actual)}, expected ${JSON.stringify(expected)}`);
  };

  await call('Page.enable');
  await call('Network.enable');
  await call('Fetch.enable', {patterns:[
    {urlPattern:`http://127.0.0.1:${port}/api/ai/*`, requestStage:'Request'},
  ]});
  await call('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.opR4State = (id) => {
      const node = document.querySelector('[data-op-a11y-id="'+id+'"]');
      if (!node) return null;
      const [x,y,right,bottom] = node.dataset.opBounds?.split(',').map(Number) ?? [];
      return {box:[x,y,right-x,bottom-y], label:node.getAttribute('aria-label'),
        role:node.getAttribute('role'), pressed:node.getAttribute('aria-pressed'),
        disabled:node.getAttribute('aria-disabled'), selected:node.getAttribute('aria-selected'),
        expanded:node.getAttribute('aria-expanded'), controls:node.getAttribute('aria-controls'),
        modal:node.getAttribute('aria-modal')};
    };
    window.opR4Record = (event) => {
      const box = id => window.opR4State(id)?.box ?? null;
      let stamp;
      addEventListener(event, () => { stamp = performance.now(); }, {capture:true,once:true});
      window.opR4Trace = new Promise(resolve => {
        const frames = [];
        const start = performance.now();
        const sample = () => {
          const now = performance.now();
          frames.push({t:+(now-(stamp ?? start)).toFixed(2), afterInput:stamp !== undefined,
            root:box(43001),child:box(43002),trigger:box(43000),composer:box(7000),inspector:box(2000),
            focus:document.activeElement?.dataset.opA11yId ?? document.activeElement?.id});
          if (now-(stamp ?? start) < 285) requestAnimationFrame(sample);
          else resolve(frames);
        };
        sample();
      });
    };
  `});
  const runs = [];
  for (const [width,height] of [[1298,1029],[820,760]]) {
    await call('Emulation.setDeviceMetricsOverride', {width,height,deviceScaleFactor:2,mobile:false});
    await motion(false);
    await call('Page.navigate',{url});
    await until(async () => {
      try { return await lookup(TRIGGER); } catch { return null; }
    }, 'real CanvasKit composer trigger');
    // Await the daemon's first document poll. It applies the fixture over
    // the startup surface and may legitimately replace an early selection.
    await until(() => js(`performance.getEntriesByType('resource').some(e =>
      new URL(e.name).pathname === '/api/mcp/document')`),'daemon document bootstrap');
    await js('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    const viewport = await js(`({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,
      zoom:visualViewport.scale,dark:matchMedia('(prefers-color-scheme: dark)').matches,
      backing:[document.querySelector('canvas').width,document.querySelector('canvas').height]})`);
    assert.deepEqual(viewport, {width,height,dpr:2,zoom:1,dark:true,backing:[width*2,height*2]});
    const fixtureInspector = width === 1298 ? await selectWideFixture() : null;
    // Exercise the shared focus hand-off from the last editor dialog.
    const [previousTrigger, previousDialog] = width === 1298 ? [43100,43101] : [42100,42101];
    let precedingModal = null;
    if (await lookup(previousTrigger)) {
      await click(previousTrigger);
      await until(() => lookup(previousDialog), 'preceding dialog opened');
      assert.equal(await lookup(TRIGGER), null, 'Run Settings is behind the preceding dialog');
      await key('Escape');
      await until(async () => !(await lookup(previousDialog)), 'preceding dialog closed');
      await waitFocus(previousTrigger);
      precedingModal = {trigger:previousTrigger, dialog:previousDialog, restored:await focus()};
    }
    const trigger = await lookup(TRIGGER);
    const composer = await lookup(7000);
    near(trigger.box.slice(2),[27,24],`${width} trigger`,0.02);
    assert.ok(insideViewport(composer.box,width,height), 'visible composer');
    await shot(width,'closed');
    const rootOpen = await record('mousedown',await pointer(TRIGGER));
    const root = await lookup(ROOT);
    assert.equal(root.modal,'true');
    assert.equal(settled(rootOpen).focus,String(COUNT1),'selected rocket receives real focus');
    assert.ok(intermediate(rootOpen,'root',340),'normal root enter has intermediate frames');
    assert.ok(rootOpen.every(f => !f.trigger || f.trigger[2] === 27 && f.trigger[3] === 24), 'trigger never scales');
    assert.ok(insideViewport(root.box,width,height), 'root fits');
    if (fixtureInspector) {
      assert.ok(rootOpen.every(f => JSON.stringify(f.inspector) === JSON.stringify(fixtureInspector.box)),
        'opening Run Settings preserves the existing inspector selection');
    }
    near(root.box,[trigger.box[0],trigger.box[1]-232,340,228.25],`${width} root follows trigger`);
    if (width === 1298) near(root.box,[296,756.5,340,228.25],'archived wide root');
    await shot(width,'open');
    const childOpen = await record('mousedown',await pointer(EXPLORE));
    const child = await lookup(CHILD);
    assert.equal((await lookup(EXPLORE)).controls,`op-accesskit-${CHILD}`);
    assert.ok(intermediate(childOpen,'child',child.box[2]),'independent nested enter');
    assert.equal(settled(childOpen).focus,String(OFF),'current Off receives real focus');
    assert.ok(childOpen.every(f => JSON.stringify(f.root) === JSON.stringify(root.box)),'root fixed while child opens');
    assert.ok(insideViewport(child.box,width,height),'child fits');
    if (width === 1298) near(child.box,[559,725.5,63.05,176],'archived wide child',0.8);
    assert.equal((await lookup(OFF)).selected,'true');
    for (const id of [43031,43032,43033,43034,43035]) assert.equal((await lookup(id))?.disabled,'true');
    await click(43031);
    assert.equal((await lookup(OFF)).selected,'true','disabled successive choice did not change');
    await waitFocus(OFF);
    await key('Tab');
    await waitFocus(OFF); // disabled choices are not in the keyboard loop
    await shot(width,'child');
    const firstEscape = await record('keydown',() => key('Escape'));
    assert.ok(intermediate(firstEscape,'child',child.box[2]),'independent nested exit');
    assert.deepEqual(settled(firstEscape).root,root.box);
    assert.ok(firstEscape.every(f => JSON.stringify(f.root) === JSON.stringify(root.box)));
    assert.equal(settled(firstEscape).child,null);
    assert.ok(firstEscape.every(f => !f.child || f.focus === String(OFF)),'child focus held through painted exit');
    assert.equal(settled(firstEscape).focus,String(EXPLORE));
    await shot(width,'first-escape');
    const secondEscape = await record('keydown',() => key('Escape'));
    assert.ok(intermediate(secondEscape,'root',340),'root exit has intermediate frames');
    assert.ok(secondEscape.every(f => !f.root || f.focus !== IME),'IME must not be restored while root paints');
    assert.equal(settled(secondEscape).root,null);
    assert.equal(settled(secondEscape).focus,IME);
    await call('Input.insertText',{text:'R4 draft'});
    await wait(25);
    await shot(width,'second-escape');

    await click(TRIGGER);
    await waitValue(COUNT1,'pressed','true');
    await wait(170);
    await waitFocus(COUNT1);
    await key('ArrowRight');
    await waitFocus(COUNT2);
    await key('ArrowRight');
    await waitFocus(COUNT3);
    await key('Enter');
    await waitValue(COUNT3,'pressed','true');
    const count = await lookup(COUNT3);
    await click(WHOLE);
    await waitValue(WHOLE,'pressed','true');
    const whole = await lookup(WHOLE);
    const initialSlot = await until(() => lookup(SLOT_B),'Slot B appears after enabling real whole versions');
    assert.equal((await lookup(RESET)).disabled,'true','nothing to reset yet');
    await click(SLOT_B);
    await waitFocus(IME);
    const modelInitial = await until(() => lookup(EMBER),'controlled catalog entry');
    const disabledModel = await lookup(LEGACY);
    assert.equal(disabledModel.disabled,'true','unqualified catalog entry cannot be picked');
    await wait(160);
    await click(LEGACY);
    assert.ok(await lookup(SEARCH),'disabled model does not close chooser');
    await waitFocus(IME);
    await call('Input.insertText',{text:'no matching model'});
    await until(async () => !await lookup(EMBER), 'query filters all candidates');
    await call('Input.dispatchKeyEvent',{type:'rawKeyDown',key:'a',code:'KeyA',modifiers:2,windowsVirtualKeyCode:65});
    await call('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:2,windowsVirtualKeyCode:65});
    await call('Input.insertText',{text:'EmB'});
    const filtered = await until(() => lookup(EMBER),'case-insensitive model filtering on the real search IME');
    assert.equal(await lookup(LEGACY),null,'non-matching disabled row is filtered out');
    await shot(width,'model-search');
    await key('ArrowDown');
    await waitFocus(EMBER);
    await key('Enter');
    await waitFocus(SLOT_B);
    const picked = await until(async () => {
      const slot = await lookup(SLOT_B);
      return slot?.label.includes('Fixture Ember') && slot;
    }, 'picked catalog model is stored in slot B');
    assert.equal((await lookup(RESET)).disabled,null,'Reset is now usable');
    await key('Escape');
    await waitFocus(IME);
    await click(TRIGGER);
    await wait(180);
    const afterClose = await lookup(SLOT_B);
    assert.equal(afterClose.label,picked.label,'setting survives root closure');
    assert.equal((await lookup(COUNT3)).pressed,'true');
    assert.equal((await lookup(WHOLE)).pressed,'true');
    await shot(width,'saved-settings');
    await click(RESET);
    const afterReset = await until(async () => {
      const slot = await lookup(SLOT_B);
      return slot?.label === initialSlot.label && slot;
    }, 'reset restores follow-main');
    assert.equal((await lookup(COUNT3)).pressed,'true','Reset does not change count');
    assert.equal((await lookup(WHOLE)).pressed,'true','Reset does not change strategy');
    assert.equal((await lookup(RESET)).disabled,'true');
    await key('Escape');
    await waitFocus(IME);
    await key('Escape'); // collapse the untouched draft composer view
    await motion(true);
    await until(() => js(`matchMedia('(prefers-reduced-motion: reduce)').matches`),'reduced media');
    const reduceOpen = await record('mousedown',await pointer(TRIGGER));
    const reducedParent = settled(reduceOpen).root;
    assert.ok(reducedParent && !intermediate(reduceOpen,'root',340));
    const reduceChild = await record('mousedown',await pointer(EXPLORE));
    assert.ok(settled(reduceChild).child && !intermediate(reduceChild,'child',child.box[2]));
    const reduceFirst = await record('keydown',() => key('Escape'));
    assert.deepEqual(settled(reduceFirst).root,reducedParent);
    assert.equal(settled(reduceFirst).child,null);
    assert.equal(settled(reduceFirst).focus,String(EXPLORE));
    assert.ok(!intermediate(reduceFirst,'child',child.box[2]));
    const reduceSecond = await record('keydown',() => key('Escape'));
    assert.equal(settled(reduceSecond).root,null);
    assert.equal(settled(reduceSecond).focus,IME);
    assert.ok(!intermediate(reduceSecond,'root',340));
    runs.push({viewport,fixtureInspector,precedingModal,trigger,composer,root,child,rootOpen,childOpen,firstEscape,secondEscape,
      reduceOpen,reduceChild,reduceFirst,reduceSecond,modelReceipt:{
        initialSlot,modelInitial,filtered,count,whole,disabledModel,picked,afterClose,afterReset,finalFocus:await focus(),
      }});
    console.log(`PASS ${width}×${height} DPR2 | root ${root.box} | child ${child.box} | two Esc, reduced, model search/reset`);
  }
  assert.ok(catalogGets >= 2, 'each view loaded the controlled catalog');
  assert.deepEqual(blocked, [], 'no inference was started');
  await writeFile(join(output,'canvas-trace.json'),JSON.stringify({
    chrome:await js('navigator.userAgent'), fixtureCatalog, catalogGets, inferencePosts:blocked.length, runs,
  },null,2)+'\n');
} finally {
  socket?.close();
  chrome?.kill();
  daemon?.stdin.end();
  await Promise.all([
    chrome && new Promise(done => { if (chrome.exitCode !== null || chrome.signalCode) done(); else chrome.once('exit',done); }),
    daemon && new Promise(done => { if (daemon.exitCode !== null || daemon.signalCode) done(); else daemon.once('exit',done); }),
  ]);
  await rm(scratch,{recursive:true,force:true,maxRetries:6,retryDelay:100});
}
