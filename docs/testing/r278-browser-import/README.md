# R278 · Editable Browser import

The desktop **Import** action now reports the live DOM capture and editable-layer conversion separately, with an indeterminate activity indicator and capture buttons disabled while the job is pending. Camera remains a separate bitmap action. Conversion uses the currently loaded page or selected subtree. The inspector is hidden for both selected snapshot and selected image capture and restored only when the capture lease ends.

On completion the editor places the imported frame near the active artwork without colliding with existing top-level painted bounds, selects it, expands its Layers, and frames the visible top of the artboard. If Browser was expanded, it returns to the right split without replacing the live page. The import is one edit in document history. The AppKit focus is returned to the design so the native address field cannot intercept Undo.

## Production macOS editor evidence

The same synthetic site was imported from the expanded and split Browser, using its actual toolbar. The two new artboards and original rectangle were saved in one scratch document. Coordinates below are document pixels.

| Object | Bounds `(left, top, right, bottom)` | Horizontal gap from preceding object |
| --- | --- | --- |
| Original fixture | `(80, 120, 620, 570)` | — |
| Expanded-width import | `(716, 120, 2220, 720)` | 96 |
| Split-width import | `(2316, 120, 2796, 768)` | 96 |

The second artboard was selected in the actual GUI with `main`, `article`, nested Text, a vector and the image visible in Layers. The independently captured WebKit-to-Skia comparison found that a CSS opacity of 0.64 on the image had been lost. After keeping it on the image node, the tested sample matched WebKit `[125, 177, 190]` instead of `[24, 129, 150]`. Resampling still differs. This test establishes editable layering and the examined style, not exact reproduction of arbitrary CSS.

- [Native editor with the editable artboard and live page](desktop-editable-layers.png)
- [Saved editable designs from both actual imports](repeated-editable-import.op)
- [Independent 480-point WebKit picker with box-model feedback](selected-element-480.png)

The adapter passed 33 targeted desktop tests and 43 HTML snapshot tests in the fixed Cargo target. Those cover the single Undo, selection and Layers reveal, overlapping painted bounds, duplicate capture suppression, editable subtrees and image-vs-frame output. The independent WebKit/Skia replay modified a nested text and saved/reopened it. A production GUI run confirmed loading of a relative local HTML file plus its sibling stylesheet. The direct foreground verification of the final Undo focus and local link/script path was interrupted by the test window losing focus. The fast import fixture had finished before its first post-click screenshot, so it does not measure the intermediate spinner duration.

## Replay

Use a disposable saved document with an existing frame and [the local sample page](../../../crates/op-host-desktop/tests/fixtures/browser_editable_capture.html). Open it with a relative path or a loopback HTTP server. Import once from expanded Browser, once after returning to the split, and verify both frames have a visible gap. Check that the Layers tree exposes text and vector children, edit **Harbor trail**, then Save and reopen. On a fresh import, Undo once and check that only the new board disappears. On the same side, **Screenshot** should place an Image instead of an editable frame.

Use [the picker fixture and WebKit replay](../r278-browser-picker/README.md) for spacing and selected-subtree capture. Web fonts, more complex CSS cases and cross-host resource equivalence remain separate Browser acceptance items.
