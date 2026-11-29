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

The missing Web path is the dedicated Fade scene hook. The CanvasKit
adapter binds Pen painters for settled Canvas content but does not
override the Fade callback. Native R257 explicitly binds that callback
per scene. This baseline is about the two OpenPencil hosts with an
authored Pen shader, not a claim that Pen exposes this general prototype
route interaction.

    node docs/testing/r266-web-pen-routed-fade/probe.mjs \
      target/web-package-build target/debug/op-host-web-server \
      target/pen-alignment-workspace/r266-web-fade-observation

Set OPENPENCIL_REQUIRE_WEB_FADE_CUTS=1 for a positive acceptance run.
The expected remaining work is to bind the Web mounted scene for each
Fade layer without sharing the outgoing and entering clocks or replacing
B's Backdrop with Object scratch. Verify both cut colors, B's orange
Backdrop, the ancestor clip, and return to the editor. Slide, deck, other
devices and bare-target policies are separate.
