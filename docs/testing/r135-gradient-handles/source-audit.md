# R135 · Data and paint implications

Source-only cross-check against OpenPencil `3cac89bdb`, pinned jian
`f0c3389d6317`, and the coordinator’s integrated gradient session at
`9032624e4478`. The product code and Wasm were not built or changed.

## What the wire and pixels establish

For this Linear Path the public .pen contract and live clipboard values
agree on a box-normalized center and length. For rotation `φ` in
radians, the observed geometry fits a unit direction
`d = (-sin φ, -cos φ)`. With center `c` and `L = size.height`,
the box-space endpoints are `a = c - L*d/2` and `b = c + L*d/2`.
A default component of center is 0.5. For the 68 × 22 Path, multiplying by
that box recovers both on-canvas endpoint poses without moving the node.
The negative emitted center Y and lengths greater than 1 are valid data
on the observed box, not values to clamp.
[Public .pen gradient fields](https://docs.pen.dev/for-developers/the-pen-format)

An independent pixel check fits the clamped linear parameter
`t = dot(p - a, b - a) / dot(b - a, b - a)` with **p in box space**.
Passing the two screen or document grip positions to a Euclidean
two-point shader is a different fit on a non-square box. Both
alternatives and the observed per-channel samples are in the receipt.
This is an inference from wire values and visible output, not a claim
about Pen’s private code. [Measured samples](evidence.json)

## Where OpenPencil puts these responsibilities today

| Stage | Current owner and consequence |
| --- | --- |
| Canonical shape and editing | The pinned jian `LinearGradientBody` has optional `angle`, `stops` (float offsets and color strings), opacity, blend mode and explain. There is **no** authored Linear center, span or endpoint pair. The old angle setter changes one field, not the gradient origin. Radial’s separate `cx/cy/radius` model is not a substitute for Linear geometry. [Pinned schema](../../../vendor/jian/crates/jian-ops-schema/src/style.rs) · [Core fill setters](../../../crates/op-editor-core/src/fills/primary.rs) |
| .pen compatibility | In the recognized pen.dev path, `convert_paint` negates rotation modulo 360 before the generic gradient normalization. The latter moves rotation to `angle`, maps `colors.position` to stop offsets, and discards `size`. It does not convert `center` into any Linear field. The typed body does not round-trip that center. The baseline therefore keeps angle 90 and colors, but loses `center.y=0` even though a horizontal ramp can still look right. [Pen compatibility](../../../crates/op-pen-loader/src/payload/pen_dev_compat.rs) · [Gradient normalization](../../../crates/op-pen-loader/src/payload/legacy_normalize.rs) |
| SVG import | R122 maps the SVG scalar field via the affine inverse transpose, then fits angle and stop colors/offsets to the **existing** centered ellipse. It preserves supported appearance, not arbitrary authored SVG grip geometry. The original horizontal SVG needs no stop remap, which masks the pose difference. [SVG gradient loader](../../../crates/op-editor-core/src/svg_import/gradients.rs) |
| Scene and rendering | The loader moves angle, opacity and stops through `GradientPayload::Linear` and `SceneGradient::Linear`. Web CanvasKit and native Skia each place the existing endpoints around the bounds midpoint using half-width and half-height with the angle shifted by 90°. Thus the extent is fixed by the box and angle, with no independent span. The backends create a shader from those document-pixel positions. SVG export computes the same centered ellipse endpoints. [Loader bridge](../../../crates/op-pen-loader/src/layout_scene.rs) · [Scene type](../../../vendor/jian/crates/jian-scene/src/layout_scene.rs) · [CanvasKit](../../../crates/op-host-web/src/op_ck_bridge_geometry.js) · [Skia](../../../crates/op-host-native/src/backend/skia/gradient.rs) · [SVG export](../../../crates/op-editor-ui/src/svg_export.rs) |
| Persistence | Web file download and the save request serialize the typed `state.doc`; editor metadata is a separate extension for editor state. Pen gradient geometry cannot live in a popup draft, metadata, an untyped clipboard blob or a backend cache and still round-trip. Copy and save/reopen need the actual fill fields. [Web save payload](../../../crates/op-host-web/src/file_actions/save_payload.rs) · [Layer JSON output](../../../crates/op-editor-core/src/clipboard_layer_json.rs) |

## First useful slice without a vendor change

Put **color-stop** affordances on the currently rendered, supported
Linear ramp while the existing primary-gradient session owns it. Start
with a single editable first-fill Path, an Inspector that is actually
visible, and existing collaboration/draft gates. Choose a stop, drag its
offset, and insert an interpolated stop at the press point. Reuse the
current target and scene ownership, draw and hit-test from the same
projection, give the popup and higher scopes priority, and make
insert-and-drag one undoable edit. Keep the remaining selected-node
fields and gradient geometry unchanged. The guide marks the **local
renderer’s** ramp, not a hard-coded top-edge pose from the Pen capture.

Current integrated R127/R133 code already has a selected-node session,
stop interpolation, preview and a merged insert/drag transaction. Its
Inspector position-drag deliberately rounds to 1% increments. Canvas
position needs its own unquantized fraction path within the existing
`f32` stop field (47/68 is not 69/100), with percentages rounded only
for display. Do not apply this change to the Inspector rail, add a
draggable geometry midpoint, or advertise angle-only handles as
independent white endpoints. [Integrated gradient session](../../../crates/op-editor-core/src/primary_gradient.rs)

## Full endpoint parity is a cross-layer change

1. Choose a backward-compatible **explicit normalized Linear geometry**
   variant or optional normalized segment, with one source of truth for
   center/length/angle. Keep the current angle-only records on their
   existing legacy projection. A drag moves one endpoint and leaves the
   other endpoint, the stops, and the node transform alone. Allow finite
   outside-box values. Do not silently clamp this witness.
2. Normalize recognized pen.dev rotation and option defaults into that
   new form and preserve it in canonical file load and save, clipboard,
   and relevant SDK payloads. Keep known SVG import behavior until a
   new supported import projection has viewBox, affine and pixel-oracle
   coverage. Do not reconstruct a pose by stretching or re-sampling
   stops.
3. Carry the tagged geometry through loader payload and **Scene**. Use
   one resolve path for the overlay, pointer inverse and both paint
   backends. The guide endpoints in document space are not necessarily
   the document-space shader’s endpoints. One valid paint route is a box
   matrix with a normalized shader. Another is a document-space
   projection covector with the same scalar field, also usable for SVG
   export. Retain current output for untouched legacy records.
4. Test an off-axis non-square witness against interior pixels on both
   sides of the ramp, CPU/Skia and CanvasKit, not just the two circles.
   Pin both viewport routes, history and Esc behavior. Save, reload and
   repeat the geometry and color checks, including the original
   baseline’s omitted center component and the measured negative Y.

This audit does not establish local behavior using a built candidate
or claim transformed, radial, multiple-fill or keyboard interaction
parity. The measured paint difference is why changing only the
renderer or only the visible grips cannot finish this contract.
