/* Dedicated opt-in test. It is not loaded in the paired timing runs. */
(() => {
  const pathname = '/pkg/assets/fonts/NotoSansSC-VF.ttf';
  const xhr = XMLHttpRequest.prototype, originalOpen = xhr.open, originalSend = xhr.send;
  const gated = new WeakSet();
  const gate = { pending: false, done: false };
  let sendFont;
  xhr.open = function (method, url, ...rest) {
    const result = originalOpen.call(this, method, url, ...rest);
    if (new URL(url, location.href).pathname === pathname) gated.add(this);
    return result;
  };
  xhr.send = function (...args) {
    if (!gated.has(this) || sendFont) return originalSend.apply(this, args);
    gate.pending = true;
    this.addEventListener('readystatechange', () => {
      if (this.readyState === 4) gate.readyAt = performance.now();
    });
    this.addEventListener('loadend', () => {
      Object.assign(gate, { done: true, status: this.status, at: performance.now() });
    }, { once: true });
    sendFont = () => {
      gate.releasedAt = performance.now();
      originalSend.apply(this, args);
    };
  };

  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
  async function createMedia() {
    const canvas = document.createElement('canvas');
    canvas.width = 72;
    canvas.height = 48;
    const ctx = canvas.getContext('2d');
    const color = rgb => { ctx.fillStyle = rgb; ctx.fillRect(0, 0, 72, 48); };
    color('#0dcc74');
    const src = canvas.toDataURL();
    color('#8344cc');
    const poster = canvas.toDataURL();
    const stream = canvas.captureStream(24);
    const recorder = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp8' });
    const chunks = [];
    recorder.ondataavailable = e => chunks.push(e.data);
    const stopped = new Promise(resolve => { recorder.onstop = resolve; });
    recorder.start();
    for (let i = 0; i < 24; ++i) {
      color(i % 4 < 2 ? '#1482ee' : '#edb50f');
      await sleep(66);
    }
    recorder.stop();
    await stopped;
    for (const track of stream.getTracks()) track.stop();
    const video = new Blob(chunks, { type: 'video/webm' });
    return { src, poster, video, videoUrl: URL.createObjectURL(video) };
  }
  let owned;
  window.r15Assets = {
    gate: () => gate,
    releaseFont: () => sendFont(),
    async createMedia() {
      owned = await createMedia();
      return { videoBytes: owned.video.size };
    },
    loadMedia() {
      const doc = {
        version: '1.1', name: 'R15 disposable media', children: [],
        pages: [{ id: 'media', name: 'Media', children: [{
          type: 'frame', id: 'media-screen', screen: '/', name: 'Canvas image and DOM video',
          width: 320, height: 480, layout: 'none', clipContent: true, fill: [{ type: 'solid', color: '#1c252e' }],
          children: [
            { type: 'image', id: 'new-png', x: 24, y: 70, width: 110, height: 80, src: owned.src, objectFit: 'fill' },
            { type: 'image', id: 'video', x: 24, y: 195, width: 220, height: 140, src: owned.poster, objectFit: 'fill',
              video: { src: owned.videoUrl, muted: true, loop: true, autoplay: true } },
          ],
        }] }],
      };
      const transfer = new DataTransfer();
      transfer.items.add(new File([JSON.stringify(doc)], 'r15-disposable-media.op', { type: 'application/json' }));
      document.querySelector('#op').dispatchEvent(new DragEvent('drop', {
        bubbles: true, cancelable: true, dataTransfer: transfer,
      }));
      return doc.name;
    },
    video() {
      const video = document.querySelector('video');
      if (!video) return null;
      const geo = video.getBoundingClientRect();
      return {
        currentTime: video.currentTime, readyState: video.readyState, duration: video.duration,
        paused: video.paused, muted: video.muted, error: video.error?.message ?? null,
        cssRect: [geo.x, geo.y, geo.width, geo.height], decoded: video.getVideoPlaybackQuality().totalVideoFrames,
      };
    },
  };
})();
