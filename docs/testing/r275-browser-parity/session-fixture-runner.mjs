import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {until} from '../../../tools/replay-layer-tree-browser.mjs';

export async function withSite(run) {
  const file = fileURLToPath(new URL('session-fixture.py', import.meta.url));
  const child = spawn('python3', ['-B', file], {stdio: ['ignore', 'pipe', 'inherit']});
  const ended = once(child, 'exit');
  const lines = createInterface({input: child.stdout});
  try {
    const [start] = await once(lines, 'line', {signal: AbortSignal.timeout(7000)});
    const origin = new URL(start).origin;
    const events = async () => {
      const response = await fetch(origin + '/events', {cache: 'no-store'});
      assert(response.ok);
      return response.json();
    };
    const mount = async (path, n) => until(async () => {
      const state = await events();
      const last = state.events.filter(e => e.event === 'load').at(-1);
      return state.loads === n && last?.path === path && last;
    }, `fixture load ${n} from ${path}`, 10000);
    return await run(origin, events, mount);
  } finally {
    lines.close();
    child.kill('SIGTERM');
    await ended;
  }
}
