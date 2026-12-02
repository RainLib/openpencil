# Shared Pen effect paint route

This lands the shared consumer of the [R243 plan](r243-pen-effect-cut.md).
It uses the behavior pinned to the [R222 renderer artifact](pen-sdf-reference-r222.md#evidence-and-replay):
the last loadable shader before the receiving cut, one visual crop at
every cut, and a separate backdrop. It does not claim general Pen effect
or shadow parity. No host installs the new port in this slice.

## Render contract

1. Call `with_pen_effect_painter` around the matching root and compatible
   nested color targets. Pass the real camera zoom and DPR for the Canvas
   scale, or the explicit local Raster scale. Ordinary texture captures
   suspend the old scope before the backend rebinds. Reusing a Rust
   painter wrapper does not make the underlying surface the same target.
2. The callback receives `PenEffectDraw`, including the untransformed
   logical origin and zoom, full visual destination rect, shader uniforms,
   and ordered children. Object and SubtreeSdf share one optional,
   single-use `PenEffectSource`. Allocate a new transparent, compatible,
   sampleable target and install `draw.painter_to_capture` from identity.
   Set a fresh scope for that target before invoking the replay, even
   when the first cut is ordinary content. Do not copy the active CTM or
   device/ancestor scissor. This callback never reads the visible target
   as Object.
3. For Object use `capture.image_to_fragment()`. For SubtreeSdf use the
   composited alpha of that same image and the supplied `FieldBinding`.
   Bind the field as raw signed data. The supplied maps are in the
   unflipped fragment basis. The GLSL lowering owns the Y flip. Logical
   `size`/`resolution` and declared Object/SDF texture extents are already
   bound. Bind Backdrop and image children independently and use their
   actual extents. For an earlier same-root shader, an authored Backdrop
   is still a separate lower-scene input for the receiver, never the
   detached tile or its device clip. Decline if that input is unavailable.
4. Prepare and validate every resource before writing to the destination.
   A previous shader in `Object` composition has no receiving-root
   opacity, blend, or backdrop blur. For `Outer`, the optional
   backdrop-only clip and blur go before the shader under the same
   node composition. Draw the shader over the full visual rect with
   its own paint opacity, then apply root opacity and blend once.
   Only the real destination's active clip limits this output. Do not
   clip the output a second time to the node silhouette.

The source walk strictly decreases the same root's cut index. At the base
it calls the actual shared content painter and draws the root's supported
own outer shadows from the same geometry. It uses the projected inset
shadows and one variance-combined layer blur with the root's backdrop
blur omitted. Child alpha, transforms, masks/clipContent, strokes and
text ink remain in the replay. Editor chrome, original viewport LOD and
missing-image placeholder marks are absent. Unsupported own outer-shadow
silhouettes (for example a Path caster) keep the old ordered route rather
than silently dropping a shadow. This does not introduce a new shadow
primitive.

No matching scope, a native or mixed stack, invalid resources, or a failed
replay leave the existing ordered route in control. A false callback must
leave the destination unchanged, including if a deeper scratch already
painted. On success, editor hit metadata is walked once in the original
camera and transform chain even if the shader never requested Object, or
requested recursive replay for several cuts.

## Verification and next work

The fake host invokes the actual scene painter. The tests check the
R222 **64 × 48** logical / **80 × 60** visual witness with origin
**(−11, −7)**, a **160 × 120** tile and **128 × 96** Object/SDF extents.
They check decreasing attempts and increasing commits, combined blur and
own-shadow order, detached versus screen clipping, child transforms and
opacity, one outer backdrop/alpha composition, mixed fallback, missing
or reused scopes, and failure after earlier paint has reached a scratch.

Build-owner commands from the integration worktree using the existing
target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib widgets::canvas_viewport_paint::
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib widgets::canvas_viewport_fill_layers::
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib widgets::texture_paint::
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pen_sdf::binding::
```

No Cargo command, catalogue gate, preview, or native/Web host binding is
part of this change. Real host surface and effect pixels still need
verification, especially separate backdrop availability on recursive
cuts and applying the root blur/alpha/blend under an ancestor mask.

The worker built a temporary `rustc --test` harness using the read-only
existing integration dependency archives and then removed the binary.
All 122 selected tests passed (108 canvas-paint, 9 fill-layer, 1
texture-bridge, and 4 binding tests). Seven are new effect dispatch
tests. Rustfmt and Git diff checks also passed.

The integration at `c1a19e945` ran all four commands above in the
existing Cargo target and passed the same 122 tests. The source witness
for native ordinary inner shadows was updated to follow the R246
`self.be.rw()` delegate. No existing painter behavior was changed by
that witness update. Native and Web host bindings are separate lanes.
