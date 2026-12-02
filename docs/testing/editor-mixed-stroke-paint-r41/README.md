# R41 · Mixed stroke color and opacity

This is directly based on `ac0245469`. The R38 mixed Inspector now exposes two real paint inputs when the selected rectangles share a supported stroke paint. Hex writes only the stroke’s color, and percent writes only the stroke paint’s opacity. Each committed field creates one Undo step. Text, the selection, layer opacity, fills, widths, and unselected siblings are preserved.

## Pen receipts

Each viewport used a separate anonymous blank, checked for an empty Layers tree and taken offline before authoring the R38 synthetic shapes. Only visible user controls were used. Input was delivered through the disposable browser, without the OS clipboard or account.

| Case | What changed in Pen in both viewports |
| --- | --- |
| One existing stroke plus Text | Hex `000000 → B53B6A` affects only Outline A. In a separate edit A’s stroke opacity goes `100 → 40` while A’s layer opacity stays 65. |
| Two existing strokes plus Text | Matching paints accept hex `3466D4` or opacity 65 on both A and B. Widths stay 1 and 3. Plain stays unstyled. Unselected Untouched keeps width 4, hex `285641`, and stroke opacity 55. |
| Partial strokes or differing paints | Both paint inputs are hidden when Plain is also selected, when the two colors differ, or when the two stroke opacities differ. Weight remains editable and its row starts 8 CSS px higher. |
| Zero width | A’s stroke still has paint at width 0. Hex `CD4423` is accepted without changing the width. Undo restores only the color, preserving the 0. |

Each edit was checked by separately reselecting the individual layers, then using Undo. Escape rejects a pending hex edit. Hex → Tab commits and goes to stroke opacity. Stroke opacity → Tab commits and goes to the trailing button at the leftmost 24 px action slot after the percent cell. OpenPencil instead goes to Weight because it does not implement a stroke visibility action in this mixed section. The Pen capture selects the percent input value on Tab. The product retains the caret in the draft and supports Select All. Pen’s lock behavior was not reached in this task and was not inferred from the product guard. [Wide reference events](pen/1298-pen.ndjson) · [Narrow reference events](pen/820-pen.ndjson)

## Paired captures

Both are dark at DPR 2. The compared product document is a disposable local copy of the exact R38 fixture. The shape arrangement is comparable, but its Untouched stroke uses the R38 black swatch.

| State | 1298 × 1029 CSS px | 820 × 700 CSS px |
| --- | --- | --- |
| One matching stroke | [R38](before/canvas/1298-one-stroked-top.png) · [Pen](pen/1298-one-stroke.png) · [R41](after/canvas/1298-one-stroked-top.png) | [R38](before/canvas/820-one-stroked-top.png) · [Pen](pen/820-one-stroke.png) · [R41](after/canvas/820-one-stroked-top.png) |
| Hex committed by Tab | [Pen](pen/1298-one-hex-tab.png) · [R41](after/canvas/1298-one-hex-tab.png) | [Pen](pen/820-one-hex-tab.png) · [R41](after/canvas/820-one-hex-tab.png) |
| Batch opacity committed | [Pen](pen/1298-two-opacity-enter.png) · [R41](after/canvas/1298-two-opacity-enter.png) | [Pen](pen/820-two-opacity-enter.png) · [R41](after/canvas/820-two-opacity-enter.png) |
| Differing color, no paint inputs | [Pen](pen/1298-different-colors.png) · [R41](after/canvas/1298-different-colors.png) | [Pen](pen/820-different-colors.png) · [R41](after/canvas/820-different-colors.png) |
| Differing opacity, no paint inputs | [Pen](pen/1298-different-opacities.png) · [R41](after/canvas/1298-different-opacities.png) | [Pen](pen/820-different-opacities.png) · [R41](after/canvas/820-different-opacities.png) |
| Partial style, no paint inputs | [Pen](pen/1298-partial-strokes.png) · [R41](after/canvas/1298-partial-strokes.png) | [Pen](pen/820-partial-strokes.png) · [R41](after/canvas/820-partial-strokes.png) |

The unscrolled Pen color and opacity hit rectangles are `(1085,615,90,24)` and `(1176,615,48,24)` at 1298 and `(607,615,90,24)` and `(698,615,48,24)` at 820. The shared product hit/paint layout uses those same rectangles. The full mixed Stroke section keeps the R38 214 px allocation. The partial or differing-paint case uses 206 px as observed. Full reference Inspector scroll content is 1219 px and the product stays 990 px. The product’s actual bottom scroll offsets for the full case are 21 px wide and 350 px narrow. There is no claim of whole-panel visual or scroll parity.

## Product checks and limits

- CanvasKit used real pointer hits, trusted typing and keys, a per-edit Undo lookup, and a real file picker. After a Save response of 200, reopening and downloading again retained A/B `#3466D4` at 65%, the authored widths 1 and 3, and the text’s edited 24 px and 150% line height. Selection and Undo reopen cleanly. The same replay verifies zero-width color before Undo and preserves the entire non-target document, including the second page. [CanvasKit receipts](after/canvas/receipts.ndjson) · [Wide editable readback](after/canvas/1298-reopened.op) · [Narrow editable readback](after/canvas/820-reopened.op)
- Native used the real shared host, its Skia raster paint, actual hit regions and keyboard state. Both widths proved 40.5% decimal input stays separate from the layer’s 65%, Undo depth `[0,1,2,1,0]`, and save/reopen of the two matching paints. Different paint values, a partly unstyled range and a locked stroked rectangle had no paint hit. Staged files are test-owned local inputs with a real host menu and shared document writer, not an OS picker. [Skia receipts](after/skia/receipts.ndjson) · [Wide locked target](after/skia/1298-locked-target.png) · [Narrow locked target](after/skia/820-locked-target.png)
- Scope is the existing Text + Rectangle Inspector profile, matching single unbound six-digit solid paints with scalar widths and numeric stroke opacity. Other stroke styles, variable references, embedded alpha and per-side thickness remain summaries. Position, Join, Cap and Style remain read-only. No Add/Remove, color picker, visibility switch, or replacement Tab stops were added. Pen has an Effects section in this selection and the product still does not expose it here. The renderer and R29 text metrics were not changed. System windows, physical IME and screen readers were not verified.

## Reproduce

Use Node 22+, a disposable Chrome, the wasm32 Rust target, and the matching wasm-bindgen. Build the baseline separately at `ac0245469` for `BASE_PKG`. All product documents are synthetic local copies.

```sh
out="$PWD/target/r41-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-mixed-stroke-pen.mjs "$out/pen" paint
node tools/replay-mixed-stroke.mjs "$out/before" "$BASE_PKG" paint-observe
node tools/replay-mixed-stroke.mjs "$out/canvas" "$out/pkg" paint
OPENPENCIL_R41_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host,bundled-design-fonts --test mixed_typography_workspace -- --nocapture
node tools/replay-mixed-stroke.mjs "$out/r38" "$out/pkg" verify
node tools/replay-mixed-inspector.mjs "$out/r34" "$out/pkg" verify
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg" verify
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/r29" "$out/pkg"
```

[Build and test results](test-results.txt)
