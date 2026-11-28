// A separate Chrome process and profile. Timing runs do not use Orca command
// round-trips or the user's existing browser session.
import { spawn } from 'node:child_process';
import { createWriteStream } from 'node:fs';
import { mkdtemp, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

export class CDP {
  constructor(socket) {
    this.socket = socket;
    this.seq = 0;
    this.pending = new Map();
    socket.addEventListener('message', ({ data }) => {
      const message = JSON.parse(data);
      const reply = this.pending.get(message.id);
      if (!reply) return;
      this.pending.delete(message.id);
      clearTimeout(reply.timeout);
      if (message.error) reply.reject(new Error(`${reply.method}: ${JSON.stringify(message.error)}`));
      else reply.resolve(message.result);
    });
    socket.addEventListener('close', () => {
      for (const reply of this.pending.values()) {
        clearTimeout(reply.timeout);
        reply.reject(new Error(`${reply.method}: Chrome closed`));
      }
      this.pending.clear();
    });
  }

  static async connect(url) {
    const ws = new WebSocket(url);
    await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('WebSocket open timed out')), 5000);
      ws.addEventListener('open', () => { clearTimeout(timeout); resolve(); }, { once: true });
      ws.addEventListener('error', () => { clearTimeout(timeout); reject(new Error('CDP connection failed')); }, { once: true });
    });
    return new CDP(ws);
  }

  call(method, params = {}, sessionId) {
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      const timeout = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method}: CDP reply timed out`));
      }, 30000);
      this.pending.set(id, { resolve, reject, timeout, method });
      this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    });
  }
}

export async function waitFor(fn, message, timeout = 15000) {
  const end = performance.now() + timeout;
  let last;
  while (performance.now() < end) {
    try {
      const value = await fn();
      if (value) return value;
    } catch (error) { last = error; }
    await sleep(100);
  }
  throw new Error(`${message}${last ? `: ${last}` : ''}`);
}

export async function openChrome(executable, output) {
  const profile = await mkdtemp(join(output, 'chrome-profile-'));
  const flags = ['--headless=new', '--remote-debugging-address=127.0.0.1', '--remote-debugging-port=0',
    `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check',
    '--disable-background-networking', '--disable-component-update', '--disable-sync',
    '--metrics-recording-only', 'about:blank'];
  const child = spawn(executable, flags, { stdio: ['ignore', 'ignore', 'pipe'] });
  const log = createWriteStream(join(output, 'chrome-stderr.log'));
  child.stderr.pipe(log);
  let launchError;
  child.on('error', error => { launchError = error; });
  try {
    const debug = await waitFor(async () => {
      if (launchError || child.exitCode !== null) throw launchError ?? new Error(`exit ${child.exitCode}`);
      return (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).trim();
    }, 'Chrome did not start');
    const [port, route] = debug.split('\n');
    const client = await CDP.connect(`ws://127.0.0.1:${port}${route}`);
    const version = await client.call('Browser.getVersion');
    const system = await client.call('SystemInfo.getInfo');
    const { targetInfos } = await client.call('Target.getTargets');
    const page = targetInfos.find(t => t.type === 'page' && t.url === 'about:blank');
    if (!page) throw new Error('Initial test tab was not found');
    const { sessionId } = await client.call('Target.attachToTarget', { targetId: page.targetId, flatten: true });
    return {
      call: (method, params) => client.call(method, params, sessionId),
      listen(method, receive) {
        const handle = ({data}) => {
          const event = JSON.parse(data);
          if (event.sessionId === sessionId && event.method === method) receive(event.params);
        };
        client.socket.addEventListener('message',handle);
        return () => client.socket.removeEventListener('message',handle);
      },
      meta: { version, gpu: system.gpu, flags },
      async close() {
        try { await client.call('Browser.close'); } catch { /* close often wins the reply */ }
        client.socket.close();
        if (child.exitCode === null) child.kill('SIGTERM');
      },
    };
  } catch (error) {
    if (child.exitCode === null) child.kill('SIGTERM');
    throw error;
  }
}
