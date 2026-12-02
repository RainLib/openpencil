// Loan a disposable managed daemon a normal .pen and its relative sources.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';

export const digest = bytes => createHash('sha256').update(bytes).digest('hex');

export async function withManagedProject(server, pkg, use, prepare) {
  const root = await mkdtemp(join(tmpdir(), 'openpencil-authored-cut-'));
  const project = join(root, 'project'), profile = join(root, 'profile');
  let child, closed, lines;
  try {
    await mkdir(project);
    const {file, ...extra} = await prepare(project);
    child = spawn(resolve(server), ['--serve-web', '--managed', '--host', '127.0.0.1', '--port', '0',
      '--file', file, '--config-root', profile], {
      env: {...process.env, OPENPENCIL_DEV_PROFILE_DIR: profile, OPENPENCIL_WEB_BUNDLE_DIR: resolve(pkg),
        OPENPENCIL_CANVASKIT_DIR: resolve('crates/op-host-web/assets/canvaskit'),
        OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER: '0'},
      stdio: ['pipe', 'pipe', 'inherit'],
    });
    closed = once(child, 'exit').catch(() => null);
    lines = createInterface({input: child.stdout});
    const {port} = await Promise.race([
      once(lines, 'line').then(([line]) => JSON.parse(line)),
      closed.then(() => { throw new Error('file-bound preview did not start'); }),
      delay(12_000, null, {ref: false}).then(() => { throw new Error('managed handshake timed out'); }),
    ]);
    assert.ok(port > 0);
    return await use({base: 'http://127.0.0.1:' + port, file, project, ...extra});
  } finally {
    lines?.close();
    if (child?.pid && child.exitCode === null && !child.signalCode) {
      child.stdin.end();
      await Promise.race([closed, delay(500)]);
      if (child.exitCode === null && !child.signalCode) {
        child.kill();
        await Promise.race([closed, delay(1_500)]);
      }
    }
    await rm(root, {recursive: true, force: true});
  }
}

export async function withAuthoredProject(server, pkg, use, cutSource) {
  return withManagedProject(server, pkg, use, async project => {
    const sources = ['prepare.glsl', 'read-cut.glsl'];
    for (const name of ['reference.pen', ...sources]) {
      await copyFile(new URL(name, import.meta.url), join(project, name));
    }
    if (cutSource) {
      const cut = join(project, 'read-cut.glsl');
      await writeFile(cut, cutSource(await readFile(cut, 'utf8')));
    }
    return {file:join(project,'reference.pen'), sources};
  });
}

export async function pullAuthoredDocument({base, project, sources}) {
  const response = await fetch(base + '/api/mcp/document', {signal: AbortSignal.timeout(10_000)});
  assert.equal(response.status, 200);
  const state = await response.json();
  const roots = state.document.pages?.[0]?.children ?? state.document.children;
  const receiver = roots.find(n => n.id === 'board')?.children.find(n => n.id === 'cut');
  assert.equal(receiver?.effects?.length, sources.length);
  for (const [i, name] of sources.entries()) {
    assert.equal(receiver.effects[i].penShader.glsl, await readFile(join(project, name), 'utf8'));
  }
  return state;
}
