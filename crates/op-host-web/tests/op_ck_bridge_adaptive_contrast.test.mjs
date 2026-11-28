import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const assets = new URL('../assets/canvaskit/', import.meta.url);
const init = require(fileURLToPath(new URL('canvaskit.js', assets)));
const CK = await init({ wasmBinary: await readFile(new URL('canvaskit.wasm', assets)) });
const source = async (path) => readFile(new URL(path, import.meta.url), 'utf8');
const moduleAt = async (path) =>
  import(`data:text/javascript;base64,${Buffer.from(await source(path)).toString('base64')}`);
const bridge = await moduleAt('../src/op_ck_bridge.js');
const { adaptiveContrastMaskFactory } = await moduleAt('../src/op_ck_adaptive_contrast.js');
const BLENDER = await source('../../op-editor-core/src/adaptive_contrast.sksl');
const maskSource = await source('../../op-editor-ui/src/widgets/canvas_pixel_grid.rs');
const MASK = maskSource.match(/const MASK: &str = r#"([\s\S]*?)"#;/)?.[1];
assert.ok(MASK, 'read the actual editor coverage shader');

const PALETTE = [
  ['000000', '131313'], ['757575', '7F7F7F'], ['767676', '6D6D6D'],
  ['7F7F7F', '757575'], ['808080', '767676'], ['FFFFFF', 'ECECEC'],
  ['FF0000', 'EC0000'], ['0000FF', '1313FF'], ['CC3300', 'D04213'],
  ['CF0DCC', 'D31FD0'], ['847614', '7A6D13'], ['9057DC', '8550CB'],
];
const bytes = (hex, a = 255) => [...Buffer.from(hex, 'hex'), a];
const unit = (byte) => byte / 255;
const fits = (actual, expected, tolerance = 1) => {
  assert.equal(actual[3], expected[3], 'destination alpha is unchanged');
  assert.ok(actual.slice(0, 3).every((channel, i) => Math.abs(channel - expected[i]) <= tolerance),
    `expected ${expected}, got ${actual}`);
};

const width = 204;
const height = 46;
const rect = [4, 6, 16 * PALETTE.length, 36];
const band = (...args) => rect.map((value, i) => args[i] ?? value);
const namedUniforms = ['phase', 'pitch', 'physicalScale'];
const arities = Uint32Array.of(2, 1, 1);
function tryMask(bridge, dpr, pitch, phase, opacity, mask = MASK) {
  return bridge.tryFillAdaptiveContrastMask(
    ...rect, mask, namedUniforms, Float32Array.of(...phase, pitch, dpr), arities, opacity,
  );
}

// Same production bridge and pinned CanvasKit as in the browser. This test
// substitutes the DOM surface selection so it can also exercise raster alpha.
async function withSurface(dpr, run, { supported = true, blender = BLENDER, displayDpr = dpr } = {}) {
  const info = {
    width: width * dpr,
    height: height * dpr,
    colorType: CK.ColorType.RGBA_8888,
    alphaType: CK.AlphaType.Premul,
    colorSpace: CK.ColorSpace.SRGB,
  };
  const memory = CK.Malloc(Uint8Array, info.width * info.height * 4);
  const surface = CK.MakeRasterDirectSurface(info, memory, info.width * 4);
  assert.ok(surface);
  const canvas = surface.getCanvas();
  const calls = { blender: 0, shader: 0 };
  const runtime = Object.create(CK.RuntimeEffect);
  runtime.MakeForBlender = supported ? (...args) => {
    calls.blender++;
    return CK.RuntimeEffect.MakeForBlender(...args);
  } : undefined;
  runtime.Make = (...args) => {
    calls.shader++;
    return CK.RuntimeEffect.Make(...args);
  };
  const canvasElement = {
    getContext: () => null,
    ownerDocument: { defaultView: { devicePixelRatio: displayDpr } },
  };
  globalThis.document = {
    getElementById: () => canvasElement,
    createElement: () => canvasElement,
  };
  globalThis.CanvasKitInit = async () => Object.assign(Object.create(CK), {
    MakeWebGLCanvasSurface: () => surface,
    RuntimeEffect: runtime,
  });
  globalThis.window = { CanvasKitInit: globalThis.CanvasKitInit };
  bridge.setImageCacheFactory(() => ({}));
  bridge.setAdaptiveContrastMaskFactory(adaptiveContrastMaskFactory(), blender);
  try {
    const op = await bridge.opCkInit('adaptive');
    const render = (paint) => {
      op.beginFrame();
      op.scale(dpr, dpr);
      op.clear(0, 0, 0, 0);
      try {
        paint(op);
        assert.equal(canvas.getSaveCount(), 2, 'the pass leaves clip and matrix state balanced');
      } finally {
        op.endFrame();
      }
      const data = canvas.readPixels(0, 0, { ...info, alphaType: CK.AlphaType.Unpremul });
      assert.ok(data);
      const at = (x, y) => Array.from(data.subarray((y * info.width + x) * 4, (y * info.width + x) * 4 + 4));
      return { at, data };
    };
    await run(render, calls);
  } finally {
    surface.delete();
    CK.Free(memory);
  }
}

function fillSwatches(op) {
  for (const [i, [off]] of PALETTE.entries()) {
    op.fillRect(...band(rect[0] + i * 16, null, 16), ...bytes(off).map(unit));
  }
}

test('adaptive contrast matches Pen swatches at aligned 800% and 1600% across DPR', async () => {
  for (const dpr of [1, 2]) {
    await withSurface(dpr, (render, calls) => {
      const { at: off } = render(fillSwatches);
      assert.deepEqual(calls, { blender: 0, shader: 0 }, 'no eager compile when grid is off');
      for (const pitch of [8, 16]) {
        const { at } = render((op) => {
          fillSwatches(op);
          assert.equal(tryMask(op, dpr, pitch, [8, 8], 0.15), true);
        });
        for (const [i, [original, on]] of PALETTE.entries()) {
          const x = (rect[0] + i * 16 + 8) * dpr;
          const y = (rect[1] + 8) * dpr;
          assert.deepEqual(off(x, y), bytes(original));
          assert.deepEqual(at(x + 2 * dpr, y - 3 * dpr), bytes(original), 'between grid lines');
          fits(at(x, y - 3 * dpr), bytes(on));
          assert.deepEqual(at(x, y), at(x, y - 3 * dpr), 'crossing is not painted twice');
        }
      }
      assert.deepEqual(calls, { blender: 1, shader: 1 }, 'both effects are compiled once');
    });
  }
});

test('fractional zoom follows device pixels with 15% peak and single crossing coverage', async () => {
  for (const dpr of [1, 2]) {
    await withSurface(dpr, (render) => {
      const { at } = render((op) => {
        op.fillRect(...rect, 0, 0, 0, 1);
        const pitch = (16 * dpr + 0.62) / dpr;
        assert.equal(tryMask(op, dpr, pitch, [1.902 / dpr, 1.902 / dpr], 0.15), true);
      });
      const [x0, y0] = [rect[0] * dpr, rect[1] * dpr];
      const sets = [[1, 2], [16 * dpr + 2, 16 * dpr + 3], [32 * dpr + 2, 32 * dpr + 3]];
      const observed = sets.map((pair) => pair.map((x) => at(x0 + x, y0 + 7)[0]));
      assert.deepEqual(observed, [[23, 15], [37, 1], [14, 25]]);
      const a = at(x0 + 1, y0 + 7)[0];
      const b = at(x0 + 7, y0 + 2)[0];
      assert.equal(at(x0 + 1, y0 + 2)[0], Math.max(a, b), 'unequal crossing uses the stronger arm');
      assert.deepEqual(at(x0 + 7, y0 + 7), bytes('000000'));
    });
  }
});

test('opacity is applied once and straight RGB is classified without changing alpha', async () => {
  await withSurface(1, (render) => {
    const { at } = render((op) => {
      op.fillRect(...band(null, null, 16), 0, 0, 0, unit(128));
      op.fillRect(...band(rect[0] + 16, null, 16), unit(200), unit(200), unit(200), unit(128));
      assert.equal(tryMask(op, 1, 8, [8, 8], 0.05), true);
    });
    fits(at(12, 11), [6, 6, 6, 128], 2);
    fits(at(28, 11), [195, 195, 195, 128], 2);
    assert.deepEqual(at(44, 11), [0, 0, 0, 0], 'zero-alpha destination is a no-op');
  });
});

test('the supersampled editor uses the same coverage in every backing pixel of one display pixel', async () => {
  await withSurface(2, (render, calls) => {
    const displayPixel = (at, x, y, expected) => {
      for (const dy of [0, 1]) for (const dx of [0, 1]) {
        assert.deepEqual(at(x * 2 + dx, y * 2 + dy), expected);
      }
    };
    for (const pitch of [8, 16]) {
      const { at } = render((op) => {
        fillSwatches(op);
        assert(tryMask(op, 2, pitch, [8, 8], 0.15));
      });
      // Aligned arms and their crossing must survive any 2:1 downsample.
      for (const [x, y] of [[12, 11], [16, 14], [12, 14]]) {
        displayPixel(at, x, y, bytes('131313'));
      }
      displayPixel(at, 16, 11, bytes('000000'));
    }
    const { at } = render((op) => {
      op.fillRect(...rect, 0, 0, 0, 1);
      assert(tryMask(op, 2, 16.62, [1.902, 1.902], 0.15));
    });
    displayPixel(at, 5, 13, [23, 23, 23, 255]);
    displayPixel(at, 6, 13, [15, 15, 15, 255]);
    displayPixel(at, 5, 8, [23, 23, 23, 255]);
    assert.deepEqual(calls, { blender: 1, shader: 2 }, 'mask and display sampler compile once each');
  }, { displayDpr: 1 });
});

test('missing APIs or rejected programs leave the canvas unchanged for the Rust fallback', async () => {
  for (const flags of [{ supported: false }, { blender: 'not SkSL' }, {}]) {
    await withSurface(1, (render, calls) => {
      const base = render(fillSwatches);
      const mask = flags.supported === false || flags.blender ? MASK : 'not SkSL';
      const after = render((op) => {
        fillSwatches(op);
        for (let i = 0; i < 2; i++) {
          assert.equal(tryMask(op, 1, 8, [8, 8], 0.15, mask), false);
        }
      });
      assert.deepEqual(after.data, base.data);
      assert.deepEqual(calls, {
        blender: flags.supported === false ? 0 : 1,
        shader: flags.supported === false || flags.blender ? 0 : 1,
      });
    }, flags);
  }
});
