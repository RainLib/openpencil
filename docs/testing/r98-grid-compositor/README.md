# R98 · Pen pixel-grid compositing audit

**Recommendation** — Keep R96’s position, visibility and coverage, and replace Difference with a direct runtime blender on supported editor backends. In the measured swatches, the grid mixes either white or black into the **encoded sRGB** backdrop. It selects the tint from **linear sRGB relative luminance**, with a switch at about `0.179129`. The pinned CanvasKit WebGL2 proof matched 12 of 12 selected Pen swatches byte for byte. This is an audit and standalone proof, with no production edits.

## Observations

Fresh anonymous [Pen](https://app.pen.dev/) on 2026-11-28 in macOS Chrome `158.0.8127.37`, 1440×960 CSS, forced sRGB. Each disposable profile loaded online, then CDP cut the network and asserted `navigator.onLine === false` **before** drawing the synthetic 6×6 document-pixel swatches through the editor UI. Each pair used the actual **Show pixel grid** switch, which was initially on. The 13 pairs cover 800% and 1600% dark at DPR 1 and 2, 1600% light before and after Space-drag at both DPRs, a dense color boundary sweep, and two fractional zoom probes. The analysis checks that every swatch interior used for a measurement has the exact authored OFF bytes.

| OFF → ON at 800% or 1600%, centered 0.5 device px from the line | Tint |
| --- | --- |
| `#000000 → #131313`, `#18181B → #29292C` | White |
| `#757575 → #7F7F7F`, `#767676 → #6D6D6D` | White, black respectively |
| `#7F7F7F → #757575`, `#808080 → #767676` | Black |
| `#F6F6F6 → #E4E4E4`, `#FFFFFF → #ECECEC` | Black |
| `#FF0000 → #EC0000`, `#00FF00 → #00EC00`, `#0000FF → #1313FF` | Black, black, white |
| `#CC3300 → #D04213`, `#FF00FF → #EC00EC` | White, black |
| `#CF0DCC → #D31FD0`, `#847614 → #7A6D13` | White, black |

- **Tint selection.** Linearize the OFF sRGB channels and compute `Y = dot(linearRGB, [0.2126, 0.7152, 0.0722])`. The highest-Y white sample `#CF0DCC` and lowest-Y black sample `#847614` bracket the switch between `0.179128790747` and `0.179129070419`. The bracket is within `6e-9` of the ideal equal-contrast crossover `sqrt(0.05 × 1.05) − 0.05 ≈ 0.179128785`. This is consistent with picking whichever of black and white has higher relative contrast. It does not establish Pen’s exact constant, precision or tie rule. Encoded 709 or 601, linear 601 and max-RGB cannot separate the measured tints with any single cutoff. [W3C relative luminance](https://www.w3.org/TR/WCAG22/#dfn-relative-luminance), [contrast ratio](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio).
- **Opacity and coverage.** An encoded-sRGB mix at 7.5% per half-covered sample fits all 68 distinct aligned swatches within one 8-bit code. Mixing white at 7.5% in linear light would send `#000000` to about `#4D4D4D`, not `#131313`. The dark/light bare canvas agrees byte for byte with the equivalent solid swatches. Pitch was 8/16 CSS px at 800%/1600%. An aligned black swatch has two adjacent device pixels at 19 each per line. Fractional zoom displayed 1662% at DPR 1 and 1631% at DPR 2, producing adjacent pairs such as `[23,15]`, `[37,1]`, `[14,25]` on black. The 38–39 byte sums support a 15% peak with a one-device-pixel triangular coverage ramp. At all sampled black intersections coverage was exactly `max(x,y)` in the PNG, with no accumulation. The Space-drag actually moved both the shape and grid by `[19,11]` and `[38,22]` physical px at DPR 1 and 2. It did not produce fractional physical phase, which is why the fractional zoom captures are included.
- **Difference is observably wrong.** At the same nominal coverage, white Difference predicts almost no change on `#7F7F7F` and nonzero green/blue channels on pure red. Pen darkens the gray by 10 codes and stays pure red. This is an analytical comparison with the committed blend, not a new integrated OpenPencil run.

## Backend choice and proposed seam

Baseline is worker commit `aab33f530` (R96, following R93 `103b9cef7`), now present on the coordinator branch as `5ffcd7349`. Current interfaces were checked at parent `94cb3ad22` and Jian `1963ccb809`. `canvas_pixel_grid.rs` paints its document-aligned procedural mask after the scene and before chrome. `RenderBackend` is the object-safe `jian_widgets::painter::Painter` re-export. Today `fill_round_rect_shader` only supplies the source, and `push_composite_layer` uses a fixed `ImageBlendMode` with bounded `saveLayer`. Neither can select tint from the actual destination. `DstIn` masks and backdrop blur solve different problems.

- **Native Skia** — `op-host-native/src/backend/frame_backend.rs` delegates to `skia/layer.rs` and `skia/gradient.rs`. Locked `skia-safe` 0.97.2 exposes `RuntimeEffect::make_for_blender`, `make_blender` and `Paint::set_blender`. Install the procedural mask as the source shader and the adaptive effect as the blender on one clipped rect draw. The native GL frame is tagged sRGB. API and surface review only, no native execution. [Skia Runtime Effects and color spaces](https://skia.org/docs/user/sksl/).
- **CanvasKit** — `op-host-web/src/canvaskit/{backend,bindings}.rs` and `op_ck_bridge.js` already bind source shaders and fixed blends. The read-only, pinned `canvaskit-wasm@0.40.0` WebGL2 proof used the same default `MakeWebGLCanvasSurface` entry point and exercised `RuntimeEffect.MakeForBlender`, a float uniform, and `Paint.setBlender`. One paint matched all 12 checked Pen pixels both on one arm and at its crossing, without app pixel reads or surface snapshots. Passing 0.15 through `Paint.setAlphaf` instead matched 10/12 and missed two by one code, consistent with early paint-alpha quantization. Keep opacity as a float and multiply once inside the blender.
- **Existing texture capture is not a drop-in.** Parent `frame_texture.rs` and `op_ck_texture_pipeline.js` support captured `TextureInput::Backdrop` without application CPU readback, but it reads a previously owned texture layer (`self.texture` / `top()`), not the root target at R96’s ordinary call site. Reusing it would require wrapping scene composition and doing extra bounded captures. A runtime blender instead receives the active destination. Skia may still fetch or copy destination data on-device, so measure panning cost rather than assuming this is free.

Add one default-false `Painter::try_fill_adaptive_contrast_mask(rect, mask_sksl, uniforms, opacity) -> bool` operation in Jian. `false` must leave the target untouched so the existing Difference path can run once. Accept only a trusted internal procedural source mask at this call site and keep the binder-owned blender fixed. Use source alpha as coverage, classify `toLinearSrgb(unpremultiply(dst))` at `0.179129`, mix by `coverage × opacity` in encoded sRGB, and re-premultiply without changing destination alpha. Cache the compiled effects in the native and Web adapters and forward through any painter wrapper on that path. Do not add a document blend mode or change R96’s settings, zoom, phase, rendering order, or non-editor gates. Preserving alpha or no-op on a zero-alpha destination is a proposed contract, not an observed Pen transparency rule.

The proof covers opaque sRGB solids and bare canvas on one browser/platform. It does not establish behavior for transparent or wide-gamut/HDR destinations, nor native GPU read/draw costs or integrated editor behavior. Start with known sRGB targets. After R96 integration is validated, rerun the OFF/ON table and fractional/Space-drag checks on the real Web and Native editors, allow a one-code RGB tolerance away from the tint boundary, and verify that disabled, low zoom, Play and export remain unchanged.

## Replay

The [replay bundle](r98-replay.zip) contains the handwritten probes, anonymous editor screenshot receipts and generated measurements. There are no Chrome profiles or Pen source assets in the bundle. With Node 22+ and Python with Pillow 12+, point `R98_CANVASKIT_DIR` at the read-only parent assets. To analyze the included receipts without going online, run `python3 analyze.py . > metrics.replayed.json` in the extracted folder. To collect fresh receipts into a disposable folder, run from the extracted folder:

```sh
export R98_EVIDENCE_DIR="$(mktemp -d /tmp/openpencil-r98-replay.XXXXXX)"
export R98_CANVASKIT_DIR='/Users/will/orca/workspaces/openpencil/feat-对齐pen.dev/crates/op-host-web/assets/canvaskit'
node capture.mjs 1
node capture.mjs 2
node capture.mjs 1 boundary
node capture.mjs 1 geometry
node capture.mjs 2 geometry
node ck-probe.mjs
node ck-probe.mjs paint-alpha
python3 analyze.py "$R98_EVIDENCE_DIR" > "$R98_EVIDENCE_DIR/metrics.json"
```

Set `CHROME_BIN` if Chrome is not installed at the default macOS app path. Live replay depends on the current public Pen UI. The CanvasKit proof uses an ephemeral loopback port, not 4310 or an OpenPencil build. No Cargo/Skia/Wasm build was run.
