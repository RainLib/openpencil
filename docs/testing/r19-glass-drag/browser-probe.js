/* R19 observes real browser events, accepted frame requests, and the real
 * CanvasKit backdrop command. It neither generates inputs nor paints. */
(() => {
  const canvas = document.querySelector('#op');
  const clock = () => performance.now();
  const wantsGpu = document.currentScript.dataset.gpu === 'true';
  let scope, insideInput, insideRaf, seq = 0, drawing, ck, surface, gl, patched = false;
  const pointerEvents = ['pointerdown', 'pointermove', 'pointerup'];
  const inputNames = new Set(['mousedown', 'mousemove', 'mouseup', 'keydown']);
  const givenRaf = window.requestAnimationFrame;
  const rawContext = canvas.getContext;
  canvas.getContext = function (kind, ...args) {
    const context = rawContext.call(this, kind, ...args);
    if (context && kind.startsWith('webgl')) gl = context;
    return context;
  };

  const givenInit = window.CanvasKitInit;
  window.CanvasKitInit = async options => {
    ck = await givenInit(options);
    const original = ck.MakeWebGLCanvasSurface;
    ck.MakeWebGLCanvasSurface = function (id, ...args) {
      const made = original.call(this, id, ...args);
      if (id === canvas.id || id === canvas) surface = made;
      return made;
    };
    return ck;
  };

  function eventData(e) {
    return {
      eventAt: e.timeStamp, trusted: e.isTrusted, type: e.type, id: e.pointerId, pointerType: e.pointerType,
      offset: [e.offsetX, e.offsetY], client: [e.clientX, e.clientY], buttons: e.buttons, button: e.button, key: e.key,
      shift: e.shiftKey, meta: e.metaKey, ctrl: e.ctrlKey, alt: e.altKey,
    };
  }
  for (const type of pointerEvents) canvas.addEventListener(type, e => {
    if (scope) scope.pointers.push({
      ...eventData(e), deliveredAt: clock(),
      coalesced: e.getCoalescedEvents?.()?.map(eventData),
    });
  }, { capture: true, passive: true });

  const activeRequests = new Set();
  const importedListeners = [];
  function tapWasmListeners(target, name) {
    const add = target.addEventListener;
    target.addEventListener = function (type, fn, ...rest) {
      if (!inputNames.has(type) || typeof fn !== 'function' || !/wasm-function\[|wasm:\/\//.test(new Error().stack)) {
        return add.call(this, type, fn, ...rest);
      }
      importedListeners.push([name, type]);
      return add.call(this, type, function (event) {
        if (!scope) return fn.call(this, event);
        const record = { ...eventData(event), target: name, index: ++seq, started: clock(),
          pendingAtEntry: [...activeRequests].map(r => r.id), armed: [] };
        scope.inputs.push(record);
        const previous = insideInput;
        insideInput = record;
        try { return fn.call(this, event); }
        finally {
          record.ended = clock();
          insideInput = previous;
        }
      }, ...rest);
    };
  }
  tapWasmListeners(canvas, 'canvas');
  tapWasmListeners(window, 'window');

  window.requestAnimationFrame = function (fn) {
    const request = scope && insideInput
      ? { id: ++seq, from: insideInput.index, at: clock(), label: scope.label } : null;
    if (request) {
      insideInput.armed.push(request.id);
      scope.requests.push(request);
      activeRequests.add(request);
    }
    return givenRaf.call(this, function (time) {
      if (request) {
        activeRequests.delete(request);
        request.calledAt = clock();
        request.rafTimestamp = time;
      }
      const prior = insideRaf;
      insideRaf = { time, request: request?.id, input: request?.from, enteredAt: clock() };
      try { return fn.call(this, time); }
      finally { insideRaf = prior; }
    });
  };

  let ext, pending = [], gpuPoll;
  function startGpu(frame) {
    if (!scope.gpuSupported) return;
    if (gl.getParameter(ext.GPU_DISJOINT_EXT) || gl.getQuery(ext.TIME_ELAPSED_EXT, gl.CURRENT_QUERY)) {
      frame.gpu = { skipped: 'disjoint or nested query' };
      return;
    }
    const query = gl.createQuery();
    if (!query) return;
    gl.beginQuery(ext.TIME_ELAPSED_EXT, query);
    frame.__query = query;
  }
  function pollGpu() {
    gpuPoll = undefined;
    const disjoint = gl.getParameter(ext.GPU_DISJOINT_EXT);
    pending = pending.filter(({ q, frame }) => {
      if (!disjoint && !gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE)) return true;
      frame.gpu = disjoint ? { invalid: 'disjoint', readyAt: clock() }
        : { nanoseconds: gl.getQueryParameter(q, gl.QUERY_RESULT), readyAt: clock() };
      gl.deleteQuery(q);
      return false;
    });
    if (pending.length) gpuPoll = setTimeout(pollGpu, 8);
  }
  function finishGpu(frame) {
    const q = frame.__query;
    if (!q) return;
    gl.endQuery(ext.TIME_ELAPSED_EXT);
    delete frame.__query;
    pending.push({ q, frame });
    if (!gpuPoll) gpuPoll = setTimeout(pollGpu, 8);
  }
  function pixels(frame) {
    if (!scope.points || !surface || !ck) return;
    frame.pixels = scope.points.map(p => {
      const before = clock();
      const rgba = surface.getCanvas().readPixels(Math.floor(p[0] * devicePixelRatio),
        Math.floor(p[1] * devicePixelRatio),
        { width: 1, height: 1, colorType: ck.ColorType.RGBA_8888,
          alphaType: ck.AlphaType.Unpremul, colorSpace: ck.ColorSpace.SRGB });
      return { point: p, rgb: rgba ? [...rgba.slice(0, 3)] : null, before, after: clock() };
    });
  }
  function tap(bridge, name, invoke) {
    const original = bridge[name];
    bridge[name] = function (...args) {
      if (!scope) return original.apply(this, args);
      return invoke(args, () => original.apply(this, args));
    };
  }
  window.r19 = {
    begin(label, { points = null, stack = true } = {}) {
      if (scope) throw Error('R19 trace already active');
      const gpu = wantsGpu && label.includes('drag');
      ext = gpu ? gl?.getExtension('EXT_disjoint_timer_query_webgl2') : null;
      scope = { label, started: clock(), points, inputs: [], pointers: [], draws: [], requests: [],
        gpuRequested: gpu, gpuSupported: Boolean(ext), wasmListeners: importedListeners };
      if (stack) window.r15.start(label, true);
      scope.stack = stack;
    },
    async end() {
      const final = scope;
      final.ended = clock();
      scope = undefined;
      if (final.stack) final.owners = window.r15.stop();
      if (pending.length) {
        const until = clock() + 240;
        while (pending.length && clock() < until) await new Promise(r => setTimeout(r, 10));
        for (const { q, frame } of pending) {
          frame.gpu = { invalid: 'query not ready within observation tail' };
          gl.deleteQuery(q);
        }
        if (gpuPoll) clearTimeout(gpuPoll);
        pending = [];
        gpuPoll = undefined;
      }
      return final;
    },
    observeBridge(bridge) {
      tap(bridge, 'beginFrame', (args, render) => {
        drawing = { begin: clock(), raf: insideRaf, glass: null, effects: {} };
        startGpu(drawing);
        return render();
      });
      for (const name of ['beginTextureLayer', 'drawTextureShader', 'finishTextureLayer']) {
        tap(bridge, name, (args, render) => {
          if (!drawing) return render();
          const t = clock();
          const value = render();
          const stat = drawing.effects[name] ??= { count: 0, cpuMs: 0, declined: 0 };
          stat.count++;
          stat.cpuMs += clock() - t;
          if (value === false) stat.declined++;
          if (name === 'drawTextureShader' && args[5]?.includes('tex.eval(p-float2(8,0))')) {
            drawing.glass = { rect: args.slice(0, 5), rasterized: value };
          }
          return value;
        });
      }
      tap(bridge, 'endFrame', (args, render) => {
        if (!drawing) return render();
        drawing.endCall = clock();
        const result = render();
        drawing.submit = clock();
        finishGpu(drawing);
        pixels(drawing);
        scope.draws.push(drawing);
        drawing = undefined;
        return result;
      });
      if (!patched) {
        patched = true;
        const begin = window.r11.begin;
        const end = window.r11.end;
        window.r11.begin = label => {
          if (label.includes('drag') || label.includes('idle')) window.r19.begin(label, { stack: !wantsGpu });
          return begin(label);
        };
        window.r11.end = async () => {
          const recording = end();
          if (scope) recording.r19 = await window.r19.end();
          return recording;
        };
      }
      return bridge;
    },
  };
})();
