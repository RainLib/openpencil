# R282 · Native document tab strip

## Reference

The [desktop Pen navigation guide](https://docs.pen.dev/core-concepts/pencil-interface#home-and-document-tabs-desktop)
documents Home, returning to a file, and creating a draft. In the installed
Pen 1.2.27 package, the packed `out/editor/assets/index.js` member is
11,177,087 bytes. Its SHA-256 agrees with its ASAR member integrity record
`78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6`.
The relevant observations are static, independently of the signed-in window.

| Member byte range | Observed behavior |
| --- | --- |
| 11,153,077–11,153,088 | Drag starts at four logical pixels and reference release settling lasts 150 ms. |
| 11,155,026–11,157,854 | A tab moves over adjacent tab midpoints. Neighbors move away from the dragged item, and the tab ID is sent with the new index. |
| 11,159,489–11,163,941 | An active tab is revealed with nearest scrolling. Only the document row scrolls, including with a dominant vertical wheel delta. Home and New are outside it. |
| 11,166,214–11,169,293 | A tab has its real name and selected state, activates on primary press and Enter or Space, reveals Close on hover, and closes on middle click. |

These are observations from the matching packed member, not recovered
source used in OpenPencil or a live Pen gesture replay. Unrelated unpacked
inventory entries were not used as evidence.

## OpenPencil

The native title bar replaces the old page-forward control with a clipped,
continuously scrollable strip. It keeps the three capsule bounds, Home and
New independent of the scroll offset, and reserves the existing Git and
Import actions. Visible hit regions are clipped with the paint. An
offscreen tab remains a real focusable AccessKit node, and focusing the
Close control reveals its trailing edge even when the title is wider than
the aperture. No substitute document is created when browsing overflow.

A primary press still activates the real stable tab ID. A drag preserves
that intent across the mount swap, then moves the tab and its neighbors
once the input crosses four points. Release reorders the same in-memory
tab slots. Escape, an interrupted gesture or a changed slot ledger
cannot commit a stale reorder. Middle click uses the original target's
usual close and dirty checks. Camera, selected document, linked-file
binding and Chat draft do not enter the window-order mutation.

## Verification

The native tests load actual copies of the public starter `.op` asset,
open the trusted built-in catalogue separately, and keep Chat, the
composer, the short canvas rail, and Local comments together. No copy of
a private design or personal profile is used. The wide camera is at 40%.
The compact camera uses the normal catalogue first-lane rule. The same
86 point scroll in two inputs reaches the real tab strip without moving
Home, New or the camera and leaves the initial file bytes unchanged. Between
the two steady frames, 23,578 wide and 13,520 compact device pixels change.
Every changed pixel is above y = 56 logical; the canvas and panels below
are identical. A separate no-input frame accounts for startup text warmup.
The two pictures are actual Skia frames rendered at DPR 2 without an OS
window. Native traffic-light overlays are not rendered in this path.

- [1280 × 1130 after scrolling](wide.png)
- [820 × 760 after scrolling](compact.png)
- [Pixel receipt and checks](raster-receipt.json)

The Rust passes were 69 shared top-bar tests, 16 native host tests, and
33 desktop document-tab tests using the one existing Cargo target. The
external-library replay refreshes live component-card bounds after the
first insertion changes the panel. The second real drag retains its
external reference, saves, and reopens the native `.pen`. A previous
test binary reproduced the stale bounds failure before the tab changes.

The existing optimized Web package was not replaced. The 1280 × 1130
Chrome check used its exact digest
`939b1973ffc5136946eb6a4c64a4a2506e1fa95e01fea085e1161449860d3650`
to exercise a real component drop, independent override, Save 200 and a
cold reopen. The bundled Web route and its separate comment store also
passed at 1280 and 820. The edited source was type-checked for the
CanvasKit target. No disposable browser runner changed either old preview.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib top_bar
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib top_bar
OP_R282_OUTPUT="$PWD/target/pen-alignment-workspace/r282/native" bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tab -- --test-threads=1
node docs/testing/r282-desktop-tab-strip/verify-rasters.mjs target/pen-alignment-workspace/r282/native
```

The current reorder is immediate on release. Pen's release easing, the
file icon's workspace-folder menu, and native OS mouse and VoiceOver
delivery on this exact candidate still need direct comparison. The
right command cluster and other workspace modes are separate parity
gates. The existing workspace-wide widget-boundary lint still reports
pre-existing Web host violations.
