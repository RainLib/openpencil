// Opt-in receipt tap installed only into a staged local debug bundle.
// It calls the original fetch, CanvasKit and anchor download methods and
// never substitutes response, pixels or file bytes.
let run;
const waitFor = [];
const realFetch = window.fetch.bind(window);

window.fetch = async function (input, init) {
  const url = new URL(input instanceof Request ? input.url : input, location.href);
  const method = input instanceof Request ? input.method : (init?.method ?? 'GET');
  if (!run || !['/api/mcp/server', '/api/export/motion'].includes(url.pathname)) {
    return realFetch(input, init);
  }
  const row = { transport: 'fetch', method, url: url.href };
  if (input instanceof Request) {
    Object.assign(row, { mode: input.mode, credentials: input.credentials, redirect: input.redirect });
    if (method === 'POST') waitFor.push(input.clone().text().then(text => {
      row.requestBytes = new TextEncoder().encode(text).length;
      row.body = JSON.parse(text);
    }));
  }
  run.requests.push(row);
  const started = performance.now();
  try {
    const response = await realFetch(input, init);
    row.status = response.status;
    waitFor.push(response.clone().text().then(text => {
      row.bodyReceiptMs = Math.round((performance.now() - started) * 100) / 100;
      row.responseBytes = new TextEncoder().encode(text).length;
      if (url.pathname === '/api/export/motion' && response.ok) row.reply = JSON.parse(text);
    }));
    return response;
  } catch (error) {
    row.networkError = String(error);
    throw error;
  }
};

const xhrOpen = XMLHttpRequest.prototype.open;
XMLHttpRequest.prototype.open = function (method, input, ...args) {
  const url = new URL(input, location.href);
  if (run && url.pathname === '/api/export/motion') {
    run.requests.push({ transport: 'xhr', method, url: url.href });
  }
  return xhrOpen.call(this, method, input, ...args);
};

const blobs = new Map();
const create = URL.createObjectURL.bind(URL);
const revoke = URL.revokeObjectURL.bind(URL);
URL.createObjectURL = blob => {
  const url = create(blob);
  if (run && blob.type === 'video/mp4') blobs.set(url, blob);
  return url;
};
URL.revokeObjectURL = url => {
  blobs.delete(url);
  return revoke(url);
};

function asBase64(bytes) {
  const chunks = [];
  for (let i = 0; i < bytes.length; i += 8_192) {
    chunks.push(String.fromCharCode(...bytes.subarray(i, i + 8_192)));
  }
  return btoa(chunks.join(''));
}

const anchorClick = HTMLAnchorElement.prototype.click;
HTMLAnchorElement.prototype.click = function () {
  const blob = blobs.get(this.href);
  if (run && blob && this.download.endsWith('.mp4')) {
    const download = { fileName: this.download, mime: blob.type, bytes: blob.size };
    run.downloads.push(download);
    waitFor.push(blob.arrayBuffer().then(bytes => {
      download.base64 = asBase64(new Uint8Array(bytes));
    }));
  }
  return anchorClick.call(this);
};

window.__r23 = {
  arm(label) {
    if (run) throw new Error('Finish the previous receipt first');
    run = { label, origin: location.origin, requests: [], downloads: [], localSurfaces: [] };
    waitFor.length = 0;
    return label;
  },
  markSurface(width, height) {
    run?.localSurfaces.push([width, height]);
  },
  async receipt() {
    if (!run) throw new Error('No receipt armed');
    await Promise.all(waitFor);
    const value = run;
    run = undefined;
    return value;
  },
  async openFixture() {
    const fixture = await realFetch('/pkg/unified-source.op').then(response => response.text());
    const transfer = new DataTransfer();
    transfer.items.add(new File([fixture], 'unified-source.op', { type: 'application/json' }));
    return document.querySelector('#op').dispatchEvent(new DragEvent('drop', {
      bubbles: true, cancelable: true, dataTransfer: transfer,
    }));
  },
};
