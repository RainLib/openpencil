# R44 · Mixed Stroke Join and Cap

I01 / ED-01, based on integrated `32c6ee749`. This closes the mixed Text + Rectangle Inspector's **authored** Join and Cap edits and the Weight-to-Join keyboard gap. In the exact base bundle, Join and Cap were text summaries and Weight sent Tab straight to Font size.

## What the anonymous Pen draft did

The reference replay created a Frame, four Rectangles and “Studio notes” through ordinary UI in a fresh anonymous browser profile. It disconnected before creating the draft contents. It selected through Layers, used Pen's own controls, reread Join/Cap/Weight on each individual layer and used one Undo for each tested edit. No existing document or account was opened.

| Selection | Actual edit | Readback and one Undo |
| --- | --- | --- |
| Text + unstyled A | Neither selector is present | No non-existent edit was attempted |
| Text + styled A | Join → Round by keyboard | Only A changes from Miter. Text, B, Plain and Untouched remain unchanged. Undo restores Miter. |
| Text + styled A and B with matching Caps | Cap → Square by pointer | Both A and B change from None. Their distinct weights (1 and 3) and other layers remain unchanged. Undo restores both. |
| Text + A/B with differing Caps | Cap shows Mixed. Cap → Square by pointer | A and B both change. Undo restores None / Round individually. |
| Text + A/B + unstyled Plain | Both selectors show Mixed. Join → Bevel and Cap → Square, each in a separate transaction | Both existing strokes change. Plain and Text gain no stroke, and Untouched stays unchanged. Undo restores each tested channel separately. |

Join offered Miter, Round, Bevel. Cap offered None, Round, Square. In the tested Pen environment, Weight → Tab focused the real Join combobox and Space opened it. Arrow keys navigated and Enter selected. Escape inside the list closed only the list and restored Join; Tab while the list was open closed it and landed on Cap. Escape with the selector already closed left the Inspector and cleared the selection. This did not require a fake text field. Pen's right rail scrolls to bring the controls into the 820 × 700 view.

- [1298 × 1029 raw Pen replay](pen/1298-pen.ndjson) · [820 × 700 raw Pen replay](pen/820-pen.ndjson)
- [Pen wide Join](pen/1298-join-cancel-open.png) · [Pen narrow Join](pen/820-join-cancel-open.png) · [Pen Cap](pen/1298-matching-cap-open.png) · [Pen partial](pen/820-partial-strokes.png)

## Shared product and verification

The Inspector now uses shared paint, hit targets, keyboard order and AccessKit bounds for these values. The chosen property is staged on the already-stroked editable Rectangle subset, then written as one history entry. Selecting an already authored value does not create a second history entry. Zero width remains an existing stroke; Join and Cap do not toggle visibility, add a stroke, alter paint channels, change layer opacity, or write to Text or other layers. An unspecified imported field retains its Default summary until explicitly authored. Locked and per-side stroke batches are conservatively unavailable in the product, not claimed as Pen behavior.

The 1298 × 1029, DPR 2 dark Join and Cap triggers have the same measured rectangles in the styled case, `(1085, 707, 78.5, 24)` and `(1169.5, 707, 78.5, 24)` in CSS pixels. The wide Pen Join list is `(1081, 700, 126, 92)` at rest, versus `(1081, 701, 126, 92)` in the product. On 820 × 700, the product scrolls only enough to reveal the controls and clamps the list inside the pane. Pen used a different scroll offset (first Join focus y=360 versus product y=664). Pen's partially styled trigger showed the chosen icon immediately after an edit; the product continues to display Mixed while an unstyled member remains selected. This is reachability and focus parity for the measured stops, not a claim of identical scroll or popup pixels.

- [Exact base wide](baseline/1298-summaries.png) · [Exact base narrow](baseline/820-summaries.png) · [Base input receipt](baseline/receipts.ndjson)
- [CanvasKit wide Join](canvas/1298-join-open.png) · [CanvasKit narrow Join](canvas/820-join-open.png) · [CanvasKit wide Cap](canvas/1298-cap-open.png) · [CanvasKit narrow reopened](canvas/820-reopened.png) · [Browser input, DOM focus and file receipts](canvas/receipts.ndjson)
- [Wide Save](canvas/1298-saved.op) · [Wide reopen and detached Save](canvas/1298-reopened.op) · [Narrow Save](canvas/820-saved.op) · [Narrow reopen and detached Save](canvas/820-reopened.op). The replay checks complete pages and uses the real HTTP Save, browser file chooser and local download. It checks Escape, Tab in both directions, repeated choice, one Undo per edit, retained Typography and a clean history after reopen.
- [Native Skia wide](skia/1298-join-open.png) · [Native Skia narrow](skia/820-join-open.png) · [Native wide receipt](skia/1298-receipt.json) · [Native narrow receipt](skia/820-receipt.json) · [Native editable saved fixture](skia/1298-edges-saved.op). This runs the same host's real press, Tab and key routing against offscreen raster Skia at DPR 2, then the real File menu intent, writer and host document install. It is not an OS window or a screen-reader test.
- [Build and regression results](test-results.txt)

**Remaining scope.** The current design-canvas scene stroke does not project Join, Cap or dash pattern to the rasterizers. These are persisted Inspector edits, not demonstrated changes to the on-canvas corner or dash geometry. This slice does not change Jian, the renderer, preview or export. Position/Style, Add/Remove, per-side, paint visibility, Effects, the full control tab order, exact popup styling/transitions, narrow scroll landing and other Inspector types are not parity claims. Pen lock, dashed-path rendering, OS pointer and physical IME and screen readers were not verified.

## Reproduce

Use Chrome, Node 22+, a Rust wasm32 target and matching wasm-bindgen. Run from the repo root. Build a separate bundle from `32c6ee749` for `BASE_PKG` if you want the baseline comparison.

```sh
out="$PWD/target/r44-evidence"
mkdir -p "$out/pkg"
cargo build --locked -p op-host-web-server
cargo build --locked -p op-host-web --target wasm32-unknown-unknown \
  --release --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$out/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$out/pkg/assets"

node tools/replay-mixed-stroke-pen.mjs "$out/pen" edges
node tools/replay-mixed-stroke.mjs "$out/baseline" "$BASE_PKG" edges-observe
node tools/replay-mixed-stroke.mjs "$out/canvas" "$out/pkg" edges
OPENPENCIL_R44_SKIA_DIR="$out/skia" cargo test --locked -p op-host-native \
  --features gl-host,bundled-design-fonts --test mixed_typography_workspace -- --nocapture

node tools/replay-mixed-stroke.mjs "$out/r41" "$out/pkg" paint
node tools/replay-mixed-stroke.mjs "$out/r38" "$out/pkg" verify
node tools/replay-mixed-inspector.mjs "$out/r34" "$out/pkg" verify
node tools/replay-text-inspector.mjs "$out/r17" "$out/pkg" verify
OPENPENCIL_R29_NAMED_INTER=1 OPENPENCIL_R29_NARROW=1 OPENPENCIL_R29_BATCH=r25-boundary \
  OPENPENCIL_R29_VERIFY=1 node tools/replay-auto-leading-product.mjs "$out/r29" "$out/pkg"

cargo test --locked -p op-editor-ui --lib
cargo test --locked -p op-host-web --features canvaskit --lib
```

The [R29 receipt](../editor-auto-leading-r29/README.md#复跑) has the optional public font bytes and Native Skia metrics replay.
