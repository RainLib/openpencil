// Real loopback review daemon, disposable identities, no existing profile.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash, randomBytes} from 'node:crypto';
import {mkdir, mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {createServer} from 'node:net';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath, pathToFileURL} from 'node:url';

const fixture = new URL('checkout-review.op', import.meta.url);
const repo = fileURLToPath(new URL('../../..', import.meta.url));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');

async function loopbackPort() {
  const socket = createServer();
  return await new Promise((done, fail) => {
    socket.once('error', fail);
    socket.listen(0, '127.0.0.1', () => {
      const {port} = socket.address();
      socket.close(error => error ? fail(error) : done(port));
    });
  });
}

export async function withSnapshotDaemon(binary, use) {
  const port = await loopbackPort();
  const origin = `http://127.0.0.1:${port}`;
  const scratch = await mkdtemp(join(tmpdir(), 'openpencil-review-fixture-'));
  const tokens = Object.fromEntries(['Owner', 'Viewer', 'Other'].map(name => [name, randomBytes(24).toString('hex')]));
  const env = {...process.env, OPENPENCIL_ONLINE_LOCAL_REVIEW: '1',
    OPENPENCIL_ONLINE_DATA_DIR: join(scratch, 'data'), OPENPENCIL_WEB_ALLOWED_ORIGINS: origin,
    OPENPENCIL_ONLINE_STATIC_IDENTITIES: Object.entries(tokens).map(([name, token]) => `${token}=${name}`).join(',')};
  delete env.OPENPENCIL_HUB_BASE_URL;
  const child = spawn(resolve(binary), ['--serve-web', String(port), '--online', '--host', '127.0.0.1'], {
    cwd: repo, env, stdio: ['ignore', 'ignore', 'pipe'],
  });
  let log = '';
  child.stderr.on('data', chunk => { log = (log + chunk).slice(-8000); });
  let spawnError;
  child.once('error', error => { spawnError = error; });
  const exit = new Promise(done => child.once('close', done));

  async function request(role, path, body, expected = 200) {
    const headers = new Headers({Authorization: `Bearer ${tokens[role]}`});
    if (body !== undefined) headers.set('Content-Type', 'application/json');
    const response = await fetch(origin + path, {method: body === undefined ? 'GET' : 'POST', headers,
      body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(4000)});
    assert.equal(response.status, expected, `${role} ${path}`);
    return response;
  }

  try {
    let ready = false;
    for (let attempt = 0; attempt < 100; attempt++) {
      if (spawnError) throw spawnError;
      if (child.exitCode !== null) throw Error(`Daemon exited ${child.exitCode}\n${log}`);
      try { await request('Owner', '/api/auth/status'); ready = true; break; }
      catch (error) {
        if (error.name === 'AssertionError') throw error;
        await delay(50);
      }
    }
    assert(ready, `Review daemon did not bind\n${log}`);
    return await use({origin, request, tokens});
  } finally {
    if (child.exitCode === null && !child.signalCode && !spawnError) child.kill();
    await Promise.race([exit, delay(1500)]);
    await rm(scratch, {recursive: true, force: true});
  }
}

export async function checkoutSnapshot(label = '$48.00') {
  const doc = JSON.parse(await readFile(fixture, 'utf8'));
  const parts = doc.pages[0].children[0].children;
  const total = parts.find(layer => layer.id === 'invoice');
  total.children[1].content = label;
  total.children[1].name = 'Checkout amount';
  total.fill[0].color = '$review-surface';
  doc.variables = {'review-surface': {type: 'color', value: '#E2EEE3'}};
  parts.at(-1).name = 'Private hidden review memo';
  return {document: doc, activePageIndex: 0};
}

async function inspect(binary, output) {
  const receipt = await withSnapshotDaemon(binary, async ({request}) => {
    const draft = await checkoutSnapshot();
    await request('Owner', '/api/mcp/document', draft);
    const ownerDocument = async () => (await request('Owner', '/api/mcp/document')).text();
    const unchanged = await ownerDocument();
    const view = await (await request('Owner', '/api/review', {viewerId: 'Viewer',
      policy: {allowComments: true, allowDownload: false}}, 201)).json();
    const api = '/api/review/' + view.id;
    const viewer = await (await request('Viewer', api)).json();
    assert.equal(viewer.owner, false);
    assert.equal(viewer.canDownload, false);
    assert.deepEqual(viewer.variables, [{name: 'review-surface', value: '#e2eee3'}]);
    assert(viewer.layers.some(layer => layer.name === 'Checkout amount'));
    assert(!JSON.stringify(viewer).includes('Private hidden review memo'));
    assert.equal(viewer.source, undefined);
    const draftImage = async () => Buffer.from(await (await request('Viewer', `${api}/preview/1`)).arrayBuffer());
    const original = hash(await draftImage());
    await request('Viewer', `${api}/download/1`, undefined, 403);
    await request('Other', api, undefined, 404);

    const anchor = {x: 0.26, y: 0.58};
    const post = async () => (await request('Viewer', `${api}/comment`, {version: 1,
      text: 'Please check the total.', anchor}, 201)).json();
    const pin = (await post()).comments[0];
    assert.deepEqual(pin.anchor, anchor);
    const reply = {version: 1, commentId: pin.id, text: 'Good catch.'};
    const status = {version: 1, commentId: pin.id, resolved: true};
    const threaded = await (await request('Owner', `${api}/reply`, reply, 201)).json();
    assert.equal(threaded.comments[0].replies[0].author, 'Owner');
    await request('Viewer', `${api}/resolve`, status, 403);
    const resolved = await (await request('Owner', `${api}/resolve`, status)).json();
    assert.equal(resolved.comments[0].resolved, true);
    const reopened = await (await request('Owner', `${api}/resolve`, {...status, resolved: false})).json();
    assert.equal(reopened.comments[0].resolved, false);
    assert.equal(await ownerDocument(), unchanged);
    assert.equal(hash(await draftImage()), original);

    await request('Owner', '/api/mcp/document', await checkoutSnapshot('$52.00'));
    const updated = await (await request('Owner', `${api}/update`, {version: 1,
      policy: {allowComments: false, allowDownload: false}})).json();
    assert.equal(updated.version, 2);
    assert.equal(updated.comments[0].version, 1);
    assert.deepEqual(updated.comments[0].anchor, anchor);
    await request('Owner', `${api}/reply`, reply, 409);
    await request('Viewer', `${api}/reply`, {...reply, version: 2}, 403);
    await request('Owner', `${api}/revoke`, {version: 2});
    await request('Viewer', api, undefined, 404);
    await request('Viewer', `${api}/preview/2`, undefined, 404);
    await request('Owner', `${api}/resolve`, {...status, version: 2}, 404);
    return {roles: ['Owner', 'Viewer', 'Other'], anchors: {version: 1, ...anchor},
      reply, resolution: true, reopen: true, sourceDenied: true, hiddenLayerAbsent: true,
      frozenPreviewSha256: original, liveDocumentUnchangedDuringFeedback: true, updatedVersion: 2,
      previousAnchorVersion: 1, staleWrite: 409, commentsDisabled: 403, revoked: 404};
  });
  await mkdir(dirname(output), {recursive: true});
  await writeFile(output, JSON.stringify(receipt, null, 2) + '\n');
  console.log('Verified real review threads, version isolation and read-only inspection.');
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [binary, output] = process.argv.slice(2);
  assert(binary && output, 'Usage: node verify-thread-api.mjs DAEMON RECEIPT');
  await inspect(binary, output);
}
