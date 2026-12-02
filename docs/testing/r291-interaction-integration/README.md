# R291 · Browser, Play, composer and canvas integration

The integration checkout includes the native account/title bar (`a3ef949bd`),
inline Browser and Play (`bbbd10075`), stable Chat composer (`31e3304d6`),
and selection/Scale (`049fd59c7`). `26c846a01` reconciles the native cursor
and hit-test changes. `d3355a001` also keeps the same Web guest mounted when
ordinary Play temporarily hides a docked Browser.

## Verification

| Surface | Observed result |
| --- | --- |
| Full-page import | System WebKit materialized three off-screen sections. The integrated native capture and save replay wrote a 480 × 3920 `.op` with the footer, three independent text layers and three SVG frames. Each SVG has editable ellipse, path, and rectangle children. A second process reopened and rasterized the saved design at the same dimensions. [Sweep and feed boundaries](../r290-browser-full-page/README.md) |
| Browser | Real Chromium at 1298 × 900 and 760 × 760, DPR 2, opened an empty sidecar, authored a Browser layer and used its live phone viewport. Ordinary Play hid the dock without dropping the iframe, and exit showed the same page. After switching between inline, sidebar and Browser Present, the real form receipt still held the typed text, click count and nonzero scroll. Save and cold open retained the layer without preloading the site. |
| Routed Play | At 1280 px the Fullscreen control ends at 1268 px, the expected 12 px inset. The accessibility tree exposes Previous and Next with no raw scene-name controls. Clicking the authored link and then Previous changes the actual rendered route. The same replay verified the authored shader cuts, Backdrop and clip during Fade. |
| Chat | Chromium at 1280 × 1029 and 820 × 900, DPR 2, reported identical composer and footer boxes before and after focusing the draft. The real `/` catalog, `@` font and file selections, Escape, and IME commit survived the intercepted send. No provider was contacted and the document was unchanged. |
| Canvas | At 1298 × 1029 and 820 × 900, V resized 120 × 80 to 180 × 90 without scaling ink. K produced 180 × 120, stroke 8 → 12 and radius 10 → 15. The held preview did not write the document, Escape left no Undo, and release was one Undo. An edge drag kept the opposite center fixed. A scaled frame and its occupant and text survived Save and cold open. Seven Web-host gesture cases also passed, covering Option, snapping, Shift rotation and nested marquee. |
| Native | The normal debug executable and daemon built in the fixed Cargo target. Targeted native tests passed for the actual traffic-light geometry, account accessibility, Browser pointer activation, routed Play controls, Chat keyboard/caret, and numeric/pointer Scale. Broad native suites still report 21 pre-existing failures. Background window discovery did not expose the full isolated window, so this is not a new macOS window replay of full-width Play, account appearance, or native IME. |

The exact Web bundle is
`329b4c57d7491c70dcfd7e1ef6f610e05f2b5ac9bfb58d7d6b5a0f948b666e72`
at 6,289,292 gzip bytes against the unchanged 6,291,456 ceiling. Both Wasm
modules have zero `env.*` imports. `cf5464316` stages nine unchanged
CanvasKit shader sources in the existing text module. The byte-equivalence
test, actual routed GPU samples and standalone Web SDK compile check passed.
The SDK still embeds its sources and does not depend on the editor module.
Existing preview instances were not replaced.
The four clean child worktrees were removed after checking the integrated
commits and their tests. Their branch references were retained.

## Replay

Use a staged candidate and a disposable scratch directory. Each Chromium
replay starts its own loopback daemon and profile. The first two arguments to
the Browser replay are a new output directory and the package directory.

```sh
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/debug/op-host-web-server"
node docs/testing/r275-browser-canvas/replay.mjs "$OUT/browser" "$PKG" "$OPENPENCIL_REPLAY_DAEMON"
node docs/testing/r279-chat-mentions/replay.mjs "$PKG" "$OUT/chat-wide" wide pinned
node docs/testing/r279-chat-mentions/replay.mjs "$PKG" "$OUT/chat-narrow" narrow pinned
node docs/testing/r82-scale-tool/replay.mjs "$PKG" "$OUT/scale"
OPENPENCIL_REQUIRE_WEB_FADE_CUTS=1 OPENPENCIL_REQUIRE_R291_PLAY=1 \
  node docs/testing/r266-web-pen-routed-fade/probe.mjs "$PKG" "$OPENPENCIL_REPLAY_DAEMON" "$OUT/play"
```

This is not full Pen parity. See the
[remaining operation matrix](../pen-canvas-operations/README.md) for variable
and instance Scale, multiple-selection rotation and more gesture cases.
Additional native playback/window tests and broader editable import coverage
for complex SVG and CSS compositing are still open.
