# R266 · Web Canvas Fade loses the ordered Pen Object cut

The isolated Web editor loaded the same [native R257 authored file](../r257-native-pen-routed-fade/route.pen)
and its four relative GLSL sources. A real click on Go to B started the
800 ms Fade at DPR 2 and about 45.6% Canvas zoom. The displayed board in B
has a different origin. Samples during the Fade use B's measured origin,
with progress inferred from the actual solid board and stage colors.
This avoids treating a screenshot's wall-clock timestamp as a shader clock.

The [baseline receipt](baseline.json) has six measured intermediate
frames. The orange B Backdrop witness is present in all six. In the four
frames early enough for both Object cuts to overlap, none shows the
expected magenta/cyan color. At observed progress 0.50, the cut sample is
RGB 23/28/42 rather than the analytically expected 70/134/198. The magenta
cut works before navigation, and B's cyan cut and orange Backdrop both
work once B settles. See the actual [before](before.png), [mid-Fade](mid.png)
and [settled](after.png) frames.

The [optimized R264/R265 build](../r265-corner-caps/release-receipt.json)
reproduced it. All six intermediate Backdrop samples matched, but none
of the four early overlap samples contained the expected two Object cuts.

The missing Web path was the dedicated Fade scene hook. The CanvasKit
adapter bound Pen painters for settled Canvas content only. It now binds
the existing mounted painter stack for each Fade layer, as native R257
does. The shared camera, clip and shader samples stay in Preview. This
baseline is about the two OpenPencil hosts with an
authored Pen shader, not a claim that Pen exposes this general prototype
route interaction.

    node docs/testing/r266-web-pen-routed-fade/probe.mjs \
      target/web-package-build target/debug/op-host-web-server \
      target/pen-alignment-workspace/r266-web-fade-observation

Set `OPENPENCIL_REQUIRE_WEB_FADE_CUTS=1` on the command for a positive
acceptance run against the fixed package. It requires the mixed Object
cuts, B's orange Backdrop, the authored ancestor clip and the empty
Object control, then checks the settled colors and exit to the editor.
Progress still requires the measured board colors to match, with A's
bright button surface used to disambiguate nearby progress values.

The deterministic Wasm filter `pen_play_canvas_routed_fade_on_canvas_kit`
uses the [existing CanvasKit runner](../r256-web-pen-play-canvas.md#gpu-wasm-fixtures-on-the-existing-fixed-target).
It checks the same A and B shader clocks, the stage and authored clips,
and the unmounted, deck and framed-device paths. The shared
`routed_shader_clock_canvas_fade_scope_is_per_layer_and_opt_in` filter
keeps Slide bare and verifies that Cut uses settled content, not Fade.

## Optimized product verification

The [release receipt](release-receipt.json) records a real A→B press on
the fixed production package. All four overlap samples contain the two
ordered Object cuts. All six measured Fade frames contain B's Backdrop,
respect the ancestor clip, and keep the empty control unchanged. In the
sample nearest midpoint, the cut is RGB 82/122/198 against 83/121/199.
Escape restores the editor. The same package passes settled Canvas Play
at DPR 1/2 and the closed-stroke editor and SVG regressions.

The native R257 raster replay, the 24 shared clock and transition tests,
and both mounted Chrome WebGL fixtures passed. This closes the measured
mounted Canvas Fade lane. It does not add Pen shader binding to Slide, Cut
as a transition layer, bare targets, deck or framed-device Play.
