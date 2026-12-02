# Routed shader clock regression (MOT-01 / PR-01)

Open a scratch copy of the [two-page OP fixture](../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op).
Both boards use the editable path from the [source SVG](../../crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.svg).
Page B composites the imported path, Chinese text and a SkSL Fill inside an
alpha mask. The fixture requires no images, accounts or provider credentials.

## Timeline and fixed frames

1. In Design mode select page **B · 矢量与遮罩** and press **M**. Use the
   **On load** tab. The timeline scope should be the B board and the clip
   should end at 0.80 seconds.
2. Enable Loop, run the timeline, and pause. The path and shader should
   hold while the editor repaints. Drag the playhead from 0.40 to 0.60
   seconds. The shader changes from violet to pink and the path moves
   right. The elliptical mask and the text inside it stay in place.
3. Export the B board's **On load** clip as **PNG ZIP** at 25 FPS and 1×.
   Compare `frame-0010.png` (400 ms) and `frame-0015.png` (600 ms) to the
   corresponding scrubbed frames. Ordinary still export uses the authored
   pose and shader time zero, not the paused motion timeline.

## Prototype and state

1. Enter **Play**. The A board's path and shader start together after
   the device entrance settles. Turn on both switches in the preview.
2. Tap **前往 B** inside the board. The 800 ms fade and B's mount clip
   start at the same logical time. The departing A layer holds its last
   pose, including the shader and both switches. On B, the masked path
   moves as the fill changes color.
3. Tap **返回 A**. The fade plays back to A. A's mount clip starts again
   at zero, the upper switch bound to `$state.remembered` stays on, and
   the lower, unbound switch resets. Leaving and starting a new Play
   session resets both switches. Saving after Play must not write the
   toggled state, animation overrides or shader samples to the document.

In Play, the mounted screen's shader time is elapsed logical time since
the start of the mount lifecycle. Debug Pause holds the last vector,
shader and transition frame. Reduced motion paints the shader at time
zero (or its explicit poster sample) and omits the route transition.
This does not change the independent timing of named and in-view vector
triggers or add SVG SMIL/CSS animation import.

## Automated checks

```sh
cargo test --locked -p op-preview-core routed_shader_clock
cargo test --locked -p op-render-export --test routed_shader_clock
```

The route test checks shader uniforms and fade values without a GPU on
the device and bare-canvas paint paths. The pixel test uses native Skia
raster paint, not a recording backend: five timestamps compare the whole
320 × 480 frame across the timeline, the isolated B Play layer (without
the navigation composite), and PNG export. It also checks that the
actual SVG importer produces the exact editable geometry in the fixture.
Use the editor procedure separately for actual desktop/window and
CanvasKit browser verification.
