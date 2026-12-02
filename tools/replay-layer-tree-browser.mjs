// Disposable Chromium and trusted pointer/keyboard input for editor replays.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import {mkdtemp, readFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

export async function until(read, name, timeout = 5000) {
  const end = Date.now() + timeout;
  let last;
  do {
    last = await read();
    if (last) return last;
    await delay(22);
  } while (Date.now() < end);
  throw Error('Timed out: ' + name);
}

export async function withChrome(use) {
  const binary = process.env.OPENPENCIL_CHROME_BIN ?? [
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome', '/usr/bin/chromium',
  ].find(existsSync);
  assert.ok(binary, 'Set OPENPENCIL_CHROME_BIN');
  const profile = await mkdtemp(join(tmpdir(), 'op-r12-chrome-'));
  let chrome, socket;
  try {
    chrome = spawn(binary, ['--headless=new', '--remote-debugging-port=0',
      '--user-data-dir=' + profile, '--no-first-run', '--no-default-browser-check',
      '--disable-background-networking', '--disable-sync', '--disable-component-update',
      '--enable-unsafe-swiftshader', '--lang=en-US', 'about:blank'], {stdio: 'ignore'});
    const port = await until(async () => {
      try { return (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0]; }
      catch { return null; }
    }, 'disposable Chrome debugger', 12000);
    const [tab] = await (await fetch('http://127.0.0.1:' + port + '/json/list')).json();
    socket = new WebSocket(tab.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      socket.addEventListener('open', resolve, {once: true});
      socket.addEventListener('error', reject, {once: true});
    });
    let seq = 0;
    const pending = new Map(), events = [], eventSubscribers = new Map();
    const listen = (method, receive) => {
      const subscribers = eventSubscribers.get(method) ?? new Set();
      eventSubscribers.set(method, subscribers);
      subscribers.add(receive);
      return () => subscribers.delete(receive);
    };
    const cdp = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
      const id = ++seq;
      pending.set(id, {resolve, reject});
      socket.send(JSON.stringify({id, method, params, sessionId}));
    });
    socket.addEventListener('message', ({data}) => {
      const msg = JSON.parse(data);
      if (!msg.id) {
        events.push(msg);
        for (const receive of eventSubscribers.get(msg.method) ?? []) receive(msg.params);
        return;
      }
      const p = pending.get(msg.id);
      if (!p) return;
      pending.delete(msg.id);
      if (msg.error) p.reject(Error(JSON.stringify(msg.error)));
      else p.resolve(msg.result);
    });
    const js = async expression => {
      const res = await cdp('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true});
      if (res.exceptionDetails) throw Error(res.exceptionDetails.exception?.description ?? res.exceptionDetails.text);
      return res.result.value;
    };
    const size = async (width, height, deviceScaleFactor = 2) => {
      await cdp('Emulation.setDeviceMetricsOverride', {
        width, height, deviceScaleFactor, mobile: false,
      });
      await cdp('Emulation.setEmulatedMedia', {
        features: [{name: 'prefers-color-scheme', value: 'dark'}],
      });
    };
    const shot = async () => (await cdp('Page.captureScreenshot', {format: 'png'})).data;
    const stable = () => js('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    const mouse = (type, [x,y], {button = 'none', buttons = 0, modifiers = 0, clicks = 1} = {}) =>
      cdp('Input.dispatchMouseEvent', {type, x, y, button, buttons, modifiers,
        clickCount: type === 'mouseMoved' ? 0 : clicks});
    const move = (point, opts) => mouse('mouseMoved', point, opts);
    const down = (point, opts) => mouse('mousePressed', point, {button: 'left', buttons: 1, ...opts});
    const up = (point, opts) => mouse('mouseReleased', point, {button: 'left', ...opts});
    const click = async (point, {modifiers = 0, button = 'left', clicks = 1} = {}) => {
      await move(point, {modifiers});
      await down(point, {modifiers, button, buttons: button === 'right' ? 2 : 1, clicks});
      await up(point, {modifiers, button, clicks});
    };
    const key = async (key, code = key, modifiers = 0) => {
      const virtual = {Enter:13, Escape:27, ArrowUp:38, ArrowDown:40, Shift:16, Tab:9}[key] ??
        key.toUpperCase().charCodeAt(0);
      for (const type of ['rawKeyDown','keyUp']) await cdp('Input.dispatchKeyEvent', {
        type, key, code, modifiers, windowsVirtualKeyCode: virtual,
      });
    };
    const drag = async (from,to,{modifiers=0,mid,steps=8}={}) => {
      await move(from,{modifiers});
      await down(from,{modifiers});
      for (let i=1;i<=steps;i++) {
        await move(from.map((v,j)=>v+(to[j]-v)*i/steps),{modifiers,buttons:1});
        await stable();
      }
      await mid?.();
      await up(to,{modifiers});
      await stable();
    };
    await cdp('Page.enable');
    await cdp('Network.enable');
    return await use({cdp,listen,js,size,shot,stable,move,down,up,click,key,drag,events,debugPort:port});
  } finally {
    socket?.close();
    if (chrome && chrome.exitCode === null && !chrome.signalCode) {
      chrome.kill();
      await Promise.race([new Promise(done => chrome.once('exit',done)), delay(1500)]);
    }
    // Chromium's disk cache can finish writing just after the browser exits.
    await rm(profile, {recursive:true, force:true, maxRetries:5, retryDelay:100});
  }
}
