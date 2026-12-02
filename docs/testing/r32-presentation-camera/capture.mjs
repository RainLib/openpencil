import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { clickControl, shot, snapshot } from '../r27-presentation/capture.mjs';

export const wide = [1298, 1029, 2];
export const narrow = [820, 900, 2];
export const chrome = process.env.R11_CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

export function viewport(browser, [width, height, deviceScaleFactor]) {
  return browser.call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor, mobile: false });
}

export function media(browser, reduced) {
  return browser.call('Emulation.setEmulatedMedia', { features: [
    { name: 'prefers-color-scheme', value: 'dark' },
    { name: 'prefers-reduced-motion', value: reduced ? 'reduce' : 'no-preference' },
  ] });
}

export const json = (dir, file, data) => writeFile(join(dir, file), JSON.stringify(data, null, 2)+'\n');

export function recorder(browser, cast, out) {
  const stationary = async name => {
    await sleep(180);
    await shot(browser, join(out, `${name}.png`));
  };
  return {
    stationary,
    async run(name, action, duration = 680) {
      const trace = await cast.watch(browser, join(out, name), action, duration);
      assert(trace.events.some(e => e.trusted), `no trusted input in ${name}`);
      await stationary(name);
    },
    control: name => clickControl(browser, name),
    state: () => snapshot(browser),
  };
}
