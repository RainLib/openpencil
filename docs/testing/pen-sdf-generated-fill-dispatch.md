# Shared dispatch for a generated Pen Fill

This slice follows R237 `0dc35a2dd`, the integrated R232 scene projection and
the R236 coordinate/capture helpers. The shared canvas stack now invokes the
real `FillSdfPlan` at its authored layer, but only against an explicitly
capable target. No renderer, schema, compiler, loader, or Gallery gate changed.

## Narrow host interface

Implement `op_editor_ui::pen_sdf_painter::GeneratedFillPainter::draw_generated_fill`.
The single synchronous operation receives the active `RenderBackend` and a
borrowed `GeneratedFill` with bounds, painter zoom, logical uniforms,
declaration-ordered children, field plan, fill opacity and fill blend.

The optional port is separate from the vendored `Painter` trait. Use
`with_generated_fill_painter(active, camera_dpr, Rc::new(port), |active| …)`
when painting each supported target. No scope means no generated draw. Native
and CanvasKit should each bind a host-owned port to their concrete current
target and capture state. The passed `Painter` is the same active destination
used for shared clipping, not something to downcast. The port keeps its own
typed target/renderer handles. The scope checks the Painter identity without
dereferencing raw pointers and restores the previous scope on exit.

The shared `with_layer` suspends the parent's capability. In each host's
`with_texture_layer`, install the port around the callback only after the
compatible child target is active, with the original camera DPR. If a child
target cannot support the port, run its ordinary paint with no port. This
also matters for CanvasKit, where the Rust Painter object may stay the same
while the underlying canvas changes. Never reuse a parent-bound capability
to draw into the child or mount it for unrelated export or mask targets.

The operation has three steps.

1. Take the valid analytic descriptor or create a **detached** transparent
   alpha-bearing target at `draw.plan.binding().tile().pixels()`. Apply
   `draw.plan.coverage_to_pixels()` as the exact per-axis map and call
   `draw.plan.paint_coverage(&mut detached_painter)`. The existing Skia and
   CanvasKit AA shape/glyph methods are needed. In Web, pass the map to the
   R236 `capturePenContent` helper. In Native, use the same compatible
   allocation pattern with this explicit map, not the pre-effect uniform
   scale constructor. The replay must not observe the active destination,
   its CTM or clip, earlier paint, or any paint/composition opacity.
2. Materialize one owned signed `RGBA_F16` field on the active context using
   R224. Reuse it for all `FillShaderInput::GeometrySdf` entries. Bind the
   raw field with `FieldBinding::image_to_fragment()` and clamp/linear/no mip
   or color transfer. Generated `textureSize` values are already in
   `draw.uniforms`. `FillShaderInput::Authored(TextureInput)` continues to
   resolve PreviousFill, Backdrop and bitmap independently using the current
   compatible color layer and ordinary extent handling. The port must bind
   the complete list in declared order and reject missing children.
3. Finish preparation and shader validation before touching the destination.
   Draw once under the shared output clip with the supplied per-fill opacity
   and blend. `false` means no change to destination pixels or painter state
   and no leaked transient resources. Native/Web may retain cached fields
   only in their owning renderer context. Do not persist a child identifier
   or retain this borrowed draw or replay callback.

## Shared paint behavior

- Generated-only and generated-plus-bitmap fills do not request an ordinary
  color capture just to get coverage. PreviousFill and Backdrop still get the
  existing fill-stack capture when independently requested. If that capture
  fails, the dependent generated stage is skipped and never samples the root.
- The generated stage clips to the **same** contour and fill rule that its
  detached recipe rasterizes. For a closed even-odd editable contour the
  local SVG fit is mapped into painter coordinates instead of inheriting a
  second, winding polygon clip. The ordinary layers still use their existing
  silhouette. Text retains its single output glyph mask and explicit-run ink.
- Missing capability, unsupported geometry, or a false draw skips the entire
  generated stage. Lower and upper paints keep their order and nothing is
  retried as raw SkSL. A text stack that did not draw takes its existing
  ordinary glyph fallback once. Effect SDF dispatch is out of scope.

## Verification scope

The fake Painter fixtures assert authored order and opacity, separate ordinary
capture, the exact 129×97 field for a 64.25×48.5 shape at camera DPR 2 and
viewport zoom 3, dual generated slots, identical even-odd output and coverage
contours, detached styled glyph replay, and transactional abort after a field
exists but an authored child is missing. They also cover capture allocation
failure and lost nested capability without sampling the root. The fake field
only represents context-owned lifetime. It is not GPU or editor pixel evidence.

Only Rustfmt and Git diff checks were run for the new Rust code. The Rust
fixtures, actual Native/CanvasKit adapters and editor pixels still need the
coordinator's build verification. Default hosts decline. No Cargo, preview,
generated package, or user document was touched in this slice.

The coordinator integrated R240 as `0430a4bb3`. In the existing target,
`canvas_viewport_fill_layers` passed nine tests and
`canvas_viewport_text::tests` passed twenty. The desktop binary compiled.
This did not switch on either host's generated draw capability.
[R241](r241-native-pen-fill.md) verifies the real Skia field producer on its
own, still apart from the authored draw. The concrete Web and native
ports remain separate R245 and R246 lanes.
