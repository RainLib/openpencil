// Start Tracing on the isolated browser connection. Save the stream as Chrome
// supplied it, without expanding it into WebSocket events during the gesture.
import assert from 'node:assert/strict';
import { open, readFile, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { CDP } from '../r11-render-performance/cdp.mjs';

export const categories = ['blink.user_timing', 'benchmark', 'cc', 'gpu', 'graphics.pipeline', 'input',
  'latencyInfo', 'viz'];
export const pilotCategories = ['devtools.timeline', 'renderer.scheduler'];

export async function chromiumTrace(output) {
  const profiles = (await readdir(output)).filter(name => name.startsWith('chrome-profile-'));
  assert.equal(profiles.length, 1, 'expected one fresh, isolated Chrome profile');
  const [port, route] = (await readFile(join(output, profiles[0], 'DevToolsActivePort'), 'utf8')).trim().split('\n');
  const cdp = await CDP.connect(`ws://127.0.0.1:${port}${route}`);
  return {
    supported: async () => (await cdp.call('Tracing.getCategories')).categories,
    start: selected => cdp.call('Tracing.start', {
      traceConfig: { recordMode: 'recordUntilFull', includedCategories: selected },
      transferMode: 'ReturnAsStream', streamFormat: 'json', streamCompression: 'gzip',
    }),
    async end(path) {
      let listener, timeout;
      const finished = new Promise((resolve, reject) => {
        listener = ({ data }) => {
          const message = JSON.parse(data);
          if (message.method === 'Tracing.tracingComplete') resolve(message.params);
        };
        timeout = setTimeout(() => reject(Error('Tracing.tracingComplete timed out')), 30000);
        cdp.socket.addEventListener('message', listener);
      });
      try {
        await cdp.call('Tracing.end');
        const receipt = await finished;
        assert.equal(receipt.streamCompression, 'gzip');
        assert.equal(receipt.traceFormat, 'json');
        const handle = receipt.stream;
        const file = await open(path, 'wx');
        try {
          for (;;) {
            const part = await cdp.call('IO.read', { handle, size: 262144 });
            if (part.data) {
              assert(part.base64Encoded, 'expected a binary stream');
              await file.writeFile(Buffer.from(part.data, 'base64'));
            }
            if (part.eof) break;
          }
        } finally {
          await file.close();
          await cdp.call('IO.close', { handle });
        }
        assert(!receipt.dataLossOccurred, 'Chrome lost trace events');
        return { ...receipt, stream: undefined };
      } finally {
        clearTimeout(timeout);
        cdp.socket.removeEventListener('message', listener);
      }
    },
    close: () => cdp.socket.close(),
  };
}
