// Push the same held primary-button positions as R11. Fixed targets are host
// SEND approximations against measured Chromium rAF, never event timestamps
// forced into Chrome. DOM/trace clocks and actual phase are retained separately.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';

export const modes = ['free', 'early', 'late', 'sweep'];
const phaseOffset = { early: 2.5, late: 12.5, sweep: 0.5 };

export async function calibrate(evaluate, count = 12) {
  const pings = [];
  for (let i = 0; i < count; i++) {
    const send = performance.now();
    const page = await evaluate('performance.now()');
    const receive = performance.now();
    pings.push({ send, page, receive });
  }
  const best = pings.reduce((a, b) => b.receive - b.send < a.receive - a.send ? b : a);
  return { pings, offset: best.page - (best.send + best.receive) / 2,
    maxErrorMs: (best.receive - best.send) / 2 };
}

export async function observeAnchor(evaluate, count = 18) {
  return evaluate(`new Promise(resolve => {
    const times = [];
    function read(time) {
      times.push({ time, entered: performance.now() });
      if (times.length === ${count}) resolve(times); else requestAnimationFrame(read);
    }
    requestAnimationFrame(read);
  })`);
}

function schedule(mode, anchor, clock, hz, n, offset) {
  const requestedPeriod = 1000 / hz;
  const span = anchor.at(-1).time - anchor[0].time;
  const period = span / Math.round(span / requestedPeriod);
  assert(Math.abs(period - requestedPeriod) < .6, `unexpected idle rAF period ${period}`);
  if (mode === 'free') return { first: offset + requestedPeriod, period: requestedPeriod };
  const firstGrid = anchor.at(-1).time - clock.offset + phaseOffset[mode];
  const first = firstGrid + Math.ceil((offset + requestedPeriod - firstGrid) / period) * period;
  return { first, period: mode === 'sweep' ? period * (1 + 1/n) : period, grid: period,
    targetAfterRaf: phaseOffset[mode] };
}

export async function drive(browser, mode, anchor, clock, start, workload) {
  assert(modes.includes(mode));
  const [dx, dy] = workload.dragDelta;
  const n = workload.ticks;
  const press = await mouse(browser, 'mousePressed', start, 'left', 1);
  const plan = schedule(mode, anchor, clock, workload.hz, n, press.receive);
  const dispatch = [];
  const pending = [];
  for (let i = 1; i <= n; i++) {
    const target = plan.first + (i - 1) * plan.period;
    const remaining = target - performance.now();
    if (remaining > 0) await sleep(remaining);
    const point = [start[0] + i * dx/n, start[1] + i * dy/n];
    const row = { step: i, target, point };
    dispatch.push(row);
    // Don't wait for individual acknowledgements. Chrome is allowed to
    // coalesce true browser inputs when two get to the same tick.
    pending.push(mouse(browser, 'mouseMoved', point, 'none', 1).then(times => Object.assign(row, times)));
  }
  await Promise.all(pending);
  const release = await mouse(browser, 'mouseReleased', [start[0] + dx, start[1] + dy], 'left', 0);
  return { plan, press, dispatch, release };
}

export async function mouse(browser, type, [x, y], button, buttons) {
  const send = performance.now();
  await browser.call('Input.dispatchMouseEvent', { type, x, y, buttons, button,
    clickCount: type === 'mouseMoved' ? 0 : 1 });
  return { send, receive: performance.now() };
}
