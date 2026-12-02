// Staged evidence only. Observe the real file-bound pull, sync and save.
// Neither this nor the imported MP4 tap changes a request or reply.
import './unified-mp4-tap.js';

const observed = new Set(['/api/mcp/document', '/api/file/save']);
const wire = [];
const requests = new WeakMap();
const open = XMLHttpRequest.prototype.open;
XMLHttpRequest.prototype.open = function (method, url, ...args) {
  const target = new URL(url, location.href);
  if (target.origin === location.origin && observed.has(target.pathname)) {
    requests.set(this, { method, path: target.pathname });
  } else {
    requests.delete(this);
  }
  return open.call(this, method, url, ...args);
};
const send = XMLHttpRequest.prototype.send;
XMLHttpRequest.prototype.send = function (body) {
  const row = requests.get(this);
  if (row) {
    if (typeof body === 'string') row.body = JSON.parse(body);
    wire.push(row);
    this.addEventListener('loadend', () => {
      row.status = this.status;
      try {
        if (this.status >= 200 && this.status < 300) row.reply = JSON.parse(this.responseText);
      } catch {
        // Non-JSON transport failures remain visible via status.
      }
    }, { once: true });
  }
  return send.call(this, body);
};

window.__r26 = { wire: () => wire };
