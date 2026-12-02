// Animated Goodies previews share the painted canvas, not a DOM overlay.
// The caller paints a still first, supplies only clipped visible placements,
// and paints hover/focus controls afterward. This layer owns only media and
// GPU resources, never editor input, a document node, or canvas layout.

const assetPrefix = 'https://hctfc8iexhqk0x3o.public.blob.vercel-storage.com/goodies/shader-library/videos/';
const av1Mimes = new Set([
  'video/webm',
  'video/webm; codecs="av01.0.00M.08.0.111.01.01.01.0"',
  'video/webm; codecs="av01.0.04M.08.0.111.01.01.01.0"',
]);

function validAsset(url, mime) {
  const name = typeof url === 'string' && url.startsWith(assetPrefix) && url.slice(assetPrefix.length);
  return name?.length === 25 && /^[a-f0-9]{20}\.webm$/.test(name) && av1Mimes.has(mime);
}

export function createGoodiesVideoPainter({CK, document, surface, canvas, invalidate}) {
  const preference = document.defaultView?.matchMedia('(prefers-reduced-motion: reduce)');
  const players = new Map();
  const attempted = new Set();
  const failed = new Map();
  let dead = false;

  function dropTexture(entry) {
    const image = entry.image;
    entry.image = null;
    entry.surface = null;
    if (image) image.delete();
  }

  function release(entry) {
    if (players.get(entry.id) !== entry) return;
    players.delete(entry.id);
    const video = entry.video;
    if (entry.clock !== null) video.cancelVideoFrameCallback?.(entry.clock);
    video.removeEventListener('loadeddata', entry.dirty);
    video.removeEventListener('timeupdate', entry.dirty);
    video.removeEventListener('error', entry.fail);
    video.pause();
    video.removeAttribute('src');
    video.load();
    dropTexture(entry);
  }

  function clear() {
    for (const entry of players.values()) release(entry);
  }

  function preferenceChanged() {
    if (preference.matches) clear();
    if (!dead) invalidate();
  }
  preference?.addEventListener('change', preferenceChanged);

  function open(id, url, mime) {
    const video = document.createElement('video');
    if (!video.canPlayType(mime)) {
      failed.set(id, url);
      return null;
    }
    const entry = {id, url, video, clock: null, image: null, surface: null, pendingFrame: true};
    players.set(id, entry);
    entry.dirty = () => {
      if (players.get(id) !== entry) return;
      entry.pendingFrame = true;
      invalidate();
    };
    entry.fail = () => {
      if (players.get(id) !== entry) return;
      failed.set(id, url);
      release(entry);
      invalidate();
    };
    const tick = () => {
      if (players.get(id) !== entry) return;
      entry.dirty();
      entry.clock = video.requestVideoFrameCallback(tick);
    };
    video.crossOrigin = 'anonymous';
    video.muted = true;
    video.defaultMuted = true;
    video.playsInline = true;
    video.loop = true;
    video.autoplay = true;
    video.preload = 'none';
    video.setAttribute('aria-hidden', 'true');
    video.tabIndex = -1;
    video.addEventListener('loadeddata', entry.dirty);
    video.addEventListener('error', entry.fail);
    if (typeof video.requestVideoFrameCallback === 'function') {
      entry.clock = video.requestVideoFrameCallback(tick);
    } else {
      video.addEventListener('timeupdate', entry.dirty);
    }
    video.src = url;
    video.load();
    void video.play()?.catch(entry.fail);
    return entry;
  }

  function draw(id, url, mime, x, y, w, h) {
    if (dead || !Number.isSafeInteger(id) || id < 0 || !validAsset(url, mime) ||
        w <= 0 || h <= 0 || ![x, y, w, h].every(Number.isFinite)) return false;
    attempted.add(id);
    if (preference?.matches) return false;
    let entry = players.get(id);
    if (entry && entry.url !== url) {
      release(entry);
      entry = null;
    }
    if (failed.get(id) === url) return false;
    entry ??= open(id, url, mime);
    if (!entry || entry.video.readyState < 2 || !entry.video.videoWidth || !entry.video.videoHeight) return false;
    const target = surface();
    if (!target?.makeImageFromTextureSource) return false;
    if (entry.surface !== target) dropTexture(entry);
    if (!entry.image || entry.pendingFrame) {
      try {
        if (entry.image && target.updateTextureFromSource) {
          target.updateTextureFromSource(entry.image, entry.video);
        } else {
          dropTexture(entry);
          entry.image = target.makeImageFromTextureSource(entry.video);
          entry.surface = target;
        }
        entry.pendingFrame = false;
      } catch {
        // A denied or unavailable texture still leaves the painted poster.
        entry.fail();
        return false;
      }
    }
    if (!entry.image) return false;
    const vw = entry.video.videoWidth, vh = entry.video.videoHeight;
    const scale = Math.max(w / vw, h / vh), sw = w / scale, sh = h / scale;
    const src = CK.XYWHRect((vw - sw) / 2, (vh - sh) / 2, sw, sh);
    const dst = CK.XYWHRect(x, y, w, h);
    const painter = canvas();
    if (painter.drawImageRectOptions) {
      painter.drawImageRectOptions(entry.image, src, dst, CK.FilterMode.Linear, CK.MipmapMode.None, null);
    } else {
      painter.drawImageRect(entry.image, src, dst, null, false);
    }
    return true;
  }

  return {
    draw,
    beginFrame() { attempted.clear(); },
    endFrame() {
      for (const entry of players.values()) if (!attempted.has(entry.id)) release(entry);
      return attempted.size !== 0;
    },
    resetTextures() {
      for (const entry of players.values()) dropTexture(entry);
    },
    close() {
      clear();
      failed.clear();
      attempted.clear();
    },
    dispose() {
      dead = true;
      preference?.removeEventListener('change', preferenceChanged);
      clear();
      failed.clear();
      attempted.clear();
    },
  };
}

export function setGoodiesVideoRepaint(bridge, invalidate) {
  bridge.setGoodiesVideoRepaint(invalidate);
}
