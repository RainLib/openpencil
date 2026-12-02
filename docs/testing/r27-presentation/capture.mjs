// Observe real Chrome composited frames and trusted input without changing
// rAF, the app clock, input timestamps, or the rendering paths.
import assert from 'node:assert/strict';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { CDP } from '../r11-render-performance/cdp.mjs';

export const viewport = [1298, 1029, 2];

export async function configure(browser) {
  const [width, height, deviceScaleFactor] = viewport;
  await browser.call('Page.enable');
  await browser.call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
  await browser.call('Emulation.setEmulatedMedia', { features: [
    { name: 'prefers-color-scheme', value: 'dark' }, { name: 'prefers-reduced-motion', value: 'no-preference' },
  ] });
}

export async function evaluate(browser, expression) {
  const value = await browser.call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (value.exceptionDetails) throw Error(value.exceptionDetails.exception?.description ?? value.exceptionDetails.text);
  return value.result.value;
}

export async function shot(browser, file) {
  const { data } = await browser.call('Page.captureScreenshot', { format: 'png', fromSurface: true, captureBeyondViewport: false });
  await writeFile(file, Buffer.from(data, 'base64'));
}

export const move = (browser, x, y, held = false) => browser.call('Input.dispatchMouseEvent', {
  type: 'mouseMoved', x, y, buttons: held ? 1 : 0, button: 'none',
});
export const button = (browser, x, y, down) => browser.call('Input.dispatchMouseEvent', {
  type: down ? 'mousePressed' : 'mouseReleased', x, y, button: 'left', buttons: down ? 1 : 0, clickCount: 1,
});
export async function click(browser, x, y) {
  await move(browser, x, y);
  await button(browser, x, y, true);
  await button(browser, x, y, false);
}

export async function key(browser, key, modifiers = 0) {
  const codes = { ' ': ['Space', 32], Escape: ['Escape',27], ArrowLeft: ['ArrowLeft',37],
    ArrowRight: ['ArrowRight',39], Enter: ['Enter',13], Tab: ['Tab',9] };
  const [code, windowsVirtualKeyCode] = codes[key] ?? (key.length === 1
    ? [/\d/.test(key) ? `Digit${key}` : `Key${key.toUpperCase()}`, key.toUpperCase().charCodeAt(0)] : [key,0]);
  for (const type of ['rawKeyDown', 'keyUp']) {
    await browser.call('Input.dispatchKeyEvent', { type, key, code, modifiers, windowsVirtualKeyCode });
  }
}

function pageObservers() {
  const now = () => performance.now();
  const describe = el => el instanceof Element ? {
    tag: el.tagName, role: el.getAttribute('role'), label: el.getAttribute('aria-label') || el.title || null,
    id: el.id || null, a11y: el.getAttribute('data-op-a11y-id'),
  } : null;
  const relevantControls = /present|slide|zoom|100\s?%|full\s?screen|fit/i;
  let trace;
  for (const type of ['mousedown','mouseup','click','keydown','keyup','focusin','focusout',
    'fullscreenchange','transitionrun','transitionstart','transitionend','animationstart','animationend']) {
    window.addEventListener(type, e => {
      if (trace) trace.events.push({ type, at: now(), timestamp: e.timeStamp, trusted: e.isTrusted,
        target: describe(e.target), focus: describe(document.activeElement), key: e.key,
        buttons: e.buttons, x: e.clientX, y: e.clientY, mod: !!(e.metaKey || e.ctrlKey),
        property: e.propertyName, elapsed: e.elapsedTime, fullscreen: !!document.fullscreenElement });
    }, { capture: true, passive: true });
  }
  function snapshot() {
    const bounds = el => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; };
    const controls = [...document.querySelectorAll('button,[role=treeitem],[role=tab],[role=menuitem],canvas')].map(el => {
      const [x,y,w,h] = bounds(el);
      const logical = el.getAttribute('data-op-bounds')?.split(',').map(Number);
      const rect = logical?.length === 4 ? [logical[0],logical[1],logical[2]-logical[0],logical[3]-logical[1]] : [x,y,w,h];
      const cs = getComputedStyle(el);
      return { ...describe(el), text: el.textContent.trim().slice(0,50), rect, domRect: [x,y,w,h],
        disabled: el.disabled || el.getAttribute('aria-disabled') === 'true', selected: el.getAttribute('aria-selected'),
        pressed: el.getAttribute('aria-pressed'), class: el.className?.baseVal ?? el.className,
        css: { opacity: cs.opacity, visibility: cs.visibility, pointerEvents: cs.pointerEvents, transform: cs.transform,
          transitionProperty: cs.transitionProperty, transitionDuration: cs.transitionDuration, timing: cs.transitionTimingFunction },
        visible: rect[2]>0 && rect[3]>0 && rect[0]+rect[2]>0 && rect[1]+rect[3]>0 && rect[0]<innerWidth && rect[1]<innerHeight
          && cs.visibility !== 'hidden' && cs.display !== 'none' };
    }).filter(e => e.visible);
    return { viewport: [innerWidth,innerHeight,devicePixelRatio], zoom: visualViewport.scale,
      online: navigator.onLine, color: matchMedia('(prefers-color-scheme: dark)').matches,
      reduced: matchMedia('(prefers-reduced-motion: reduce)').matches, title: document.title,
      path: location.origin+location.pathname, focused: document.hasFocus(), focus: describe(document.activeElement),
      fullscreen: !!document.fullscreenElement, controls, text: document.body.innerText?.slice(0,2600),
      animations: document.getAnimations().filter(a => {
        const t = describe(a.effect?.target); return t && (t.tag === 'CANVAS' || relevantControls.test(t.label || ''));
      }).map(a => ({ target: describe(a.effect.target), timing: a.effect.getTiming(), state: a.playState })) };
  }
  window.r27 = {
    begin() {
      if (trace) throw Error('capture already active');
      const seen = trace = { start: now(), origin: performance.timeOrigin, frames: [], events: [], before: snapshot() };
      const tick = t => {
        if (trace !== seen) return;
        const canvases = Array.from(document.querySelectorAll('canvas'), el => {
          const cs = getComputedStyle(el);
          const r = el.getBoundingClientRect();
          return { rect: [r.x,r.y,r.width,r.height], opacity: cs.opacity, transform: cs.transform,
            visibility: cs.visibility, backing: [el.width,el.height] };
        });
        seen.frames.push({ t, at: now(), focus: describe(document.activeElement), canvases });
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    },
    end() {
      const done = trace;
      trace = undefined;
      return { ...done, end: now(), after: snapshot() };
    },
    snapshot,
  };
}

export const observe = browser => evaluate(browser, `(${pageObservers})()`);
export const snapshot = browser => evaluate(browser, 'r27.snapshot()');
export async function clickControl(browser, name) {
  const all = (await snapshot(browser)).controls;
  const control = all.find(c => c.label === name || c.text === name);
  assert(control, `missing control: ${name} (${all.map(c=>c.label||c.text).join(', ')})`);
  await click(browser,control.rect[0]+control.rect[2]/2,control.rect[1]+control.rect[3]/2);
  return control;
}

export async function openScreencast(profileRoot, expectedOrigin) {
  const profiles = (await readdir(profileRoot)).filter(name => name.startsWith('chrome-profile-'));
  assert.equal(profiles.length, 1);
  const [port] = (await readFile(join(profileRoot, profiles[0], 'DevToolsActivePort'), 'utf8')).trim().split('\n');
  const pages = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json())
    .filter(t => t.type === 'page' && t.url.startsWith(expectedOrigin+'/'));
  assert.equal(pages.length, 1, 'screencast must attach only to the replay tab');
  const protocol = await CDP.connect(pages[0].webSocketDebuggerUrl);
  return {
    async watch(browser, out, action, duration = 720) {
      await mkdir(out, { recursive: true });
      const frames = [], acks = [];
      const heard = ({ data }) => {
        const e = JSON.parse(data);
        if (e.method !== 'Page.screencastFrame') return;
        frames.push({ ...e.params, receivedAt: performance.now() });
        acks.push(protocol.call('Page.screencastFrameAck',{sessionId:e.params.sessionId}).catch(()=>{}));
      };
      protocol.socket.addEventListener('message',heard);
      let trace, actionStarted, actionCompleted;
      try {
        await protocol.call('Page.startScreencast',{format:'png', maxWidth:650, maxHeight:515, everyNthFrame:1});
        await evaluate(browser,'r27.begin()');
        await sleep(90);
        actionStarted = performance.now();
        await action();
        actionCompleted = performance.now();
        await sleep(duration);
        trace = await evaluate(browser,'r27.end()');
      } finally {
        await protocol.call('Page.stopScreencast');
        protocol.socket.removeEventListener('message',heard);
        await Promise.all(acks);
      }
      const rows = [];
      for (const [i, frame] of frames.entries()) {
        const path = `${String(i).padStart(3,'0')}.png`;
        await writeFile(join(out,path),Buffer.from(frame.data,'base64'));
        rows.push({ path, receivedAt: frame.receivedAt, ...frame.metadata });
      }
      await writeFile(join(out,'trace.json'),JSON.stringify({ ...trace, actionStarted, actionCompleted, screencast: rows })+'\n');
      return { events: trace.events.filter(e=>/down|up|click/.test(e.type)), frames: rows.length,
        focus: [trace.before.focus,trace.after.focus] };
    },
    close() { protocol.socket.close(); },
  };
}
