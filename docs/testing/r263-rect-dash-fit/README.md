# R263 · Rectangle side-fitted dash geometry

The native Pen file loader now carries side-fit provenance through the shared native/CanvasKit painter and SVG writer. Standard SVG Appearance import, authored phase, and editable box dimensions and radius are unchanged.

## R262 evidence and implemented model

R262 measured a native Pen Rectangle at 100% and 2× DPR, with Center, Weight 6, Miter, Cap None, Dashed 17 / 10. The probe and captures are in the integration worktree's `target/pen-alignment-workspace/r262-pen-closed-strokes/`, specifically `README.md`, `receipt.json`, `rect/receipt.json`, and `rect/canvas-*.png`.

| Pose | Horizontal / vertical periods | Observed straight pitch, px | Model pitch, px | Straight samples differing from raw mask |
| --- | ---: | ---: | ---: | ---: |
| 137 × 91 | 5 / 3 | 27.33 / 30.50 | 27.400 / 30.333 | 12 / 800 |
| 154 × 103 | 6 / 4 | 25.63 / 25.75 | 25.667 / 25.750 | 16 / 916 |
| 154 × 103, radius 13 | 5 / 4 | 29.67 / 24.50 | 29.684 / 24.355 | 12 / 788 |

For a uniform radius `r`, the distance from the midpoint of one corner to the midpoint of the next is `side − 2r + πr/2`. The fitter rounds that length divided by the authored cycle to the nearest positive period count and scales both the on and off intervals by the same factor. Each corner dash runs from half of the incoming side's ink through the corner to half of the outgoing side's ink. The sharp contour is an actual joined turn, including across the top-left wrap. The rounded contour uses SVG arc verbs trimmed on the arc, with tangent straight legs where they are reached. Each dash is a subpath of one stroke, so the corner is never two butt-ended bars. The nominal continuous 17 / 10 cycle disagreed with 341 / 800 and 430 / 916 straight pixels even with a free phase and direction on the two sharp rectangles.

This is a model supported by the measured poses and the centerline runs, not a pixel-exact reproduction of Pen's antialiasing or evidence about all sizes. The measured slice is one positive Dash/Gap pair, a uniform weight and radius, and Center / None / Miter. The reusable adapter accepts a resolved Rectangle or Frame box, but there is no Frame authoring or paint parity claim. Custom arrays, unequal radii, asymmetric weights, other caps/joins and positions are not enabled here.

## File and render routing

The Pen schema specifies side fitting for flat `strokeDash` on Rectangles and Frames. The compatibility loader records `stroke.dashPlacement: "boxSideFit"` only when it normalizes a valid flat array on one of those original native types. Qualified linked overrides use the same normalization after resolving the concrete layer. Synthetic frames made from unsupported source types, unresolved or type-less overrides, and canonical `dashPattern` alone do not acquire the marker. Already explicit canonical placements survive the typed save and migration paths. [The Pen format](https://docs.pen.dev/for-developers/the-pen-format#typescript-schema)

The layout payload retains the optional authored offset, not just the normalized phase. An explicit offset, including zero or a full period, keeps the nominal continuous stroke without removing the authored canonical value. SVG output still omits a redundant zero offset. Only an original positive two-element array with no authored offset can reach the first fitted adapter. Native-box defaults are Butt/Miter when omitted. Unmarked `.op` strokes and ordinary SVG keep their existing defaults and continuous geometry.

The shared canvas rectangle/frame painter and the vector SVG leaf and deferred overlay branches consume the same `FittedRectStroke`. They retain fill and child clip order. A fitted SVG stroke is one vector `<path>` containing joined dash subpaths, with neither a dash effect nor a raster patch. Ineligible styles and geometry use the existing path. The two Jian placement types are supplied by the coordinated vendor revision.

## Verification

Source-only evidence replay (read only, no browser, Cargo or Wasm build):

```sh
node docs/testing/r263-rect-dash-fit/verify-r262.mjs <integration-r262-evidence-directory>
```

Formatting and whitespace passed with `rustfmt --check --edition 2021 --config skip_children=true` on the touched Rust files and `git diff --cached --check` on the full patch.

The script checks PNG mask digests and compares all four raw straight-edge scans with the supported model. Rust tests load the schema-shaped fixture `crates/op-pen-loader/fixtures/pen-dev-2.26-side-fit.pen`, with the three measured rectangle poses and a synthetic Frame clipping case. They cover normalized and typed save/reopen, qualified linked overrides, painter requests and matching SVG vectors, preserved child clipping, and nominal fallbacks for offsets, unsupported caps and unequal radii. Run them with the coordinated Jian revision in the integration worktree:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --test pen_box_dash
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --test linked_pen box_dash::
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui rect_dash_fit::
```

The integrated loader, linked override and editor fitter checks passed 3, 1
and 8 tests. The production Native Skia painter, the staged live CanvasKit
editor and Chromium loading the actual vector export each matched all
800, 916 and 820 sampled straight-edge device pixels across the three
poses at 2×. The live browser also dragged the 137 × 91 rectangle to
154 × 103, verified the newly fitted paint and saved the file. A new
editor process reopened the saved file with all 916 shape samples
matching again. The Frame is a synthetic child-clipping test and does
not establish Pen's Frame authoring parity. [Product replay](../r262-closed-strokes/README.md#product-implementation-and-native-verification)
