# R131 · Gradient opacity, nested picker and independent stop history

Fresh guest Pen profiles at 1100 × 760 and 760 × 760, DPR 2, imported the
same [authored R122 SVG](../r122-svg-import-reference/r122-editable-import.svg).
The comparator used the R127 integration diagnostic wasm
[identified in the receipt](../r126-r127-integration/receipts.json).

| Interaction | Direct Pen result | OpenPencil |
| --- | --- | --- |
| Type 50 into the first stop's opacity and press Enter | Draft leaves paint unchanged, commit changes the Path, RGB label is still `08BB68`. Trusted Copy into the disposable page reports `#08bb6880` on the first stop and `#d92bfc` on the second. One Undo restores the original. | The shared Rust test asserts the same serialized first stop. At both widths 50 changes the actual Path and Undo restores its sampled pixels. |
| Independently drag the existing end stop to 72% and press Cmd+Z | The rail showed the second stop at 72%, and the artwork changed after release. In the measured sequence at both widths, the next Undo removed the imported art from the view instead of restoring just the moved stop. All three Path probes became background `[24,24,27]` and the Inspector and gradient editor closed. The captured Cmd+Shift+Z did not change those probes. | A real drag and Undo on both widths restore only the original stop and actual Path pixels, keeping the Path selected and the gradient editor open. This stays a scoped undo. |
| Click the first stop's swatch | The nested editor initially shows an RGBA format control. Nested Escape keeps the main gradient editor. | Nested editing and Escape work. The complete format selector and eyedropper are not yet matched. |

The independent drag receipt is limited to this import → opacity edit →
opacity Undo → handle drag sequence. It does not identify Pen's internal
undo mechanism or claim every document has the same result. The measured
opacity parity covers this value, not full numeric input and normalization.

[Pen, after isolated Undo](pen-after-undo.png) ·
[OpenPencil, after isolated Undo](openpencil-after-undo.png) ·
[Machine comparison](evidence.json)

```sh
node docs/testing/r131-gradient-precision/probe.mjs target/pen-alignment-r131/pen
OPENPENCIL_R131_ISOLATED=1 node docs/testing/r127-primary-gradient-inspector/replay.mjs \
  target/pen-alignment-r131/local target/web-package-build target/release/op-host-web-server
```
