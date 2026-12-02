// The disposable browser gets one server-owned test model. No account, key or
// UI state is injected, and the standard chat request never reaches the daemon.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {createServer, request} from 'node:http';
import {localBoot} from '../r118-model-picker/network.mjs';

export const catalogPath = '/api/ai/models';
export const streamPath = '/api/ai/standard';
export const model = {
  provider: 'codex-cli',
  value: 'builtin:r173-loopback:receipt',
  builtinProviderId: 'r173-loopback',
  displayName: 'Loopback Receipt',
  providerDisplayName: 'R173 Loopback',
};

export async function withChatLoopback(daemon, run) {
  const upstream = new URL(daemon);
  assert.equal(upstream.protocol, 'http:');
  assert.equal(upstream.hostname, '127.0.0.1');
  assert(upstream.port);
  const allow = localBoot(daemon);
  const receipt = {catalogReads: 0, streams: []};
  const errors = [];
  const server = createServer((req, res) => {
    void handle(req, res).catch(error => {
      errors.push(error.message);
      if (!res.headersSent) res.writeHead(500);
      res.end();
    });
  });

  async function handle(req, res) {
    const path = new URL(req.url, daemon);
    if (path.origin !== daemon) {
      res.writeHead(403).end();
      return;
    }
    if (req.method === 'GET' && path.pathname === catalogPath) {
      receipt.catalogReads++;
      res.writeHead(200, {'Content-Type': 'application/json', 'Cache-Control': 'no-store'});
      res.end(JSON.stringify([model]));
      return;
    }
    if (req.method === 'POST' && path.pathname === streamPath) {
      const chunks = [];
      let bytes = 0;
      for await (const chunk of req) {
        bytes += chunk.length;
        assert(bytes <= 2 * 1024 * 1024, 'bounded fixture request');
        chunks.push(chunk);
      }
      assert(!req.headers.authorization && !req.headers.cookie);
      const turn = {body: JSON.parse(Buffer.concat(chunks)), aborted: false};
      receipt.streams.push(turn);
      res.once('close', () => { turn.aborted = !res.writableEnded; });
      res.writeHead(200, {
        'Content-Type': 'text/event-stream; charset=utf-8',
        'Cache-Control': 'no-store',
        'X-Content-Type-Options': 'nosniff',
      });
      res.write('data: {"delta":"R173 loopback stream is open."}\n\n');
      // No done frame, end(), or timeout. Only the client can stop this turn.
      return;
    }
    if (!allow(path, req.method)) {
      res.writeHead(403).end();
      return;
    }
    const headers = {};
    for (const name of ['accept', 'accept-encoding', 'content-type', 'content-length']) {
      if (req.headers[name]) headers[name] = req.headers[name];
    }
    if (req.headers.origin) headers.origin = daemon;
    const forward = request(path, {method: req.method, headers}, response => {
      res.writeHead(response.statusCode, response.headers);
      response.pipe(res);
    });
    forward.once('error', error => {
      if (res.destroyed) return;
      errors.push(error.message);
      if (!res.headersSent) res.writeHead(502);
      res.end();
    });
    res.once('close', () => forward.destroy());
    req.pipe(forward);
  }

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  try {
    const result = await run('http://127.0.0.1:' + server.address().port, receipt);
    assert.deepEqual(errors, [], 'loopback handler errors');
    return result;
  } finally {
    const closed = once(server, 'close');
    server.close();
    // Browser failure may leave the SSE and editor event source open.
    server.closeAllConnections();
    await closed;
  }
}
