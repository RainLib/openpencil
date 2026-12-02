/* Test-only attribution over the actual browser rAF and product bridge. */
(() => {
  const nativeRaf = window.requestAnimationFrame;
  let segment, frame, activeRaf, serial = 0;
  const now = () => performance.now();
  Error.stackTraceLimit = 32;
  const wasmStack = () => {
    // Raw function indices and program counters. Resolve them offline only
    // after verifying every executable section against the symbol specimen.
    return Array.from(new Error().stack.matchAll(/wasm-function\[(\d+)\]:(0x[0-9a-f]+)/g),
      row => [Number(row[1]), row[2]]);
  };
  const trail = () => {
    const frames = wasmStack();
    const key = JSON.stringify(frames);
    if (!segment.stackIds.has(key)) {
      segment.stackIds.set(key, segment.stacks.length);
      segment.stacks.push(frames);
    }
    return segment.stackIds.get(key);
  };
  window.requestAnimationFrame = function (cb) {
    const scheduledIn = segment?.id;
    const from = segment?.attribution ? trail() : null;
    return nativeRaf.call(this, function (time) {
      const parent = activeRaf;
      activeRaf = { id: ++serial, time, entered: now() };
      if (scheduledIn === segment?.id) activeRaf.from = from;
      try { return cb.call(this, time); }
      finally { activeRaf = parent; }
    });
  };
  const observe = (bridge, name, tap) => {
    const inherited = bridge[name];
    if (typeof inherited !== 'function') throw new Error('Missing production bridge method ' + name);
    bridge[name] = function (...args) { return tap(inherited.bind(this), args); };
  };
  window.r15 = {
    observeBridge(bridge) {
      observe(bridge, 'beginFrame', (invoke, args) => {
        if (segment) frame = {
          begin: now(), raf: activeRaf ?? null,
          stack: segment.attribution ? trail() : null, shader: [], vector: [],
        };
        return invoke(...args);
      });
      observe(bridge, 'endFrame', (invoke, args) => {
        const result = invoke(...args);
        if (segment && frame) {
          frame.end = now();
          segment.submits.push(frame);
          frame = undefined;
        }
        return result;
      });
      for (const [name, k] of [['fillRoundRectShader', 5], ['fillRoundRectShaderPerCorner', 8]]) {
        observe(bridge, name, (invoke, args) => {
          if (frame) {
            const src = args[k], keys = args[k+1], vals = args[k+2], arities = args[k+3];
            const screen = src.includes('0.22 + 0.70') ? 'A' : src.includes('0.18 + 0.72') ? 'B' : null;
            if (screen) {
              let offset = 0;
              for (let i = 0; i < keys.length; ++i) {
                if (keys[i] === 'time') {
                  frame.shader.push({ screen, time: vals[offset], opacity: args[k+4] });
                }
                offset += arities[i];
              }
            }
          }
          return invoke(...args);
        });
      }
      observe(bridge, 'fillSvgPathInRect', (invoke, args) => {
        if (frame && args[0].includes('L 24 0 L 48 24 L 72 0')) {
          frame.vector.push(args.slice(1, 5));
        }
        return invoke(...args);
      });
      return bridge;
    },
    start(label, attribution = true) {
      if (segment) throw new Error('an observation is already running');
      const target = {
        id: ++serial, label, attribution, began: now(), stackIds: new Map(),
        raf: [], submits: [], stacks: [], events: [],
      };
      segment = target;
      function next(ts) {
        if (segment !== target) return;
        target.raf.push({ time: ts, entered: now() });
        target.next = nativeRaf.call(window, next);
      }
      target.next = nativeRaf.call(window, next);
    },
    stop() {
      const target = segment;
      if (!target) throw new Error('no active observation');
      target.ended = now();
      cancelAnimationFrame(target.next);
      segment = undefined;
      delete target.next;
      delete target.stackIds;
      return target;
    },
    state() {
      return {
        fullscreen: Boolean(document.fullscreenElement), controls: window.r11.controls(),
        reduced: window.matchMedia('(prefers-reduced-motion: reduce)').matches,
        focus: document.activeElement?.tagName ?? null,
        pressed: [...document.querySelectorAll('button[aria-pressed=true]')].map(x => x.getAttribute('aria-label')),
      };
    },
    async bounds(data, rgb) {
      const bitmap = await createImageBitmap(new Blob([Uint8Array.from(atob(data), c => c.charCodeAt(0))]));
      const { width, height } = bitmap;
      const k = width / innerWidth;
      const ctx = new OffscreenCanvas(width, height).getContext('2d', { willReadFrequently: true });
      ctx.drawImage(bitmap, 0, 0);
      bitmap.close();
      const pixels = ctx.getImageData(0, 0, width, height).data;
      let l = width, r = 0, t = height, b = 0, n = 0;
      for (let y = 0; y < height; ++y) {
        for (let x = 0; x < width; ++x) {
          const i = 4 * (y * width + x);
          if (rgb.every((v, j) => v === pixels[i+j])) {
            l = Math.min(l, x); r = Math.max(r, x + 1);
            t = Math.min(t, y); b = Math.max(b, y + 1); n++;
          }
        }
      }
      return n ? [l/k, t/k, r/k, b/k, n] : null;
    },
  };
  for (const type of ['keydown', 'mousedown', 'mouseup', 'wheel', 'fullscreenchange', 'visibilitychange', 'drop']) {
    window.addEventListener(type, e => {
      if (segment) segment.events.push({
        type, trusted: e.isTrusted, time: e.timeStamp, entry: now(), key: e.key,
        x: e.clientX, y: e.clientY, fullscreen: Boolean(document.fullscreenElement),
        visibility: document.visibilityState, target: e.target?.tagName,
      });
    }, true);
  }
})();
