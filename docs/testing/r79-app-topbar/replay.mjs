#!/usr/bin/env node
// Serve an already built bundle directly. Each case gets a private config,
// copy of the blank fixture, loopback port, browser profile and output.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createWriteStream } from 'node:fs';
import { copyFile, mkdir, readFile, realpath } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const [bundle, daemon, canvaskit, output, ...flags] = process.argv.slice(2);
assert(output, 'Usage: replay.mjs /built/pkg /built/op-host-web-server /canvaskit /new-output [--baseline]');
const here = fileURLToPath(new URL('./', import.meta.url));
const fixture = join(here, 'untitled.op');
const out = resolve(output);
const repo = await realpath(resolve(here, '../../..'));
await mkdir(out, { recursive: true });
assert(!(await realpath(out) + '/').startsWith(repo + '/'), 'use a scratch output directory outside the worktree');
const env = { ...process.env, OPENPENCIL_WEB_BUNDLE_DIR: await realpath(bundle), OPENPENCIL_CANVASKIT_DIR: await realpath(canvaskit) };
const executable = await realpath(daemon);

const exited = p => new Promise((accept, reject) => {
  p.once('exit', (code, signal) => accept(code ?? signal));
  p.once('error', reject);
});

for (const size of ['narrow', 'wide']) {
  for (const theme of ['dark', 'light']) {
    const dir = join(out, `${size}-${theme}`);
    await mkdir(dir);
    const doc = join(dir, 'untitled.op');
    await copyFile(fixture, doc);
    const privateConfig = join(await realpath(dir), 'private-config');
    const server = spawn(executable, ['--serve-web', '--managed', '--port', '0', '--file', doc, '--config-root', privateConfig],
      { env, stdio: ['pipe', 'pipe', 'pipe'] });
    const stopped = exited(server);
    const log = createWriteStream(join(dir, 'daemon.log'));
    server.stderr.pipe(log);
    const lines = createInterface({ input: server.stdout });
    const handshake = new Promise((accept, reject) => lines.once('line', line => {
      try { accept(JSON.parse(line)); } catch { reject(new Error('invalid private daemon handshake')); }
    }));
    try {
      const ready = await Promise.race([handshake, stopped, sleep(7500, undefined, { ref: false })]);
      assert(ready?.ok && Number.isInteger(ready.port) && ready.port > 0, 'private daemon failed to start; see daemon.log');
      const origin = `http://127.0.0.1:${ready.port}`;
      const auth = await fetch(`${origin}/api/auth/status`).then(r => r.json());
      assert.equal(auth.signed_in, false, 'the scratch daemon must be signed out');
      const child = spawn(process.execPath, [join(here, 'capture.mjs'), 'product', dir, size, theme, origin, '--states',
        flags.includes('--baseline') ? '--assert-baseline' : '--assert-r79'], { stdio: 'inherit' });
      assert.equal(await exited(child), 0, `${size} ${theme} browser replay`);
      assert.deepEqual(await readFile(doc), await readFile(fixture), 'this replay must not save changes to disk');
    } finally {
      lines.close();
      server.stdin.end(); // Managed daemon exits when its owner closes stdin.
      if (await Promise.race([stopped, sleep(2500)]) === undefined) server.kill('SIGTERM');
      await stopped;
    }
  }
}
