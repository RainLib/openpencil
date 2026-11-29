# Native Pen effect cuts

This binds the [R247 shared route](r247-pen-effect-painter.md) on the regular desktop design canvas. The existing desktop frame supplies the actual Surface owned by `SharedSkiaContext`. Only the editable scene enters the paired Fill and Effect scopes. Exact compatible color children rebind both ports to their own targets. Explicit mask textures, legacy mask sources, Play and export do not enter the Effect port. No loader, gallery, authoring or release gate changed.

The Object replay uses a fresh compatible RGBA8888 surface, cleared to transparent and using the R243 painter-to-capture matrix from identity. It does not inherit the device transform or ancestor clip. Its own device scale is independent of the outer scope. The same receiving root keeps exactly the planned full crop across cuts, including at rounding and cap boundaries. The camera DPR remains available for a child's existing generated Fill. The F16 field takes the resulting composited Object alpha and binds as raw signed data. Object/SDF use the supplied V/L maps, with no second Y flip. Bitmap uses its installed texel dimensions and local repeat sampling. Slots and reflected extents are checked before the authored SkSL can draw.

Backdrop reads from the original explicit, sampleable lower-scene color target, never the editor framebuffer or detached color. The earlier cut uses the same original snapshot and its painter-to-device mapping. Authored Backdrop is independently resampled into a full local crop before mirror sampling. The outer backdrop blur uses the original lower-scene snapshot at device scale and clips only the blur to the node. Shader and blur are staged together, then the existing destination clip and the node opacity/blend apply once. Missing, incompatible or incompletely covered lower-scene inputs and absent image slots decline to the old ordered path without leaking a scratch draw or staged blur. A different receiver inside a detached replay may still use its own Object or SDF, but its Backdrop or backdrop blur takes that fallback unless an original lower scene for it can be supplied. A partial replay of its siblings is not a substitute.

## Reproduce

From the integration worktree with its existing target:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --lib native_pen_effect_raster
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_pen_effect_shared_scene_in_offscreen_ganesh_gl -- --ignored --nocapture
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --lib backend::frame_generated_fill::tests::
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib pen_effect_dispatch
```

`native_pen_effect_raster` uses the actual shared scene entry into Skia. An asymmetric overflowing path with a generated Fill reaches the first cut outside the real ancestor clip. The second cut samples the first cut's color and both signs of its composited-alpha field. An asymmetric 5 × 3 bitmap occupies the last declared slot. The probes distinguish the 64 × 48 logical extent from the 80 × 60 visual crop and 128 × 96 virtual extent, check pixels outside the logical rect, and independently check scoped lower-scene sampling, blur staging, root opacity and the unchanged ancestor and device scissors. With the last slot missing, the complete raster must equal the scoped-Fill-only ordered control. A separate pair contrasts a compatible live child with the same child replayed inside a detached parent, where scratch color must not serve as Backdrop. The macOS opt-in uses the two-cut scene on a texture-backed accelerated CGL/Ganesh target and reads pixels back only in the test.

The worker ran a temporary `rustc --test` harness against read-only integration dependency archives. All five Effect raster tests, the CGL/Ganesh test on Apple M5 Pro, four existing Fill tests and seven existing SDF raster tests passed. No Cargo build or full desktop session ran in the child worktree.

Integration `6efb1fd20` was built and checked with the existing Cargo
target. The native run passed five Effect raster cases, one real Apple
M5 Pro Ganesh case, four Fill regressions and eight ordinary SDF tests
(four other opt-in cases). The desktop executable opened a separate
[authored Pen project](pen-effect-web/authored-cut/reference.pen) from
disk. Its two relative GLSL sources reached the normal editor painter.
The real canvas had the same magenta pixel outside and inside the
receiving frame, with the background intact where the Object was empty.
The screenshot was converted from Display P3 to sRGB before comparison.

The [R222 observations](pen-sdf-reference-r222.md#evidence-and-replay) informed the slot tiling and replay, but this slice does not implement a whole-document lower-scene re-render outside available color targets. Authored mip preference is not carried by the current shared draw descriptor. No signed-field or content image is retained between frames. The normal editor screenshot and the [separate Web replay](pen-effect-web/README.md#same-authored-file-in-both-editors) are for this synthetic file only. They do not establish arbitrary user content, masks, Play, export, or full Pen pixel parity.
