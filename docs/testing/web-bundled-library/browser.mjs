// Attach only to a tab in the already disposable Chrome profile.
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export async function openTab(debugPort, predicate) {
  const endpoint = `http://127.0.0.1:${debugPort}/json/list`;
  const target = await until(async () => (await (await fetch(endpoint)).json())
    .find(t => t.type === 'page' && predicate(t.url)), 'new library browser tab', 16000);
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, {once: true});
    socket.addEventListener('error', reject, {once: true});
  });
  let id = 0;
  const pending = new Map(), events = [];
  socket.addEventListener('message', ({data}) => {
    const reply = JSON.parse(data);
    if (!reply.id) { events.push(reply); return; }
    const message = pending.get(reply.id);
    if (!message) return;
    pending.delete(reply.id);
    if (reply.error) message.reject(Error(JSON.stringify(reply.error)));
    else message.resolve(reply.result);
  });
  const cdp = (method, params = {}) => new Promise((resolve, reject) => {
    ++id;
    pending.set(id, {resolve, reject});
    socket.send(JSON.stringify({id, method, params}));
  });
  const js = async expression => {
    const result = await cdp('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true});
    if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
    return result.result.value;
  };
  const click = async ([x, y], clicks = 1) => {
    await cdp('Input.dispatchMouseEvent', {type: 'mouseMoved', x, y});
    for (const type of ['mousePressed', 'mouseReleased']) {
      await cdp('Input.dispatchMouseEvent', {type, x, y, button: 'left', clickCount: clicks});
    }
  };
  const key = async (key, code = key, modifiers = 0) => {
    const windowsVirtualKeyCode = {Enter: 13, Escape: 27, Delete: 46, Backspace: 8, ArrowRight: 39}[key]
      ?? key.toUpperCase().charCodeAt(0);
    for (const type of ['rawKeyDown', 'keyUp']) {
      await cdp('Input.dispatchKeyEvent', {type, key, code, modifiers, windowsVirtualKeyCode});
    }
  };
  await cdp('Page.enable');
  await cdp('Network.enable');
  return {js, cdp, events, click, key, close: () => socket.close()};
}

const AX = 'Array.from(document.querySelectorAll("[data-op-a11y-id]"), e => ({'
  + 'id:e.dataset.opA11yId,label:e.getAttribute("aria-label"),role:e.getAttribute("role"),'
  + 'selected:e.getAttribute("aria-selected"),pressed:e.getAttribute("aria-pressed"),disabled:e.getAttribute("aria-disabled"),'
  + 'box:e.dataset.opBounds?.split(",").map(Number)}))';
export const nodes = (tab) => tab.js(AX);
export const ax = (tab, filter, label) => until(async () => (await nodes(tab)).find(filter), label, 12000);
export const byLabel = (tab, label, role) => ax(tab, item => item.label === label && (!role || item.role === role), label);
export const byId = (tab, id) => ax(tab, item => item.id === String(id), `control ${id}`);
export const point = ({box: [l, t, r, b]}) => [(l + r) / 2, (t + b) / 2];
export const bootStatus = (tab) => tab.js('document.documentElement.dataset.opSmoke');
