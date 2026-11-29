# R263 · Rectangle side-fitted dash geometry

This change supplies the vector geometry, a shared native/CanvasKit painter adapter, and an SVG stroke writer. None is selected implicitly by the editor. Standard SVG Appearance import, authored phase, and the editable rectangle dimensions and radius are unchanged.

## R262 evidence and implemented model

R262 measured a native Pen Rectangle at 100% and 2× DPR, with Center, Weight 6, Miter, Cap None, Dashed 17 / 10. The probe and captures are in the integration worktree's `target/pen-alignment-workspace/r262-pen-closed-strokes/`, specifically `README.md`, `receipt.json`, `rect/receipt.json`, and `rect/canvas-*.png`.

| Pose | Horizontal / vertical periods | Observed straight pitch, px | Model pitch, px | Straight samples differing from raw mask |
| --- | ---: | ---: | ---: | ---: |
| 137 × 91 | 5 / 3 | 27.33 / 30.50 | 27.400 / 30.333 | 12 / 800 |
| 154 × 103 | 6 / 4 | 25.63 / 25.75 | 25.667 / 25.750 | 16 / 916 |
| 154 × 103, radius 13 | 5 / 4 | 29.67 / 24.50 | 29.684 / 24.355 | 12 / 788 |

For a uniform radius `r`, the distance from the midpoint of one corner to the midpoint of the next is `side − 2r + πr/2`. The fitter rounds that length divided by the authored cycle to the nearest positive period count and scales both the on and off intervals by the same factor. Each corner dash runs from half of the incoming side's ink through the corner to half of the outgoing side's ink. The sharp contour is an actual joined turn, including across the top-left wrap. The rounded contour uses SVG arc verbs trimmed on the arc, with tangent straight legs where they are reached. Each dash is a subpath of one stroke, so the corner is never two butt-ended bars. The nominal continuous 17 / 10 cycle disagreed with 341 / 800 and 430 / 916 straight pixels even with a free phase and direction on the two sharp rectangles.

This is a model supported by the measured poses and the centerline runs, not a pixel-exact reproduction of Pen's antialiasing or evidence about all sizes. The measured slice is one positive Dash/Gap pair, a uniform weight and radius, and Center / None / Miter. The reusable adapter accepts a resolved Rectangle or Frame box, but there is no Frame authoring or paint parity claim. Custom arrays, unequal radii, asymmetric weights, other caps/joins and positions are not enabled here.

## Canonical activation route

1. Coordinate a `vendor/jian` revision. `jian-ops-schema/src/style.rs::PenStroke` has only `dash_pattern` and `dash_offset` for placement. An omitted phase means legacy or ordinary SVG phase zero as well as a possible native stroke. Neither the number of intervals, explicit Center alignment, document extension, nor editor-only metadata is a durable per-stroke discriminator. Add an optional typed `dashPlacement` enum to `PenStroke` with stroke-continuous behavior for absence and an explicit box-side-fit variant. Update schema bindings and direct stroke constructors. Test save/reopen, edits, copy/undo and ref projection with the field, while retaining dimension/radius authoring and no-field serialization for existing documents.
2. Stamp the variant only with reliable provenance. The native source hook is `crates/op-pen-loader/src/payload/pen_dev_compat.rs::convert_stroke`, reached after `is_pen_dev_document`. That converter currently maps `strokeDash` to `dashPattern`. The official format defines the explicitly authored flat `strokeDash` on a native rectangle or frame as fitted to each side, so that source field and known node kind can opt in without guessing from a plain canonical pair. `crates/op-editor-core/src/svg_import/stroke.rs::SvgStroke::resolve` must continue writing the default policy with the existing SVG Appearance offset semantics. At projection, require the original positive two-element array and no authored phase for the first opt-in slice, before pattern normalization. [Pen format](https://docs.pen.dev/for-developers/the-pen-format)
3. Carry the typed policy through `style_payload.rs::stroke_to_payload`, `payload.rs::StrokePatternPayload`, and `layout_scene/stroke.rs::scene_stroke_pattern`. An additive defaulted mode on Jian's `jian-widgets/src/stroke_pattern.rs::StrokePattern` carries it with the resolved `SceneNode::stroke_pattern` to both renderers and all SVG entry points, rather than requiring a node-ID sidecar that selected SVG output cannot see. Keep the nominal continuous pattern intact for fallback if a scene cannot fit.
4. In `crates/op-editor-ui/src/widgets/canvas_stroke_pattern.rs::paint_rect`, branch on the explicit mode before the existing continuous perimeter. Call `rect_dash_fit::FittedRectStroke::for_opted_in_box(node)` with current scene dimensions and use `paint` with the centerline box origin, zoom and resolved stroke color. The painted geometry is already segmented, so `PatternedPath` uses a solid Butt/Miter pattern and the actual tight bounds of the dash centerlines, not the full box. The native Skia and CanvasKit implementations can stay unchanged. Keep standard placement as the fallback and do not branch in Path or line painting.
5. In `crates/op-editor-ui/src/svg_export.rs::emit_node`, resolve the same explicit policy for rectangles and frames. For a leaf, emit `emit_rect_fill` followed by `FittedRectStroke::append_svg_stroke` instead of the regular `emit_rect` stroke. For a frame or rectangle with children, keep the existing fill → clipped children → stroke overlay order and replace only the deferred `emit_rect_stroke_overlay` for eligible geometry after the child clip has been closed. The fitted stroke is one vector `<path>` with `fill="none"`, no raster patch, and no dash effect. Continue emitting ordinary `<rect stroke-dasharray …>` and the author's dash offset for everything else.

## Verification

Source-only evidence replay (read only, no browser, Cargo or Wasm build):

```sh
node docs/testing/r263-rect-dash-fit/verify-r262.mjs <integration-r262-evidence-directory>
```

Formatting and whitespace passed with `rustfmt --check --edition 2021 --config skip_children=true` on the five touched Rust files and `git diff --cached --check` on the full patch.

The script checks the raw PNG mask digests, reads the scan lines at the recorded crop coordinates and compares the supported model with all four straight edges. Rust tests exercise the measured run endpoints, sharp joins, arc continuity, exact shared painter/SVG geometry and SVG Appearance import/export with and without an authored phase. They are for the designated integration build owner:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui rect_dash_fit::tests
```

After policy activation, verify the same three poses on native Skia, CanvasKit, and serialized SVG, and check legacy and SVG-imported rectangles with and without an offset after Save/reopen and resizing. Frame UI behavior needs a separate native Pen capture before claiming parity.

The integration branch passed all six fitter tests and the three raw
mask comparisons. The typed vendor policy is prepared separately from
the current schema pin so the existing workspace remains buildable.
The file-projection and runtime picker are still in progress.
