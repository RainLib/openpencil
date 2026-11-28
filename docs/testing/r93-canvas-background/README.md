# R93 professional canvas background

## Baseline comparison

Compared a fresh, signed-out Pen document and the coordinator's staged Rust Web package on November 28, 2026. Both ran in disposable Chrome 158 profiles at device scale 1 in sRGB. OpenPencil used a separate managed loopback daemon and a synthetic empty file so its starter frame did not mask the canvas. Neither the existing preview nor its document was used. [Pen Web editor](https://app.pen.dev/)

For each app, captured 1440 × 900 and 1024 × 768 at 50%, 100%, and 200% in dark and light. The document was first empty, then contained one deselected 120 × 80 rectangle with a solid `#BDC7D9` fill. Both apps also had a selected-rectangle capture at 100% dark. The shape used the same screen placement at 100%. The crop at `[96, 112, 352, 240)` is 32,768 pixels of exposed canvas and excludes the shape, panels and chrome. The numbers below held at both sizes and in every tested state.

| App | Dark surface | Light surface | Off-surface pixels at 50% / 100% / 200% | Repeat at those zooms |
| --- | --- | --- | --- | --- |
| Pen | `#18181B` | `#F6F6F6` | 0 / 0 / 0 | None |
| OpenPencil before R93 | `#18181B` | `#F3F3F3` | 512 / 128 / 96 | 16 / 32 / 64 CSS px on both axes |

At 100%, the differing OpenPencil pixels were `#232326` in dark and `#E8E8E8` in light. OpenPencil's dots were the implicit fallback for an unauthored page, not a user grid setting. Zoom changed their pitch and size, not whether they were painted.

Pen's public **Settings → General → Canvas → Show pixel grid** was on in both fresh profiles (`aria-checked="true"`). That is a different overlay. With it on, the 1024 × 768 dark test stayed flat at 200% and 400%. At 800%, 1600% and 3200%, it showed horizontal and vertical lines at an 8, 16 and 32 px pitch respectively, including over the rectangle. The 1600% empty crop was `#18181B` with 7,680 `#29292C` grid pixels. At 1600% over a separate `#CCCCCC` rectangle, the enabled grid likewise changed 7,680 pixels. Turning the switch off removed the lines at all three high-zoom stops. The threshold was bracketed between tested stops, not measured exactly.

## Change and verification

- Resolve the flat `#18181B` and `#F6F6F6` fallback only for professional editing, including a workspace parked behind it. The existing effective theme is honored. A valid authored page color, including alpha, still takes precedence and child paint is unchanged.
- Visible Studio and the touch reader retain the old surface and dots. The SDK scene viewer, Play, the grid painter, and the shared theme palette retain their existing paths. The professional touch margin uses the new fallback without adopting document colors. No settings, file format, or high-zoom pixel-grid feature are added.
- The integrated browser package passed all 24 empty/shaped matrix captures. Each 32,768-pixel witness agrees with Pen's flat surface, and the real rectangle's 120 × 80 authored geometry and fill remain intact. A 25th capture preserved an authored `#244A79` background. Shared Rust tests cover the Studio, preview and scene-viewer palette boundaries. The crop analyzer reports native-size screenshot colors, counts and periodicity.

```sh
OPENPENCIL_REPLAY_DAEMON=target/release/op-host-web-server \
  node docs/testing/r93-canvas-background/replay.mjs target/web-package /new-output
python3 docs/testing/r93-canvas-background/measure_pixels.py /path/to/captures/*.png
bash tools/check-file-line-cap.sh
git diff --check
```

The integration worktree also ran the `canvas_viewport` release tests with the fixed target. The touch safe-band test remains separately runnable:

```sh
cargo test --locked -p op-editor-ui --lib canvas_viewport
cargo test --locked -p op-engine-ffi --features editor --lib professional_touch_canvas_stays_flat_through_the_right_safe_band
```

No Pen screenshots or assets are checked in. This comparison does not establish signed-in, desktop Pen, or high-zoom OpenPencil pixel-grid parity.
