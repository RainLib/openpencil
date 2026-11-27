// Test-only observers for the production CanvasKit mount. The native clocks,
// requestAnimationFrame, WebGL options and application event handlers are unchanged.
const canvas = document.querySelector('#op');
const raf = requestAnimationFrame.bind(window);
const now = () => performance.now();
let active, surface, CK, gl, frame, sequence = 0, probe;
const counters = ['beginTextureLayer', 'finishTextureLayer', 'drawTextureShader',
  'filterTextureLayer', 'fillRoundRectShader'];

const oldContext = canvas.getContext.bind(canvas);
canvas.getContext = (kind, ...rest) => {
  const ctx = oldContext(kind, ...rest);
  if (ctx && /^webgl/.test(kind)) gl = ctx;
  return ctx;
};

function environment() {
  const ext = gl?.getExtension('WEBGL_debug_renderer_info');
  const get = name => gl?.getParameter(name) ?? null;
  return {
    userAgent: navigator.userAgent,
    timeOrigin: performance.timeOrigin,
    viewport: [innerWidth, innerHeight, devicePixelRatio],
    backing: [canvas.width, canvas.height],
    visibility: document.visibilityState,
    hasFocus: document.hasFocus(),
    canvasKitGpu: surface?.reportBackendTypeIsGPU?.() ?? null,
    contextAttributes: gl?.getContextAttributes() ?? null,
    glVersion: gl ? get(gl.VERSION) : null,
    glRenderer: gl ? get(gl.RENDERER) : null,
    glVendor: gl ? get(gl.VENDOR) : null,
    unmaskedRenderer: ext ? get(ext.UNMASKED_RENDERER_WEBGL) : null,
    unmaskedVendor: ext ? get(ext.UNMASKED_VENDOR_WEBGL) : null,
    timerQuerySupported: gl?.getSupportedExtensions().includes('EXT_disjoint_timer_query_webgl2') ?? false,
  };
}

function notePixel(timing) {
  if (!probe || probe.changed) return;
  const t = now();
  const rgba = surface.getCanvas().readPixels(probe.x, probe.y, {
    width: 1, height: 1, colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Unpremul, colorSpace: CK.ColorSpace.SRGB,
  });
  const end = now();
  const rgb = rgba ? [...rgba.slice(0, 3)] : null;
  const changed = rgb !== null && rgb.some((value, i) => Math.abs(value - probe.rgb[i]) >= 4);
  probe.samples.push({ frame: timing.id, submitMs: timing.endMs, startMs: t, endMs: end, rgb, changed });
  probe.changed = changed;
}

function observeBridge(bridge) {
  const begin = bridge.beginFrame;
  const end = bridge.endFrame;
  bridge.beginFrame = function (...args) {
    if (active || probe) {
      frame = { id: ++sequence, startMs: now(), calls: {}, declinedTextures: 0, declinedShaders: 0 };
    }
    return begin.apply(this, args);
  };
  bridge.endFrame = function (...args) {
    const t = frame ? now() : 0;
    const result = end.apply(this, args);
    if (frame) {
      frame.endCallMs = t;
      frame.endMs = now();
      if (active) active.draws.push(frame);
      if (probe) notePixel(frame);
      frame = undefined;
    }
    return result;
  };
  for (const name of counters) {
    const original = bridge[name];
    if (typeof original !== 'function') throw new Error(`Missing bridge method ${name}`);
    bridge[name] = function (...args) {
      if (frame) frame.calls[name] = (frame.calls[name] ?? 0) + 1;
      const result = original.apply(this, args);
      if (frame && !result && name === 'beginTextureLayer') frame.declinedTextures++;
      if (frame && !result && name === 'drawTextureShader') frame.declinedShaders++;
      return result;
    };
  }
  return bridge;
}

function recordRaf(timestamp) {
  if (!active) return;
  active.raf.push({ timestamp, enteredMs: now() });
  active.rafHandle = raf(recordRaf);
}

for (const type of ['mousedown', 'mouseup', 'mousemove', 'wheel', 'keydown']) {
  canvas.addEventListener(type, e => {
    if (!active) return;
    active.inputs.push({
      type, enteredMs: now(), eventMs: e.timeStamp, trusted: e.isTrusted,
      x: e.clientX, y: e.clientY, buttons: e.buttons, button: e.button,
      dx: e.deltaX, dy: e.deltaY, deltaMode: e.deltaMode,
      ctrl: e.ctrlKey, shift: e.shiftKey, meta: e.metaKey, alt: e.altKey,
    });
  }, { capture: true, passive: true });
}

async function load(key) {
  if (!['vector', 'ordinary-effects', 'glass-masks', 'routed'].includes(key)) {
    throw new Error('Unknown repository fixture');
  }
  const response = await fetch(`/fixtures/${key}.op`);
  if (!response.ok) throw new Error(`Fixture ${key}: ${response.status}`);
  const transfer = new DataTransfer();
  transfer.items.add(new File([await response.blob()], `${key}.op`, { type: 'application/json' }));
  // Only fixture load is synthesized. Measured editor input must be trusted.
  canvas.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
}

function color(hex) { return [0, 2, 4].map(i => Number.parseInt(hex.slice(i, i + 2), 16)); }

// Scan a composited PNG captured outside the measured interval. No change to
// preserveDrawingBuffer or GPU readbacks during the cadence measurements.
async function imagePixels(data) {
  const bytes = Uint8Array.from(atob(data), c => c.charCodeAt(0));
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
  const { width, height } = bitmap;
  const k = width / innerWidth;
  const off = new OffscreenCanvas(width, height);
  const ctx = off.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(bitmap, 0, 0);
  bitmap.close();
  const pixels = ctx.getImageData(0, 0, width, height).data;
  return { width, height, k, pixels };
}

function sampleImage({ width, height, k, pixels }, [x, y]) {
  const ix = Math.floor(x * k), iy = Math.floor(y * k);
  if (ix < 0 || iy < 0 || ix >= width || iy >= height) return null;
  const i = 4 * (iy * width + ix);
  return [...pixels.subarray(i, i + 3)];
}

async function inspectImage(data, scene) {
  const image = await imagePixels(data);
  const { width, height, k, pixels } = image;
  const anchor = color(scene.anchor.rgb);
  let left = width, right = 0, top = height, bottom = 0, matches = 0;
  const xmin = Math.floor(388 * k), ymin = Math.floor(132 * k), ymax = Math.ceil((innerHeight - 95) * k);
  for (let y = ymin; y < ymax; ++y) {
    let run = -1;
    for (let x = xmin; x <= width; ++x) {
      const i = 4 * (y * width + x);
      const equal = x < width && pixels[i] === anchor[0] && pixels[i + 1] === anchor[1] && pixels[i + 2] === anchor[2];
      if (equal) { if (run < 0) run = x; continue; }
      if (run >= 0 && x - run >= Math.max(4, 5 * k)) {
        left = Math.min(left, run); right = Math.max(right, x);
        top = Math.min(top, y); bottom = Math.max(bottom, y + 1); matches += x - run;
      }
      run = -1;
    }
  }
  if (matches < 64) throw new Error(`No visible anchor ${scene.anchor.rgb}`);
  const [ax, ay, aw, ah] = scene.anchor.doc;
  const scaleX = (right - left) / (aw * k), scaleY = (bottom - top) / (ah * k);
  // The scan may omit anti-aliased pixels at every edge. Keep the larger
  // dimension readout independent when evaluating geometry and changes.
  const scale = (scaleX + scaleY) / 2;
  const ox = left / k - ax * scale, oy = top / k - ay * scale;
  const point = ([x, y]) => [ox + x * scale, oy + y * scale];
  const sample = point => sampleImage(image, point);
  const dragPoint = scene.drag ? point(scene.drag.doc) : null;
  const dragCheck = scene.drag ? point(scene.drag.checkDoc ?? scene.drag.doc) : null;
  return {
    image: [width, height], scale, scaleX, scaleY, origin: [ox, oy],
    bounds: [left / k, top / k, right / k, bottom / k], matches,
    dragPoint, dragCheck, dragRgb: dragCheck && sample(dragCheck),
    translatedDragRgb: dragCheck && scene.screenDragDelta && sample(dragCheck.map((p, i) => p + scene.screenDragDelta[i])),
    checks: scene.checks.map(p => ({ ...p, point: point(p.at), observed: sample(point(p.at)) })),
  };
}

window.r11 = {
  ready: false,
  observeBridge, environment, load, inspectImage,
  async pixelsFromImage(data, points) {
    const image = await imagePixels(data);
    return points.map(point => sampleImage(image, point));
  },
  begin(label) {
    if (active) throw new Error('measurement already active');
    active = { label, startedMs: now(), raf: [], inputs: [], draws: [] };
    active.rafHandle = raf(recordRaf);
    return active.startedMs;
  },
  end() {
    const result = active;
    result.endedMs = now();
    cancelAnimationFrame(result.rafHandle);
    delete result.rafHandle;
    active = undefined;
    return result;
  },
  armProbe(x, y, rgb) {
    probe = { x: Math.floor(x * devicePixelRatio), y: Math.floor(y * devicePixelRatio), rgb, samples: [] };
  },
  takeProbe() { const result = probe; probe = undefined; return result; },
  controls() { return [...document.querySelectorAll('button[aria-label]')].map(b => b.getAttribute('aria-label')); },
};

const init = window.CanvasKitInit;
window.CanvasKitInit = async options => {
  CK = await init({ ...options, locateFile: file => `/canvaskit/${file}` });
  const make = CK.MakeWebGLCanvasSurface.bind(CK);
  CK.MakeWebGLCanvasSurface = (id, ...args) => {
    const result = make(id, ...args);
    if (id === canvas.id || id === canvas) surface = result;
    return result;
  };
  return CK;
};
canvas.width = Math.round(canvas.clientWidth * devicePixelRatio);
canvas.height = Math.round(canvas.clientHeight * devicePixelRatio);
try {
  const product = await import('/pkg/op_host_web.js');
  await product.default();
  await product.mount_ck('op');
  window.r11.ready = true;
} catch (error) {
  window.r11.error = String(error?.stack ?? error);
  throw error;
}
